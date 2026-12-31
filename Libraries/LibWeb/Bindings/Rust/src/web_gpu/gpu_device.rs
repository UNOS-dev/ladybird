/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUDevice, https://gpuweb.github.io/gpuweb/#gpudevice

use core::cell::RefCell;
use core::ffi::c_void;
use core::ptr::NonNull;
use std::rc::Rc;

use libjs_rust::api::{Gc, GcWeak, Realm, Trace, Vm};
use libwebgpu_rust::client::{Handle, News};
use libwebgpu_rust::messages::{Answer, ErrorKind, Message};
use libwebgpu_rust::wgpu_core::binding_model::{
    BindGroupDescriptor, BindGroupLayoutDescriptor, PipelineLayoutDescriptor,
};
use libwebgpu_rust::wgpu_core::command::RenderBundleEncoderDescriptor;
use libwebgpu_rust::wgpu_core::id::{DeviceId, QueueId};
use libwebgpu_rust::wgpu_core::resource::{BufferDescriptor, QuerySetDescriptor, SamplerDescriptor};
use libwebgpu_rust::wgpu_types as wgt;

use super::descriptions::{self, Kept, flags};
use super::external_image::{frame_of, message_with_image};
use super::gpu_adapter_info::GPUAdapterInfo;
use super::gpu_bind_group::GPUBindGroup;
use super::gpu_bind_group_layout::GPUBindGroupLayout;
use super::gpu_buffer::GPUBuffer;
use super::gpu_command_encoder::GPUCommandEncoder;
use super::gpu_compute_pipeline::GPUComputePipeline;
use super::gpu_device_lost_info::GPUDeviceLostInfo;
use super::gpu_error::AnyGPUError;
use super::gpu_external_texture::GPUExternalTexture;
use super::gpu_pipeline_error::GPUPipelineError;
use super::gpu_pipeline_layout::GPUPipelineLayout;
use super::gpu_query_set::GPUQuerySet;
use super::gpu_queue::GPUQueue;
use super::gpu_render_bundle_encoder::GPURenderBundleEncoder;
use super::gpu_render_pipeline::GPURenderPipeline;
use super::gpu_sampler::GPUSampler;
use super::gpu_shader_module::GPUShaderModule;
use super::gpu_supported_features::GPUSupportedFeatures;
use super::gpu_supported_limits::GPUSupportedLimits;
use super::gpu_texture::{GPUTexture, TextureFacts};
use super::gpu_types::{
    GPUBindGroupDescriptor, GPUBindGroupLayoutDescriptor, GPUBufferDescriptor, GPUCommandEncoderDescriptor,
    GPUComputePipelineDescriptor, GPUErrorFilter, GPUExternalTextureDescriptor, GPUPipelineLayoutDescriptor,
    GPUQuerySetDescriptor, GPUQueryType, GPURenderBundleEncoderDescriptor, GPURenderPipelineDescriptor,
    GPUSamplerDescriptor, GPUShaderModuleDescriptor, GPUTextureDescriptor, GPUTextureDimension, GPUTextureFormat,
    HTMLVideoElementOrVideoFrame,
};
use super::gpu_uncaptured_error_event::GPUUncapturedErrorEvent;
use super::objects::{Device, DeviceObject, dom_exception, label_of, range_error, type_error};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::UsvString;
use crate::bindings::event_target::{CppEventTarget, GetTheParent};
use crate::bindings::interface::{Ref, Wrappable, allocate, with_temporary_execution_context_and_callbacks};
use crate::bindings::promise::{TaskSource, queue_a_global_task};
use crate::bindings::world::{BrandedCallContext, Promise, StoredPromise};
use crate::web_gl::state::reject_texture_image_source_that_is_not_origin_clean;
use crate::web_gl::web_gl_rendering_context_overloads::TexImageSource;

// https://gpuweb.github.io/gpuweb/#gpudevice
#[derive(Trace)]
pub(crate) struct GPUDevice {
    event_target: CppEventTarget,
    realm: Gc<Realm>,
    #[gc(untraced)]
    device: Rc<Device>,
    #[gc(untraced)]
    label: RefCell<UsvString>,
    features: Ref<GPUSupportedFeatures>,
    limits: Ref<GPUSupportedLimits>,
    adapter_info: Ref<GPUAdapterInfo>,
    queue: Ref<GPUQueue>,
    lost: StoredPromise,
}

impl Wrappable for GPUDevice {
    fn relevant_realm(&self) -> Option<Gc<Realm>> {
        Some(self.realm)
    }

    fn cpp_parent(&self) -> Option<NonNull<c_void>> {
        self.event_target.as_cpp_parent()
    }
}

impl GetTheParent for GPUDevice {
    fn get_the_parent(&self) -> Option<CppEventTarget> {
        None
    }
}

impl GPUDevice {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn create(
        vm: &Vm,
        realm: Gc<Realm>,
        handle: Handle<DeviceId>,
        queue: Handle<QueueId>,
        label: UsvString,
        queue_label: UsvString,
        features: wgt::Features,
        limits: wgt::Limits,
        adapter_info: Ref<GPUAdapterInfo>,
    ) -> Ref<Self> {
        let device = Device::new(handle, queue, features, limits.clone());
        let features = GPUSupportedFeatures::create(vm, features);
        let limits = GPUSupportedLimits::create(vm, limits);
        let queue = GPUQueue::create(vm, device.clone(), queue_label);
        let lost = StoredPromise::create(vm, realm);
        let object = allocate(vm, |_| Self {
            event_target: CppEventTarget::new(),
            realm,
            device,
            label: RefCell::new(label),
            features,
            limits,
            adapter_info,
            queue,
            lost,
        });
        object.event_target.set_owner(object);
        let weak = GcWeak::new(vm.heap(), object);
        object.device.client().watch(object.device.id(), move |news| {
            let Some(device) = weak.get() else { return };
            let vm = Vm::of_this_thread();
            with_temporary_execution_context_and_callbacks(device.realm, || match news {
                News::Error(kind, message) => Self::report(vm, device, kind, &message),
                News::Lost { destroyed, message } => Self::lose(vm, device, destroyed, &message),
            });
        });
        object
    }

    pub(super) fn device(&self) -> &Rc<Device> {
        &self.device
    }

    /// https://gpuweb.github.io/gpuweb/#abstract-opdef-dispatch-error, for an error that no scope caught
    // FIXME: Say the error in the console if no listener prevents that.
    fn report(vm: &Vm, device: Ref<Self>, kind: ErrorKind, message: &str) {
        let error = AnyGPUError::create(vm, kind, message);
        let event = GPUUncapturedErrorEvent::create(vm, device.realm, error);
        device.event_target.dispatch_event(event);
    }

    /// https://gpuweb.github.io/gpuweb/#lose-the-device
    pub(super) fn lose(vm: &Vm, device: Ref<Self>, destroyed: bool, message: &str) {
        if device.device.lose() {
            device
                .lost
                .resolve(vm, GPUDeviceLostInfo::create(vm, destroyed, message));
        }
    }

    pub(crate) fn features(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Ref<GPUSupportedFeatures>> {
        Ok(self.features)
    }

    pub(crate) fn limits(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Ref<GPUSupportedLimits>> {
        Ok(self.limits)
    }

    pub(crate) fn adapter_info(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Ref<GPUAdapterInfo>> {
        Ok(self.adapter_info)
    }

    pub(crate) fn queue(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Ref<GPUQueue>> {
        Ok(self.queue)
    }

    pub(crate) fn lost<'w>(&self, cx: &BrandedCallContext<'w>) -> WebIdlResult<Promise<'w>> {
        Ok(self.lost.load(cx))
    }

    pub(crate) fn label(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<UsvString> {
        Ok(self.label.borrow().clone())
    }

    pub(crate) fn set_label(&self, _: &BrandedCallContext<'_>, value: UsvString) -> WebIdlResult<()> {
        self.label.replace(value);
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-destroy
    // FIXME: Unmap the buffers of the device.
    pub(crate) fn destroy(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        self.device.send(&Message::DestroyDevice(self.device.id()));
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createbuffer
    pub(crate) fn create_buffer(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUBufferDescriptor,
    ) -> WebIdlResult<Ref<GPUBuffer>> {
        // 1. If descriptor.mappedAtCreation is true and descriptor.size is not a multiple of 4, throw a RangeError.
        if descriptor.mapped_at_creation && descriptor.size % 4 != 0 {
            return Err(range_error(
                "The size of a buffer that is mapped at creation must be a multiple of 4",
            ));
        }
        // NB: A buffer that no device has can't be mapped either.
        if descriptor.mapped_at_creation && descriptor.size > self.device.limits().max_buffer_size {
            return Err(range_error("The buffer is too large"));
        }
        let label = label_of(&descriptor.parent.label);
        let object = DeviceObject::new(&self.device, descriptor.parent.label);
        self.device.send(&Message::CreateBuffer(
            self.device.id(),
            object.id(),
            BufferDescriptor {
                label,
                size: descriptor.size,
                usage: flags!(wgt::BufferUsages, descriptor.usage),
                mapped_at_creation: descriptor.mapped_at_creation,
            },
        ));
        Ok(GPUBuffer::create(
            cx.vm(),
            object,
            descriptor.size,
            descriptor.usage,
            descriptor.mapped_at_creation,
        ))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createtexture
    pub(crate) fn create_texture(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUTextureDescriptor,
    ) -> WebIdlResult<Ref<GPUTexture>> {
        let size = descriptions::extent(&descriptor.size)?;
        self.device.format(descriptor.format)?;
        let view_formats = self.device.formats(descriptor.view_formats)?;
        let facts = TextureFacts {
            size,
            mip_level_count: descriptor.mip_level_count,
            sample_count: descriptor.sample_count,
            dimension: descriptor.dimension,
            format: descriptor.format,
            usage: descriptor.usage,
        };
        Ok(GPUTexture::create(
            cx.vm(),
            &self.device,
            descriptor.parent.label,
            facts,
            wgt::TextureUsages::empty(),
            view_formats,
        ))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-importexternaltexture
    // FIXME: Give the page the same external texture for as long as the video shows the same frame.
    // FIXME: Respect the color space of the descriptor.
    pub(crate) fn import_external_texture(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUExternalTextureDescriptor,
    ) -> WebIdlResult<Ref<GPUExternalTexture>> {
        // 2. Let usability be ? check the usability of the image argument(source).
        let source = match descriptor.source {
            HTMLVideoElementOrVideoFrame::HTMLVideoElement(video) => TexImageSource::HTMLVideoElement(video),
            HTMLVideoElementOrVideoFrame::VideoFrame(frame) => TexImageSource::VideoFrame(frame),
        };
        // 4. If source is not origin-clean, throw a SecurityError and return.
        reject_texture_image_source_that_is_not_origin_clean(&source)?;
        let frame = frame_of(&source);
        if frame.is_none() {
            // 3. If usability is not good, generate a validation error, and return an invalid GPUExternalTexture.
            if matches!(source, TexImageSource::VideoFrame(_)) {
                return Err(dom_exception("InvalidStateError", "The frame is closed"));
            }
            self.device.validation_error("The video has no picture");
        }
        // 5. Let data be the result of converting the current image contents of source into the color space, with
        //    premultiplied alpha.
        let side = |length: i32| u32::try_from(length).unwrap_or(1).max(1);
        let texture = GPUTexture::create(
            cx.vm(),
            &self.device,
            descriptor.parent.label,
            TextureFacts {
                size: wgt::Extent3d {
                    width: frame.as_ref().map_or(1, |frame| side(frame.width())),
                    height: frame.as_ref().map_or(1, |frame| side(frame.height())),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: GPUTextureDimension::_2d,
                format: GPUTextureFormat::Rgba8unorm,
                usage: (wgt::TextureUsages::TEXTURE_BINDING | wgt::TextureUsages::COPY_DST).bits(),
            },
            wgt::TextureUsages::empty(),
            Vec::new(),
        );
        if let Some(frame) = &frame {
            let Some(message) = message_with_image(&self.device, texture.object().id(), frame) else {
                return Err(dom_exception("OperationError", "There is no memory for the picture"));
            };
            self.device.send(&message);
        }
        // 6. Let result be a new GPUExternalTexture object wrapping data.
        let result = GPUExternalTexture::create(cx.vm(), texture);
        match source {
            // 7. If source is an HTMLVideoElement, queue an automatic expiry task.
            TexImageSource::HTMLVideoElement(_) => {
                queue_a_global_task(
                    cx.vm(),
                    self.realm.global_object(),
                    TaskSource::Unspecified,
                    texture,
                    |_, texture| texture.destroy_on_server(),
                );
            }
            // NB: The one of a VideoFrame expires when the frame is closed.
            TexImageSource::VideoFrame(frame) => {
                let device = self.device.clone();
                let handle = texture.object().handle();
                frame.when_closed(move || device.send(&Message::DestroyTexture(handle.id())));
            }
            _ => {}
        }
        Ok(result)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createsampler
    pub(crate) fn create_sampler(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUSamplerDescriptor,
    ) -> WebIdlResult<Ref<GPUSampler>> {
        let label = label_of(&descriptor.parent.label);
        let object = DeviceObject::new(&self.device, descriptor.parent.label);
        self.device.send(&Message::CreateSampler(
            self.device.id(),
            object.id(),
            SamplerDescriptor {
                label,
                address_modes: [
                    descriptor.address_mode_u.into(),
                    descriptor.address_mode_v.into(),
                    descriptor.address_mode_w.into(),
                ],
                mag_filter: descriptor.mag_filter.into(),
                min_filter: descriptor.min_filter.into(),
                mipmap_filter: descriptor.mipmap_filter.into(),
                lod_min_clamp: descriptor.lod_min_clamp,
                lod_max_clamp: descriptor.lod_max_clamp,
                compare: descriptor.compare.map(Into::into),
                anisotropy_clamp: descriptor.max_anisotropy,
                border_color: None,
            },
        ));
        Ok(GPUSampler::create(cx.vm(), object))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createbindgrouplayout
    pub(crate) fn create_bind_group_layout(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUBindGroupLayoutDescriptor,
    ) -> WebIdlResult<Ref<GPUBindGroupLayout>> {
        let entries = descriptor
            .entries
            .iter()
            .map(|entry| descriptions::layout_entry(&self.device, entry))
            .collect::<WebIdlResult<Vec<_>>>()?;
        let label = label_of(&descriptor.parent.label);
        let object = DeviceObject::new(&self.device, descriptor.parent.label);
        let (device, layout) = (self.device.id(), object.id());
        self.device
            .send(&match entries.into_iter().collect::<Result<Vec<_>, _>>() {
                Ok(entries) => Message::CreateBindGroupLayout(
                    device,
                    layout,
                    BindGroupLayoutDescriptor {
                        label,
                        entries: entries.into(),
                    },
                ),
                Err(message) => Message::CreateInvalidBindGroupLayout(device, layout, message.to_string()),
            });
        Ok(GPUBindGroupLayout::create(cx.vm(), object))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createpipelinelayout
    pub(crate) fn create_pipeline_layout(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUPipelineLayoutDescriptor<'_>,
    ) -> WebIdlResult<Ref<GPUPipelineLayout>> {
        let label = label_of(&descriptor.parent.label);
        let layouts: Vec<_> = descriptor
            .bind_group_layouts
            .values()
            .iter()
            .map(|layout| layout.map(|layout| layout.object().id()))
            .collect();
        let object = DeviceObject::new(&self.device, descriptor.parent.label);
        self.device.send(&Message::CreatePipelineLayout(
            self.device.id(),
            object.id(),
            PipelineLayoutDescriptor {
                label,
                bind_group_layouts: layouts.into(),
                immediate_size: descriptor.immediate_size,
            },
        ));
        Ok(GPUPipelineLayout::create(cx.vm(), object))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createbindgroup
    pub(crate) fn create_bind_group(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUBindGroupDescriptor<'_>,
    ) -> WebIdlResult<Ref<GPUBindGroup>> {
        let mut kept = Kept::new();
        let entries: Vec<_> = descriptor
            .entries
            .values()
            .iter()
            .map(|entry| descriptions::group_entry(entry, &mut kept))
            .collect();
        let label = label_of(&descriptor.parent.label);
        let object = DeviceObject::new(&self.device, descriptor.parent.label);
        self.device.send(&Message::CreateBindGroup(
            self.device.id(),
            object.id(),
            BindGroupDescriptor {
                label,
                layout: descriptor.layout.object().id(),
                entries: entries.into(),
            },
        ));
        Ok(GPUBindGroup::create(cx.vm(), object))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createshadermodule
    pub(crate) fn create_shader_module(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUShaderModuleDescriptor<'_>,
    ) -> WebIdlResult<Ref<GPUShaderModule>> {
        Ok(GPUShaderModule::create(cx.vm(), &self.device, descriptor))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createcomputepipeline
    pub(crate) fn create_compute_pipeline(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUComputePipelineDescriptor,
    ) -> WebIdlResult<Ref<GPUComputePipeline>> {
        let description = descriptions::compute_pipeline(&descriptor);
        let object = DeviceObject::new(&self.device, descriptor.parent.parent.label);
        self.device.send(&Message::CreateComputePipeline(
            None,
            self.device.id(),
            object.id(),
            description,
        ));
        Ok(GPUComputePipeline::create(cx.vm(), object))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createrenderpipeline
    pub(crate) fn create_render_pipeline(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPURenderPipelineDescriptor,
    ) -> WebIdlResult<Ref<GPURenderPipeline>> {
        let description = descriptions::render_pipeline(&self.device, &descriptor)?;
        let object = DeviceObject::new(&self.device, descriptor.parent.parent.label);
        self.device.send(&Message::CreateRenderPipeline(
            None,
            self.device.id(),
            object.id(),
            Box::new(description),
        ));
        Ok(GPURenderPipeline::create(cx.vm(), object))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createcomputepipelineasync
    pub(crate) fn create_compute_pipeline_async(
        &self,
        _: &BrandedCallContext<'_>,
        promise: StoredPromise,
        descriptor: GPUComputePipelineDescriptor,
    ) -> WebIdlResult<()> {
        let description = descriptions::compute_pipeline(&descriptor);
        let object = DeviceObject::new(&self.device, descriptor.parent.parent.label);
        let (device, pipeline) = (self.device.id(), object.id());
        self.device.request_for_promise(
            promise,
            |request| Message::CreateComputePipeline(Some(request), device, pipeline, description),
            move |vm, _, promise, answer| match answer {
                Some(Answer::Pipeline(_, Err((kind, message)))) => {
                    promise.reject(vm, GPUPipelineError::create(vm, kind, &message));
                }
                // NB: A pipeline of a device that is lost is one that does nothing.
                _ => promise.resolve(vm, GPUComputePipeline::create(vm, object)),
            },
        );
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createrenderpipelineasync
    pub(crate) fn create_render_pipeline_async(
        &self,
        _: &BrandedCallContext<'_>,
        promise: StoredPromise,
        descriptor: GPURenderPipelineDescriptor,
    ) -> WebIdlResult<()> {
        let description = Box::new(descriptions::render_pipeline(&self.device, &descriptor)?);
        let object = DeviceObject::new(&self.device, descriptor.parent.parent.label);
        let (device, pipeline) = (self.device.id(), object.id());
        self.device.request_for_promise(
            promise,
            |request| Message::CreateRenderPipeline(Some(request), device, pipeline, description),
            move |vm, _, promise, answer| match answer {
                Some(Answer::Pipeline(_, Err((kind, message)))) => {
                    promise.reject(vm, GPUPipelineError::create(vm, kind, &message));
                }
                _ => promise.resolve(vm, GPURenderPipeline::create(vm, object)),
            },
        );
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createcommandencoder
    pub(crate) fn create_command_encoder(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUCommandEncoderDescriptor,
    ) -> WebIdlResult<Ref<GPUCommandEncoder>> {
        Ok(GPUCommandEncoder::create(
            cx.vm(),
            &self.device,
            descriptor.parent.label,
        ))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createrenderbundleencoder
    pub(crate) fn create_render_bundle_encoder(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPURenderBundleEncoderDescriptor,
    ) -> WebIdlResult<Ref<GPURenderBundleEncoder>> {
        let layout = descriptor.parent;
        let color_formats = layout
            .color_formats
            .into_iter()
            .map(|format| format.map(|format| self.device.format(format)).transpose())
            .collect::<WebIdlResult<Vec<_>>>()?;
        let depth_stencil = layout
            .depth_stencil_format
            .map(|format| self.device.format(format))
            .transpose()?
            .map(|format| wgt::RenderBundleDepthStencil {
                format,
                depth_read_only: descriptor.depth_read_only,
                stencil_read_only: descriptor.stencil_read_only,
            });
        let description = RenderBundleEncoderDescriptor {
            label: label_of(&layout.parent.label),
            color_formats: color_formats.into(),
            depth_stencil,
            sample_count: layout.sample_count,
            multiview: None,
        };
        Ok(GPURenderBundleEncoder::create(
            cx.vm(),
            &self.device,
            layout.parent.label,
            description,
        ))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createqueryset
    pub(crate) fn create_query_set(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUQuerySetDescriptor,
    ) -> WebIdlResult<Ref<GPUQuerySet>> {
        // 1. If descriptor.type is "timestamp", but "timestamp-query" is not enabled for this, throw a TypeError.
        let ty = match descriptor.r#type {
            GPUQueryType::Occlusion => wgt::QueryType::Occlusion,
            GPUQueryType::Timestamp if self.features.has(super::gpu_types::GPUFeatureName::TimestampQuery) => {
                wgt::QueryType::Timestamp
            }
            GPUQueryType::Timestamp => return Err(type_error("The device does not have the feature timestamp-query")),
        };
        let label = label_of(&descriptor.parent.label);
        let object = DeviceObject::new(&self.device, descriptor.parent.label);
        self.device.send(&Message::CreateQuerySet(
            self.device.id(),
            object.id(),
            QuerySetDescriptor {
                label,
                ty,
                count: descriptor.count,
            },
        ));
        Ok(GPUQuerySet::create(
            cx.vm(),
            object,
            descriptor.r#type,
            descriptor.count,
        ))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-pusherrorscope
    pub(crate) fn push_error_scope(&self, _: &BrandedCallContext<'_>, filter: GPUErrorFilter) -> WebIdlResult<()> {
        let kind = match filter {
            GPUErrorFilter::Validation => ErrorKind::Validation,
            GPUErrorFilter::OutOfMemory => ErrorKind::OutOfMemory,
            GPUErrorFilter::Internal => ErrorKind::Internal,
        };
        self.device.send(&Message::PushErrorScope(self.device.id(), kind));
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-poperrorscope
    pub(crate) fn pop_error_scope(&self, _: &BrandedCallContext<'_>, promise: StoredPromise) -> WebIdlResult<()> {
        let device = self.device.id();
        self.device.request_for_promise(
            promise,
            |request| Message::PopErrorScope(request, device),
            |vm, _, promise, answer| match answer {
                Some(Answer::ErrorScope(_, Err(message))) => {
                    promise.reject_with_exception(vm, dom_exception("OperationError", &message));
                }
                Some(Answer::ErrorScope(_, Ok(Some((kind, message))))) => {
                    promise.resolve(vm, Some(AnyGPUError::create(vm, kind, &message)));
                }
                _ => promise.resolve(vm, None::<AnyGPUError>),
            },
        );
        Ok(())
    }
}
