/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUComputePassEncoder, https://gpuweb.github.io/gpuweb/#gpucomputepassencoder

use core::cell::RefCell;
use std::rc::Rc;

use libjs_rust::api::{Gc, Trace, TypedArrayBase, Vm};
use libwebgpu_rust::messages::{Command, PassCommand};
use libwebgpu_rust::wgpu_core::command::ComputePassDescriptor;

use super::descriptions::Kept;
use super::gpu_bind_group::GPUBindGroup;
use super::gpu_buffer::GPUBuffer;
use super::gpu_command_encoder::GPUCommandEncoder;
use super::gpu_compute_pipeline::GPUComputePipeline;
use super::objects::{Device, text_of};
use super::recording::{EncoderState, Recording, binding_commands, debug_commands, offsets_of_array};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::UsvString;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpucomputepassencoder
#[derive(Trace)]
pub(crate) struct GPUComputePassEncoder {
    #[gc(untraced)]
    device: Rc<Device>,
    encoder: Ref<GPUCommandEncoder>,
    #[gc(untraced)]
    label: RefCell<UsvString>,
    /// What the pass begins with, until it has ended.
    #[gc(untraced)]
    description: RefCell<Option<ComputePassDescriptor<'static>>>,
    /// Whether the encoder could begin a pass, without which nothing of this one gets there.
    #[gc(untraced)]
    is_valid: bool,
    #[gc(untraced)]
    recording: Recording<PassCommand>,
}

impl Wrappable for GPUComputePassEncoder {}

debug_commands!(GPUComputePassEncoder, PassCommand);
binding_commands!(GPUComputePassEncoder);

impl GPUComputePassEncoder {
    pub(super) fn create(
        vm: &Vm,
        encoder: Ref<GPUCommandEncoder>,
        label: UsvString,
        description: ComputePassDescriptor<'static>,
        kept: Kept,
        is_valid: bool,
    ) -> Ref<Self> {
        let recording = Recording::new();
        for handle in kept {
            recording.keep(handle);
        }
        allocate(vm, |_| Self {
            device: encoder.device().clone(),
            encoder,
            label: RefCell::new(label),
            description: RefCell::new(Some(description)),
            is_valid,
            recording,
        })
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucomputepassencoder-end
    pub(crate) fn end(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        // 1. If this.[[state]] is not "open", generate a validation error and return.
        if !self.recording.validate_state(&self.device) {
            return Ok(());
        }
        self.recording.set_state(EncoderState::Ended);
        let description = self
            .description
            .take()
            .expect("a pass that has not ended has its description");
        if self.is_valid {
            self.encoder
                .end_pass(&self.recording, |commands| Command::ComputePass(description, commands));
        } else {
            // What the encoder said when the pass began is for finish() to say.
            self.recording.take();
        }
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucomputepassencoder-setpipeline
    pub(crate) fn set_pipeline(
        &self,
        _: &BrandedCallContext<'_>,
        pipeline: Ref<GPUComputePipeline>,
    ) -> WebIdlResult<()> {
        self.recording.push(&self.device, |kept| {
            kept.push(pipeline.object().handle());
            PassCommand::SetComputePipeline(pipeline.object().id())
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucomputepassencoder-dispatchworkgroups
    pub(crate) fn dispatch_workgroups(
        &self,
        _: &BrandedCallContext<'_>,
        workgroup_count_x: u32,
        workgroup_count_y: u32,
        workgroup_count_z: u32,
    ) -> WebIdlResult<()> {
        self.recording.push(&self.device, |_| {
            PassCommand::Dispatch([workgroup_count_x, workgroup_count_y, workgroup_count_z])
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucomputepassencoder-dispatchworkgroupsindirect
    pub(crate) fn dispatch_workgroups_indirect(
        &self,
        _: &BrandedCallContext<'_>,
        indirect_buffer: Ref<GPUBuffer>,
        indirect_offset: u64,
    ) -> WebIdlResult<()> {
        self.recording.push(&self.device, |kept| {
            kept.push(indirect_buffer.object().handle());
            PassCommand::DispatchIndirect(indirect_buffer.object().id(), indirect_offset)
        });
        Ok(())
    }
}
