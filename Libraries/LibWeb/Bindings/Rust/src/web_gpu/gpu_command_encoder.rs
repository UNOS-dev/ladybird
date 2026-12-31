/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUCommandEncoder, https://gpuweb.github.io/gpuweb/#gpucommandencoder

use core::cell::RefCell;
use std::rc::Rc;

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::client::Handle;
use libwebgpu_rust::messages::{Command, Message, PassCommand};
use libwebgpu_rust::wgpu_core::id::CommandEncoderId;

use super::descriptions::{self, Kept};
use super::gpu_buffer::GPUBuffer;
use super::gpu_command_buffer::GPUCommandBuffer;
use super::gpu_compute_pass_encoder::GPUComputePassEncoder;
use super::gpu_query_set::GPUQuerySet;
use super::gpu_render_pass_encoder::GPURenderPassEncoder;
use super::gpu_types::{
    GPUCommandBufferDescriptor, GPUComputePassDescriptor, GPUExtent3D, GPURenderPassDescriptor, GPUTexelCopyBufferInfo,
    GPUTexelCopyTextureInfo,
};
use super::objects::{Device, DeviceObject, label_of, text_of};
use super::recording::{EncoderState, Recording, debug_commands};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::UsvString;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpucommandencoder
#[derive(Trace)]
pub(crate) struct GPUCommandEncoder {
    #[gc(untraced)]
    device: Rc<Device>,
    #[gc(untraced)]
    label: RefCell<UsvString>,
    #[gc(untraced)]
    recording: Recording<Command>,
}

impl Wrappable for GPUCommandEncoder {}

debug_commands!(GPUCommandEncoder, Command);

impl GPUCommandEncoder {
    pub(super) fn create(vm: &Vm, device: &Rc<Device>, label: UsvString) -> Ref<Self> {
        allocate(vm, |_| Self {
            device: device.clone(),
            label: RefCell::new(label),
            recording: Recording::new(),
        })
    }

    pub(super) fn device(&self) -> &Rc<Device> {
        &self.device
    }

    /// Locks the encoder for a pass, or says that the pass can't be recorded in it.
    fn lock_for_pass(&self) -> bool {
        let is_open = self.recording.validate_state(&self.device);
        if is_open {
            self.recording.set_state(EncoderState::Locked);
        }
        is_open
    }

    /// Takes in a pass that has ended.
    /// https://gpuweb.github.io/gpuweb/#dom-gpurenderpassencoder-end
    pub(super) fn end_pass(
        &self,
        recording: &Recording<PassCommand>,
        command: impl FnOnce(Vec<PassCommand>) -> Command,
    ) {
        // 3. If parentEncoder.[[state]] is not "locked", generate a validation error.
        if self.recording.state() != EncoderState::Locked {
            self.device
                .validation_error("The encoder of the pass was finished before the pass ended");
            return;
        }
        self.recording.set_state(EncoderState::Open);
        let (commands, kept, error) = recording.take();
        if let Some(error) = error {
            self.recording.invalidate(&error);
        }
        self.recording.push_unchecked(command(commands), kept);
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-beginrenderpass
    pub(crate) fn begin_render_pass(
        this: &Ref<Self>,
        cx: &BrandedCallContext<'_>,
        descriptor: GPURenderPassDescriptor<'_>,
    ) -> WebIdlResult<Ref<GPURenderPassEncoder>> {
        let mut kept = Kept::new();
        let description = descriptions::render_pass(&descriptor, &mut kept)?;
        let is_valid = this.lock_for_pass();
        Ok(GPURenderPassEncoder::create(
            cx.vm(),
            *this,
            descriptor.parent.label,
            description,
            kept,
            is_valid,
        ))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-begincomputepass
    pub(crate) fn begin_compute_pass(
        this: &Ref<Self>,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUComputePassDescriptor,
    ) -> WebIdlResult<Ref<GPUComputePassEncoder>> {
        let mut kept = Kept::new();
        let description = descriptions::compute_pass(&descriptor, &mut kept);
        let is_valid = this.lock_for_pass();
        Ok(GPUComputePassEncoder::create(
            cx.vm(),
            *this,
            descriptor.parent.label,
            description,
            kept,
            is_valid,
        ))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-copybuffertobuffer
    pub(crate) fn copy_whole_buffer_to_buffer(
        &self,
        cx: &BrandedCallContext<'_>,
        source: Ref<GPUBuffer>,
        destination: Ref<GPUBuffer>,
        size: Option<u64>,
    ) -> WebIdlResult<()> {
        self.copy_buffer_to_buffer(cx, source, 0, destination, 0, size)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-copybuffertobuffer
    pub(crate) fn copy_buffer_to_buffer(
        &self,
        _: &BrandedCallContext<'_>,
        source: Ref<GPUBuffer>,
        source_offset: u64,
        destination: Ref<GPUBuffer>,
        destination_offset: u64,
        size: Option<u64>,
    ) -> WebIdlResult<()> {
        self.recording.push(&self.device, |kept| {
            kept.push(source.object().handle());
            kept.push(destination.object().handle());
            Command::CopyBufferToBuffer {
                source: source.object().id(),
                source_offset,
                destination: destination.object().id(),
                destination_offset,
                size,
            }
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-copybuffertotexture
    pub(crate) fn copy_buffer_to_texture(
        &self,
        _: &BrandedCallContext<'_>,
        source: GPUTexelCopyBufferInfo,
        destination: GPUTexelCopyTextureInfo,
        copy_size: GPUExtent3D,
    ) -> WebIdlResult<()> {
        let mut named = Kept::new();
        let destination = descriptions::texture_info(&destination, &mut named)?;
        let size = descriptions::extent(&copy_size)?;
        self.recording.push(&self.device, |kept| {
            kept.append(&mut named);
            Command::CopyBufferToTexture(descriptions::buffer_info(&source, kept), destination, size)
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-copytexturetobuffer
    pub(crate) fn copy_texture_to_buffer(
        &self,
        _: &BrandedCallContext<'_>,
        source: GPUTexelCopyTextureInfo,
        destination: GPUTexelCopyBufferInfo,
        copy_size: GPUExtent3D,
    ) -> WebIdlResult<()> {
        let mut named = Kept::new();
        let source = descriptions::texture_info(&source, &mut named)?;
        let size = descriptions::extent(&copy_size)?;
        self.recording.push(&self.device, |kept| {
            kept.append(&mut named);
            Command::CopyTextureToBuffer(source, descriptions::buffer_info(&destination, kept), size)
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-copytexturetotexture
    pub(crate) fn copy_texture_to_texture(
        &self,
        _: &BrandedCallContext<'_>,
        source: GPUTexelCopyTextureInfo,
        destination: GPUTexelCopyTextureInfo,
        copy_size: GPUExtent3D,
    ) -> WebIdlResult<()> {
        let mut named = Kept::new();
        let source = descriptions::texture_info(&source, &mut named)?;
        let destination = descriptions::texture_info(&destination, &mut named)?;
        let size = descriptions::extent(&copy_size)?;
        self.recording.push(&self.device, |kept| {
            kept.append(&mut named);
            Command::CopyTextureToTexture(source, destination, size)
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-clearbuffer
    pub(crate) fn clear_buffer(
        &self,
        _: &BrandedCallContext<'_>,
        buffer: Ref<GPUBuffer>,
        offset: u64,
        size: Option<u64>,
    ) -> WebIdlResult<()> {
        self.recording.push(&self.device, |kept| {
            kept.push(buffer.object().handle());
            Command::ClearBuffer(buffer.object().id(), offset, size)
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-resolvequeryset
    pub(crate) fn resolve_query_set(
        &self,
        _: &BrandedCallContext<'_>,
        query_set: Ref<GPUQuerySet>,
        first_query: u32,
        query_count: u32,
        destination: Ref<GPUBuffer>,
        destination_offset: u64,
    ) -> WebIdlResult<()> {
        self.recording.push(&self.device, |kept| {
            kept.push(query_set.object().handle());
            kept.push(destination.object().handle());
            Command::ResolveQuerySet {
                query_set: query_set.object().id(),
                first: first_query,
                count: query_count,
                destination: destination.object().id(),
                offset: destination_offset,
            }
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucommandencoder-finish
    pub(crate) fn finish(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUCommandBufferDescriptor,
    ) -> WebIdlResult<Ref<GPUCommandBuffer>> {
        let state = self.recording.state();
        self.recording.set_state(EncoderState::Ended);
        let (commands, kept, error) = self.recording.take();
        let error = match state {
            EncoderState::Open => error,
            EncoderState::Locked => Some("The encoder was finished while a pass of it had not ended".to_string()),
            EncoderState::Ended => Some("The encoder has been finished already".to_string()),
        };
        let encoder: Handle<CommandEncoderId> = self.device.client().name();
        let label = label_of(&descriptor.parent.label);
        let buffer = DeviceObject::new(&self.device, descriptor.parent.label);
        self.device.send(&Message::Finish {
            device: self.device.id(),
            encoder: encoder.id(),
            buffer: buffer.id(),
            label,
            commands,
            error,
        });
        drop(kept);
        Ok(GPUCommandBuffer::create(cx.vm(), buffer))
    }
}
