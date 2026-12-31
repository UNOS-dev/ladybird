/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! The side that owns the graphics device: one thread for each page's process, so that a page whose drawing takes long
//! holds up nobody else, and wgpu's objects of one process are out of another's reach.

use core::fmt::Display;
use core::num::NonZeroU64;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use wgpu_core::command::RenderBundleDescriptor;
use wgpu_core::device::{DeviceDescriptor, HostMap};
use wgpu_core::global::Global;
use wgpu_core::id::{BufferId, CommandBufferId, CommandEncoderId, DeviceId, QueueId, RawId, TextureId};
use wgpu_core::instance::RequestAdapterOptions;
use wgpu_core::pipeline::{CreateShaderModuleError, ShaderModuleDescriptor, ShaderModuleSource};
use wgpu_core::resource::BufferMapOperation;
use wgpu_types as wgt;
use wgpu_types::error::{ErrorType, WebGpuError};

use crate::external_textures::replace_external_textures;
use crate::messages::{
    Adapter, Answer, Bytes, Command, CompilerMessage, ErrorKind, Message, Object, PassCommand, Pipeline, Request,
};
use crate::wire;

/// How long a device can be at work without finishing any of it before it counts as lost.
const PATIENCE: Duration = Duration::from_secs(10);
/// How often a device is asked whether work is done, while something waits for it.
const POLL_EVERY: Duration = Duration::from_millis(1);
/// The most that one page's buffers and textures can take.
const MOST_MEMORY: u64 = 2 << 30;

/// The ids of what the server makes for itself, which no message can name.
const OWN_OBJECTS: u32 = wire::MOST_OBJECTS;

/// A picture that a page drew, for whoever shows it.
pub struct Presentation {
    pub device: DeviceId,
    pub queue: QueueId,
    pub texture: TextureId,
    pub width: u32,
    pub height: u32,
    pub bytes_per_pixel: u32,
    /// Gets the rows, as many bytes for each pixel as said, and how many bytes there are from one row to the next, or nothing if the
    /// picture can't be had. Called on the thread of the server.
    pub show: Box<dyn FnOnce(Option<(&[u8], usize)>) + Send>,
}

enum Work {
    Messages(Vec<u8>),
    Present(Presentation),
}

/// Messages for one page's process, which end with it.
pub struct Server {
    work: Sender<Work>,
}

impl Server {
    /// `answer` is called on the thread of the server.
    pub fn start(backends: wgt::Backends, answer: impl Fn(Answer) + Send + Sync + 'static) -> std::io::Result<Self> {
        let (work, received) = channel();
        std::thread::Builder::new().name("WebGPU".to_string()).spawn(move || {
            let answer: Arc<dyn Fn(Answer) + Send + Sync> = Arc::new(answer);
            let ended = catch_unwind(AssertUnwindSafe(|| {
                let mut worker = Worker::new(backends, answer.clone());
                if let Err(message) = worker.run(&received) {
                    answer(Answer::Ended(message));
                    // To let go of a device is to wait for what runs on it, which may never end.
                    core::mem::forget(worker);
                }
            }));
            if ended.is_err() {
                answer(Answer::Ended("The graphics library failed".to_string()));
            }
        })?;
        Ok(Self { work })
    }

    /// Any number of messages in wire form. What comes after the end of the server is dropped.
    pub fn send(&self, messages: Vec<u8>) {
        let _ = self.work.send(Work::Messages(messages));
    }

    /// Reads a picture back that the messages before drew.
    pub fn present(&self, presentation: Presentation) {
        let _ = self.work.send(Work::Present(presentation));
    }
}

struct Scope {
    filter: ErrorKind,
    caught: Option<(ErrorKind, String)>,
}

/// How much was asked of a device, and how much of that it has finished.
#[derive(Clone, Copy, Default)]
struct Progress {
    asked: u64,
    finished: u64,
}

impl Progress {
    fn is_done(self) -> bool {
        self.asked == self.finished
    }
}

#[derive(Default)]
struct Device {
    scopes: Vec<Scope>,
    progress: Arc<Mutex<Progress>>,
    /// How much was finished, and since when it has not been more while something waits.
    quiet_since: Option<(u64, Instant)>,
    lost: bool,
}

struct Worker {
    global: Arc<Global>,
    answer: Arc<dyn Fn(Answer) + Send + Sync>,
    devices: HashMap<DeviceId, Device>,
    queues: HashMap<QueueId, DeviceId>,
    /// About what each buffer and texture takes.
    memory: HashMap<Object, u64>,
    /// How many pictures were read back, for the ids that takes.
    presented: u32,
}

fn whole(error: &(dyn core::error::Error + 'static)) -> String {
    let mut text = error.to_string();
    let mut next = error.source();
    while let Some(cause) = next {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        next = cause.source();
    }
    text
}

impl Worker {
    fn new(backends: wgt::Backends, answer: Arc<dyn Fn(Answer) + Send + Sync>) -> Self {
        let mut description = wgt::InstanceDescriptor::new_without_display_handle();
        description.backends = backends;
        description.flags = wgt::InstanceFlags::STRICT_WEBGPU_COMPLIANCE | wgt::InstanceFlags::VALIDATION_INDIRECT_CALL;
        Self {
            global: Arc::new(Global::new("web", description, None)),
            answer,
            devices: HashMap::new(),
            queues: HashMap::new(),
            memory: HashMap::new(),
            presented: 0,
        }
    }

    /// Works until nobody can send messages any more, or says why it can't go on.
    fn run(&mut self, received: &Receiver<Work>) -> Result<(), String> {
        loop {
            let work = if self.is_waiting() {
                match received.recv_timeout(POLL_EVERY) {
                    Ok(work) => Some(work),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return Ok(()),
                }
            } else {
                let Ok(work) = received.recv() else { return Ok(()) };
                Some(work)
            };
            match work {
                Some(Work::Messages(messages)) => {
                    for message in wire::from_bytes::<Message>(&messages).map_err(|error| error.to_string())? {
                        self.handle(message);
                    }
                }
                Some(Work::Present(presentation)) => self.present(presentation),
                None => {}
            }
            self.poll()?;
        }
    }

    fn is_waiting(&self) -> bool {
        self.devices
            .values()
            .any(|device| !device.lost && !device.progress.lock().expect("no holder panics").is_done())
    }

    fn poll(&mut self) -> Result<(), String> {
        let mut gone = Vec::new();
        for (&id, device) in &mut self.devices {
            if device.lost {
                continue;
            }
            if let Err(error) = self.global.device_poll(id, wgt::PollType::Poll) {
                gone.push((id, whole(&error)));
                continue;
            }
            let progress = *device.progress.lock().expect("no holder panics");
            match device.quiet_since {
                _ if progress.is_done() => device.quiet_since = None,
                Some((before, since)) if before == progress.finished => {
                    if since.elapsed() > PATIENCE {
                        // What runs on it can't be stopped, other than with everything here.
                        return Err("The device took too long".to_string());
                    }
                }
                _ => device.quiet_since = Some((progress.finished, Instant::now())),
            }
        }
        for (id, message) in gone {
            self.lose(id, false, message);
        }
        Ok(())
    }

    fn lose(&mut self, id: DeviceId, destroyed: bool, message: String) {
        let Some(device) = self.devices.get_mut(&id).filter(|device| !device.lost) else {
            return;
        };
        device.lost = true;
        self.global.device_destroy(id);
        (self.answer)(Answer::DeviceLost {
            device: id,
            destroyed,
            message,
        });
    }

    fn error(&mut self, id: DeviceId, kind: ErrorKind, message: String) {
        let Some(device) = self.devices.get_mut(&id).filter(|device| !device.lost) else {
            return;
        };
        match device.scopes.iter_mut().rev().find(|scope| scope.filter == kind) {
            Some(scope) => {
                scope.caught.get_or_insert((kind, message));
            }
            None => (self.answer)(Answer::UncapturedError(id, kind, message)),
        }
    }

    /// The kind and the words of an error, or none where it means that the device is lost.
    fn told<E: WebGpuError>(error: &E) -> Option<(ErrorKind, String)> {
        let kind = match error.webgpu_error_type() {
            ErrorType::Validation => ErrorKind::Validation,
            ErrorType::OutOfMemory => ErrorKind::OutOfMemory,
            ErrorType::Internal => ErrorKind::Internal,
            ErrorType::DeviceLost => return None,
        };
        Some((kind, whole(error)))
    }

    fn check<E: WebGpuError>(&mut self, id: DeviceId, error: Option<E>) {
        let Some(error) = error else { return };
        match Self::told(&error) {
            Some((kind, message)) => self.error(id, kind, message),
            None => self.lose(id, false, whole(&error)),
        }
    }

    /// Counts what an object takes, and says whether the page can have it.
    fn takes(&mut self, object: Object, bytes: u64) -> bool {
        if self.memory.values().sum::<u64>().saturating_add(bytes) > MOST_MEMORY {
            return false;
        }
        self.memory.insert(object, bytes);
        true
    }

    fn too_much(&mut self, device: DeviceId) {
        self.error(
            device,
            ErrorKind::OutOfMemory,
            "The page uses too much graphics memory".to_string(),
        );
    }

    fn wait(&self, device: DeviceId) -> Option<impl FnOnce() + Send + 'static> {
        let progress = self
            .devices
            .get(&device)
            .filter(|device| !device.lost)?
            .progress
            .clone();
        progress.lock().expect("no holder panics").asked += 1;
        Some(move || progress.lock().expect("no holder panics").finished += 1)
    }

    #[allow(clippy::too_many_lines)]
    fn handle(&mut self, message: Message) {
        let global = self.global.clone();
        match message {
            Message::RequestAdapter {
                request,
                adapter,
                power_preference,
                force_fallback,
            } => {
                let options = RequestAdapterOptions {
                    power_preference,
                    force_fallback_adapter: force_fallback,
                    compatible_surface: None,
                    // FIXME: A page can tell graphics hardware apart by its limits. wgpu can round them, but then finds
                    //        no adapter with strict compliance, which takes away limits that the rounding asks for.
                    apply_limit_buckets: false,
                };
                let found = global
                    .request_adapter(&options, wgt::Backends::all(), Some(adapter))
                    .ok()
                    .map(|id| {
                        let info = global.adapter_get_info(id);
                        Box::new(Adapter {
                            vendor: String::new(),
                            architecture: String::new(),
                            description: String::new(),
                            is_fallback: info.device_type == wgt::DeviceType::Cpu,
                            features: global.adapter_features(id),
                            limits: global.adapter_limits(id),
                        })
                    });
                (self.answer)(Answer::Adapter(request, found));
            }
            Message::RequestDevice {
                request,
                adapter,
                device,
                queue,
                label,
                features,
                limits,
            } => {
                let description = DeviceDescriptor {
                    label,
                    required_features: features,
                    required_limits: *limits,
                    memory_hints: wgt::MemoryHints::MemoryUsage,
                    ..Default::default()
                };
                let made = global.adapter_request_device(adapter, &description, Some(device), Some(queue));
                let made = match made {
                    Ok(_) => {
                        self.devices.insert(device, Device::default());
                        self.queues.insert(queue, device);
                        Ok(Box::new(global.device_limits(device)))
                    }
                    Err(error) => Err(whole(&error)),
                };
                (self.answer)(Answer::Device(request, made));
            }
            Message::DestroyDevice(device) => {
                self.lose(device, true, "The page destroyed the device".to_string());
            }
            Message::PushErrorScope(device, filter) => {
                if let Some(device) = self.devices.get_mut(&device) {
                    device.scopes.push(Scope { filter, caught: None });
                }
            }
            Message::PopErrorScope(request, device) => {
                let caught = match self.devices.get_mut(&device) {
                    Some(device) if device.lost => Ok(None),
                    Some(device) => match device.scopes.pop() {
                        Some(scope) => Ok(scope.caught),
                        None => Err("There is no error scope to pop".to_string()),
                    },
                    None => Ok(None),
                };
                (self.answer)(Answer::ErrorScope(request, caught));
            }

            Message::CreateBuffer(device, id, description) => {
                if !self.takes(Object::Buffer(id), description.size) {
                    global.create_buffer_error(Some(id), &description);
                    return self.too_much(device);
                }
                let (_, error) = global.device_create_buffer(device, &description, Some(id));
                if error.is_some() {
                    self.memory.remove(&Object::Buffer(id));
                }
                self.check(device, error);
            }
            Message::DestroyBuffer(id) => {
                self.memory.remove(&Object::Buffer(id));
                global.buffer_destroy(id);
            }
            Message::MapBuffer {
                request,
                device,
                buffer,
                write,
                offset,
                size,
            } => self.map(request, device, buffer, write, offset, size),
            Message::UnmapBuffer {
                device,
                buffer,
                written,
            } => {
                for Bytes { offset, bytes } in written {
                    if bytes.is_empty() {
                        continue;
                    }
                    // SAFETY: wgpu says where the range is and how long, and it is mapped until it is unmapped below.
                    if let Ok((start, length)) =
                        global.buffer_get_mapped_range(buffer, offset, Some(bytes.len() as u64))
                        && length >= bytes.len() as u64
                    {
                        unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), start.as_ptr(), bytes.len()) };
                    }
                }
                self.check(device, global.buffer_unmap(buffer).err());
            }
            Message::CreateTexture(device, id, description) => {
                let bytes = texture_size(&description);
                if !self.takes(Object::Texture(id), bytes) {
                    global.create_texture_error(device, Some(id), &description);
                    return self.too_much(device);
                }
                let (_, error) = global.device_create_texture(device, &description, Some(id));
                if error.is_some() {
                    self.memory.remove(&Object::Texture(id));
                }
                self.check(device, error);
            }
            Message::DestroyTexture(id) => {
                self.memory.remove(&Object::Texture(id));
                global.texture_destroy(id);
            }
            Message::CreateTextureView(device, texture, id, description) => {
                let (_, error) = global.texture_create_view(texture, &description, Some(id));
                self.check(device, error);
            }
            Message::CreateSampler(device, id, description) => {
                let (_, error) = global.device_create_sampler(device, &description, Some(id));
                self.check(device, error);
            }
            Message::CreateQuerySet(device, id, description) => {
                let (_, error) = global.device_create_query_set(device, &description, Some(id));
                self.check(device, error);
            }
            Message::DestroyQuerySet(id) => global.query_set_destroy(id),

            Message::CreateBindGroupLayout(device, id, description) => {
                let (_, error) = global.device_create_bind_group_layout(device, &description, Some(id));
                self.check(device, error);
            }
            Message::CreateInvalidBindGroupLayout(device, id, message) => {
                global.create_bind_group_layout_error(device, Some(id), None);
                self.error(device, ErrorKind::Validation, message);
            }
            Message::CreatePipelineLayout(device, id, description) => {
                let (_, error) = global.device_create_pipeline_layout(device, &description, Some(id));
                self.check(device, error);
            }
            Message::CreateBindGroup(device, id, description) => {
                let (_, error) = global.device_create_bind_group(device, &description, Some(id));
                self.check(device, error);
            }
            Message::CreateShaderModule {
                request,
                device,
                module,
                label,
                code,
            } => {
                // The checks stay on: a page's shader can't read past what it was given.
                let description = ShaderModuleDescriptor {
                    label,
                    runtime_checks: wgt::ShaderRuntimeChecks::checked(),
                };
                let code = replace_external_textures(&code);
                let source = ShaderModuleSource::Wgsl(code.as_ref().into());
                let (_, error) = global.device_create_shader_module(device, &description, source, Some(module));
                let said = error.as_ref().map(|error| compiler_message(error, &code));
                (self.answer)(Answer::CompilerSaid(request, said.into_iter().collect()));
                self.check(device, error);
            }
            Message::CreateComputePipeline(request, device, id, description) => {
                let (_, error) = global.device_create_compute_pipeline(device, &description, Some(id));
                self.made_pipeline(request, device, error);
            }
            Message::CreateRenderPipeline(request, device, id, description) => {
                let (_, error) = global.device_create_render_pipeline(device, &description, Some(id));
                self.made_pipeline(request, device, error);
            }
            Message::GetBindGroupLayout(device, pipeline, index, id) => {
                let (_, error) = match pipeline {
                    Pipeline::Compute(pipeline) => {
                        global.compute_pipeline_get_bind_group_layout(pipeline, index, Some(id))
                    }
                    Pipeline::Render(pipeline) => {
                        global.render_pipeline_get_bind_group_layout(pipeline, index, Some(id))
                    }
                };
                self.check(device, error);
            }

            Message::Finish {
                device,
                encoder,
                buffer,
                label,
                commands,
                error,
            } => self.finish(device, encoder, buffer, label, commands, error),
            Message::CreateRenderBundle {
                device,
                bundle,
                encoder,
                label,
                commands,
                error,
            } => {
                let (mut recorder, failed) = global.device_create_render_bundle_encoder(device, &encoder);
                self.check(device, failed);
                for command in commands {
                    record_in_bundle(&global, &mut recorder, command);
                }
                let (_, failed) =
                    global.render_bundle_encoder_finish(&mut recorder, &RenderBundleDescriptor { label }, Some(bundle));
                match error {
                    Some(error) => self.error(device, ErrorKind::Validation, error),
                    None => self.check(device, failed),
                }
            }
            Message::Submit(device, queue, buffers) => {
                let failed = global.queue_submit(queue, &buffers).err().map(|(_, error)| error);
                let sound = failed.is_none();
                self.check(device, failed);
                if sound && let Some(done) = self.wait(device) {
                    // So that work which never ends is noticed, whether the page waits for it or not.
                    global.queue_on_submitted_work_done(queue, Box::new(done));
                }
            }
            Message::WriteBuffer(device, queue, buffer, Bytes { offset, bytes }) => {
                self.check(device, global.queue_write_buffer(queue, buffer, offset, &bytes).err());
            }
            Message::WriteTexture {
                device,
                queue,
                destination,
                data,
                layout,
                size,
            } => {
                let written = global.queue_write_texture(queue, &destination, &data, &layout, &size);
                self.check(device, written.err());
            }
            Message::WhenSubmittedWorkIsDone(request, queue) => {
                let answer = self.answer.clone();
                let done = self.queues.get(&queue).and_then(|&device| self.wait(device));
                match done {
                    Some(done) => {
                        global.queue_on_submitted_work_done(
                            queue,
                            Box::new(move || {
                                done();
                                answer(Answer::WorkIsDone(request));
                            }),
                        );
                    }
                    None => answer(Answer::WorkIsDone(request)),
                }
            }
            Message::Error(device, kind, message) => self.error(device, kind, message),
            Message::Drop(object) => self.drop(object),
        }
    }

    fn map(&mut self, request: Request, device: DeviceId, buffer: BufferId, write: bool, offset: u64, size: u64) {
        let global = self.global.clone();
        let answer = self.answer.clone();
        let Some(done) = self.wait(device) else {
            return answer(Answer::Mapped(request, Err("The device is lost".to_string())));
        };
        // The answer needs wgpu once more, which must not be called from inside the callback: it only says that it is
        // time, and the content is read when the range is there. wgpu holds none of its locks while it calls back.
        let reading = Arc::downgrade(&self.global);
        let callback = Box::new(move |mapped: Result<(), wgpu_core::resource::BufferAccessError>| {
            done();
            let content = mapped.map_err(|error| whole(&error)).and_then(|()| {
                let mut bytes = Vec::new();
                if size > 0 {
                    let global = reading.upgrade().ok_or("The device is gone")?;
                    let range = global.buffer_get_mapped_range(buffer, offset, Some(size));
                    let (start, length) = range.map_err(|error| whole(&error))?;
                    // SAFETY: wgpu says where the range is and how long, and nothing unmaps it during the call.
                    bytes = unsafe { core::slice::from_raw_parts(start.as_ptr(), length.min(size) as usize) }.to_vec();
                }
                Ok(Bytes { offset, bytes })
            });
            answer(Answer::Mapped(request, content));
        });
        let host = if write { HostMap::Write } else { HostMap::Read };
        let operation = BufferMapOperation {
            host,
            callback: Some(callback),
        };
        // An error goes to the callback too, which wgpu calls before it returns.
        if let Err(error) = global.buffer_map_async(buffer, offset, Some(size), operation) {
            self.check(device, Some(error));
        }
    }

    fn present(&mut self, presentation: Presentation) {
        let Presentation {
            device,
            queue,
            texture,
            width,
            height,
            bytes_per_pixel,
            show,
        } = presentation;
        let global = self.global.clone();
        let Some(done) = self.wait(device) else {
            return show(None);
        };
        let row =
            (width as usize * bytes_per_pixel as usize).next_multiple_of(wgt::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
        let size = row as u64 * u64::from(height);
        self.presented = self.presented.wrapping_add(1);
        let id = RawId::zip(OWN_OBJECTS + self.presented % 16, self.presented);
        // SAFETY: Nothing else has these ids, and they are given back before they come up again.
        let (buffer, encoder, commands) = unsafe {
            (
                BufferId::from_raw(id),
                CommandEncoderId::from_raw(id),
                CommandBufferId::from_raw(id),
            )
        };
        let made = (|| {
            let description = wgpu_core::resource::BufferDescriptor {
                label: None,
                size,
                usage: wgt::BufferUsages::MAP_READ | wgt::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            };
            let (_, error) = global.device_create_buffer(device, &description, Some(buffer));
            let source = wgt::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgt::Origin3d::ZERO,
                aspect: wgt::TextureAspect::All,
            };
            let destination = wgt::TexelCopyBufferInfo {
                buffer,
                layout: wgt::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row as u32),
                    rows_per_image: None,
                },
            };
            let extent = wgt::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            };
            let _ = global.device_create_command_encoder(
                device,
                &wgt::CommandEncoderDescriptor { label: None },
                Some(encoder),
            );
            never(global.command_encoder_copy_texture_to_buffer(encoder, &source, &destination, &extent));
            let (_, failed) =
                global.command_encoder_finish(encoder, &wgt::CommandBufferDescriptor { label: None }, Some(commands));
            global.command_encoder_drop(encoder);
            let submitted = failed.is_none() && global.queue_submit(queue, &[commands]).is_ok();
            global.command_buffer_drop(commands);
            error.is_none() && submitted
        })();
        if !made {
            done();
            global.buffer_drop(buffer);
            return show(None);
        }
        let reading = Arc::downgrade(&self.global);
        let callback = Box::new(move |mapped: Result<(), wgpu_core::resource::BufferAccessError>| {
            done();
            let Some(global) = reading.upgrade() else {
                return show(None);
            };
            match mapped.and_then(|()| global.buffer_get_mapped_range(buffer, 0, Some(size))) {
                // SAFETY: wgpu says where the range is and how long, and nothing unmaps it during the call.
                Ok((start, length)) => show(Some((
                    unsafe { core::slice::from_raw_parts(start.as_ptr(), length as usize) },
                    row,
                ))),
                Err(_) => show(None),
            }
            global.buffer_drop(buffer);
        });
        let operation = BufferMapOperation {
            host: HostMap::Read,
            callback: Some(callback),
        };
        // An error goes to the callback too.
        let _ = global.buffer_map_async(buffer, 0, Some(size), operation);
    }

    fn made_pipeline<E: WebGpuError>(&mut self, request: Option<Request>, device: DeviceId, error: Option<E>) {
        let Some(request) = request else {
            return self.check(device, error);
        };
        let made = match &error {
            Some(error) => match Self::told(error) {
                Some(told) => Err(told),
                // The page gets a pipeline of a lost device, which does nothing.
                None => Ok(()),
            },
            None => Ok(()),
        };
        (self.answer)(Answer::Pipeline(request, made));
    }

    fn finish(
        &mut self,
        device: DeviceId,
        encoder: CommandEncoderId,
        buffer: CommandBufferId,
        label: crate::messages::Label,
        commands: Vec<Command>,
        error: Option<String>,
    ) {
        let global = self.global.clone();
        let description = wgt::CommandEncoderDescriptor { label: label.clone() };
        let (_, failed) = global.device_create_command_encoder(device, &description, Some(encoder));
        self.check(device, failed);
        for command in commands {
            // What is wrong with a command is remembered in the encoder, and finishing it says so.
            record(&global, encoder, command);
        }
        if error.is_some() {
            // One debug group too few makes a buffer that can't be submitted, which is what the page is to get.
            let _ = global.command_encoder_pop_debug_group(encoder);
        }
        let (_, failed) = global.command_encoder_finish(encoder, &wgt::CommandBufferDescriptor { label }, Some(buffer));
        global.command_encoder_drop(encoder);
        match error {
            Some(error) => self.error(device, ErrorKind::Validation, error),
            None => self.check(device, failed.map(|(_, error)| error)),
        }
    }

    fn drop(&mut self, object: Object) {
        let global = &self.global;
        self.memory.remove(&object);
        match object {
            Object::Adapter(id) => global.adapter_drop(id),
            Object::Device(id) => {
                self.devices.remove(&id);
                global.device_drop(id);
            }
            Object::Queue(id) => {
                self.queues.remove(&id);
                global.queue_drop(id);
            }
            Object::Buffer(id) => global.buffer_drop(id),
            Object::Texture(id) => global.texture_drop(id),
            Object::TextureView(id) => global.texture_view_drop(id),
            Object::Sampler(id) => global.sampler_drop(id),
            Object::BindGroupLayout(id) => global.bind_group_layout_drop(id),
            Object::PipelineLayout(id) => global.pipeline_layout_drop(id),
            Object::BindGroup(id) => global.bind_group_drop(id),
            Object::ShaderModule(id) => global.shader_module_drop(id),
            Object::ComputePipeline(id) => global.compute_pipeline_drop(id),
            Object::RenderPipeline(id) => global.render_pipeline_drop(id),
            Object::CommandBuffer(id) => global.command_buffer_drop(id),
            Object::RenderBundle(id) => global.render_bundle_drop(id),
            Object::QuerySet(id) => global.query_set_drop(id),
        }
    }
}

/// About what a texture takes, all its levels included.
fn texture_size(description: &wgpu_core::resource::TextureDescriptor<'_>) -> u64 {
    let (width, height) = description.format.block_dimensions();
    let block = u64::from(description.format.block_copy_size(None).unwrap_or(8));
    let size = description.size;
    let level = u64::from(size.width.div_ceil(width))
        .saturating_mul(size.height.div_ceil(height).into())
        .saturating_mul(size.depth_or_array_layers.into())
        .saturating_mul(block)
        .saturating_mul(description.sample_count.max(1).into());
    if description.mip_level_count > 1 {
        level.saturating_add(level / 3)
    } else {
        level
    }
}

fn compiler_message(error: &CreateShaderModuleError, code: &str) -> CompilerMessage {
    let (text, place) = match error {
        CreateShaderModuleError::Parsing(error) => (error.inner.message().to_string(), error.inner.location(code)),
        CreateShaderModuleError::Validation(error) => (whole(error.inner.as_inner()), error.inner.location(code)),
        error => (whole(error), None),
    };
    let units = |text: &str| text.encode_utf16().count() as u64;
    let Some(place) = place.filter(|place| code.is_char_boundary(place.offset as usize)) else {
        return CompilerMessage {
            text,
            line: 0,
            column: 0,
            offset: 0,
            length: 0,
        };
    };
    let start = place.offset as usize;
    let line = code[..start].rfind('\n').map_or(0, |end| end + 1);
    let end = start + place.length as usize;
    CompilerMessage {
        text,
        line: place.line_number.into(),
        column: units(&code[line..start]) + 1,
        offset: units(&code[..start]),
        length: code.get(start..end).map_or(0, units),
    }
}

/// The size of a range as wgpu takes it. A range without anything in it is one that wgpu has no way to say, and that
/// WebGPU allows: it becomes the range to the end, of which shaders see nothing they could not see before.
fn size_of_range(size: Option<u64>) -> Option<NonZeroU64> {
    size.and_then(NonZeroU64::new)
}

/// A pass only refuses a command after its end, which these never are.
fn never<E: Display>(result: Result<(), E>) {
    if let Err(error) = result {
        eprintln!("WebGPU: {error}");
    }
}

fn record(global: &Global, encoder: CommandEncoderId, command: Command) {
    match command {
        Command::CopyBufferToBuffer {
            source,
            source_offset,
            destination,
            destination_offset,
            size,
        } => never(global.command_encoder_copy_buffer_to_buffer(
            encoder,
            source,
            source_offset,
            destination,
            destination_offset,
            size,
        )),
        Command::CopyBufferToTexture(source, destination, size) => {
            never(global.command_encoder_copy_buffer_to_texture(encoder, &source, &destination, &size));
        }
        Command::CopyTextureToBuffer(source, destination, size) => {
            never(global.command_encoder_copy_texture_to_buffer(encoder, &source, &destination, &size));
        }
        Command::CopyTextureToTexture(source, destination, size) => {
            never(global.command_encoder_copy_texture_to_texture(encoder, &source, &destination, &size));
        }
        Command::ClearBuffer(buffer, offset, size) => {
            never(global.command_encoder_clear_buffer(encoder, buffer, offset, size));
        }
        Command::ResolveQuerySet {
            query_set,
            first,
            count,
            destination,
            offset,
        } => never(global.command_encoder_resolve_query_set(encoder, query_set, first, count, destination, offset)),
        Command::PushDebugGroup(label) => never(global.command_encoder_push_debug_group(encoder, &label)),
        Command::PopDebugGroup => never(global.command_encoder_pop_debug_group(encoder)),
        Command::InsertDebugMarker(label) => never(global.command_encoder_insert_debug_marker(encoder, &label)),
        Command::ComputePass(description, commands) => {
            let (mut pass, _) = global.command_encoder_begin_compute_pass(encoder, &description);
            let pass = &mut pass;
            for command in commands {
                never(match command {
                    PassCommand::SetBindGroup(index, group, offsets) => {
                        global.compute_pass_set_bind_group(pass, index, group, &offsets)
                    }
                    PassCommand::PushDebugGroup(label) => global.compute_pass_push_debug_group(pass, &label, 0),
                    PassCommand::PopDebugGroup => global.compute_pass_pop_debug_group(pass),
                    PassCommand::InsertDebugMarker(label) => global.compute_pass_insert_debug_marker(pass, &label, 0),
                    PassCommand::SetComputePipeline(pipeline) => global.compute_pass_set_pipeline(pass, pipeline),
                    PassCommand::Dispatch([x, y, z]) => global.compute_pass_dispatch_workgroups(pass, x, y, z),
                    PassCommand::DispatchIndirect(buffer, offset) => {
                        global.compute_pass_dispatch_workgroups_indirect(pass, buffer, offset)
                    }
                    _ => Ok(()),
                });
            }
            never(global.compute_pass_end(pass));
        }
        Command::RenderPass(description, commands) => {
            let (mut pass, _) = global.command_encoder_begin_render_pass(encoder, &description);
            for command in commands {
                record_in_pass(global, &mut pass, command);
            }
            never(global.render_pass_end(&mut pass));
        }
    }
}

fn record_in_pass(global: &Global, pass: &mut wgpu_core::command::RenderPass, command: PassCommand) {
    never(match command {
        PassCommand::SetBindGroup(index, group, offsets) => {
            global.render_pass_set_bind_group(pass, index, group, &offsets)
        }
        PassCommand::PushDebugGroup(label) => global.render_pass_push_debug_group(pass, &label, 0),
        PassCommand::PopDebugGroup => global.render_pass_pop_debug_group(pass),
        PassCommand::InsertDebugMarker(label) => global.render_pass_insert_debug_marker(pass, &label, 0),
        PassCommand::SetRenderPipeline(pipeline) => global.render_pass_set_pipeline(pass, pipeline),
        PassCommand::SetIndexBuffer(buffer, format, offset, size) => {
            global.render_pass_set_index_buffer(pass, buffer, format, offset, size_of_range(size))
        }
        PassCommand::SetVertexBuffer(slot, buffer, offset, size) => {
            global.render_pass_set_vertex_buffer(pass, slot, buffer, offset, size_of_range(size))
        }
        PassCommand::Draw([vertices, instances, first_vertex, first_instance]) => {
            global.render_pass_draw(pass, vertices, instances, first_vertex, first_instance)
        }
        PassCommand::DrawIndexed(indices, instances, first_index, base_vertex, first_instance) => {
            global.render_pass_draw_indexed(pass, indices, instances, first_index, base_vertex, first_instance)
        }
        PassCommand::DrawIndirect(buffer, offset) => global.render_pass_draw_indirect(pass, buffer, offset),
        PassCommand::DrawIndexedIndirect(buffer, offset) => {
            global.render_pass_draw_indexed_indirect(pass, buffer, offset)
        }
        PassCommand::SetViewport([x, y, width, height, near, far]) => {
            global.render_pass_set_viewport(pass, x, y, width, height, near, far)
        }
        PassCommand::SetScissorRect([x, y, width, height]) => {
            global.render_pass_set_scissor_rect(pass, x, y, width, height)
        }
        PassCommand::SetBlendConstant(color) => global.render_pass_set_blend_constant(pass, color),
        PassCommand::SetStencilReference(value) => global.render_pass_set_stencil_reference(pass, value),
        PassCommand::BeginOcclusionQuery(index) => global.render_pass_begin_occlusion_query(pass, index),
        PassCommand::EndOcclusionQuery => global.render_pass_end_occlusion_query(pass),
        PassCommand::ExecuteBundles(bundles) => global.render_pass_execute_bundles(pass, &bundles),
        PassCommand::SetComputePipeline(_) | PassCommand::Dispatch(_) | PassCommand::DispatchIndirect(..) => Ok(()),
    });
}

fn record_in_bundle(global: &Global, bundle: &mut wgpu_core::command::RenderBundleEncoder, command: PassCommand) {
    never(match command {
        PassCommand::SetBindGroup(index, group, offsets) => {
            global.render_bundle_encoder_set_bind_group(bundle, index, group, &offsets)
        }
        PassCommand::PushDebugGroup(label) => global.render_bundle_encoder_push_debug_group(bundle, &label),
        PassCommand::PopDebugGroup => global.render_bundle_encoder_pop_debug_group(bundle),
        PassCommand::InsertDebugMarker(label) => global.render_bundle_encoder_insert_debug_marker(bundle, &label),
        PassCommand::SetRenderPipeline(pipeline) => global.render_bundle_encoder_set_pipeline(bundle, pipeline),
        PassCommand::SetIndexBuffer(buffer, format, offset, size) => {
            global.render_bundle_encoder_set_index_buffer(bundle, buffer, format, offset, size_of_range(size))
        }
        PassCommand::SetVertexBuffer(slot, buffer, offset, size) => {
            global.render_bundle_encoder_set_vertex_buffer(bundle, slot, buffer, offset, size_of_range(size))
        }
        PassCommand::Draw([vertices, instances, first_vertex, first_instance]) => {
            global.render_bundle_encoder_draw(bundle, vertices, instances, first_vertex, first_instance)
        }
        PassCommand::DrawIndexed(indices, instances, first_index, base_vertex, first_instance) => global
            .render_bundle_encoder_draw_indexed(bundle, indices, instances, first_index, base_vertex, first_instance),
        PassCommand::DrawIndirect(buffer, offset) => global.render_bundle_encoder_draw_indirect(bundle, buffer, offset),
        PassCommand::DrawIndexedIndirect(buffer, offset) => {
            global.render_bundle_encoder_draw_indexed_indirect(bundle, buffer, offset)
        }
        _ => Ok(()),
    });
}
