/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPURenderPassEncoder, https://gpuweb.github.io/gpuweb/#gpurenderpassencoder

use core::cell::RefCell;
use std::rc::Rc;

use libjs_rust::api::{Gc, MarkedVec, Trace, TypedArrayBase, Vm};
use libwebgpu_rust::messages::{Command, PassCommand};
use libwebgpu_rust::wgpu_core::command::RenderPassDescriptor;

use super::descriptions::{self, Kept};
use super::gpu_bind_group::GPUBindGroup;
use super::gpu_buffer::GPUBuffer;
use super::gpu_command_encoder::GPUCommandEncoder;
use super::gpu_render_bundle::GPURenderBundle;
use super::gpu_render_pipeline::GPURenderPipeline;
use super::gpu_types::{GPUColor, GPUIndexFormat};
use super::objects::{Device, text_of};
use super::recording::{EncoderState, Recording, binding_commands, debug_commands, offsets_of_array, render_commands};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::UsvString;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpurenderpassencoder
#[derive(Trace)]
pub(crate) struct GPURenderPassEncoder {
    #[gc(untraced)]
    device: Rc<Device>,
    encoder: Ref<GPUCommandEncoder>,
    #[gc(untraced)]
    label: RefCell<UsvString>,
    /// What the pass begins with, until it has ended.
    #[gc(untraced)]
    description: RefCell<Option<RenderPassDescriptor<'static>>>,
    /// Whether the encoder could begin a pass, without which nothing of this one gets there.
    #[gc(untraced)]
    is_valid: bool,
    #[gc(untraced)]
    recording: Recording<PassCommand>,
}

impl Wrappable for GPURenderPassEncoder {}

debug_commands!(GPURenderPassEncoder, PassCommand);
binding_commands!(GPURenderPassEncoder);
render_commands!(GPURenderPassEncoder);

impl GPURenderPassEncoder {
    pub(super) fn create(
        vm: &Vm,
        encoder: Ref<GPUCommandEncoder>,
        label: UsvString,
        description: RenderPassDescriptor<'static>,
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

    // https://gpuweb.github.io/gpuweb/#dom-gpurenderpassencoder-end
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
            self.encoder.end_pass(&self.recording, |commands| {
                Command::RenderPass(Box::new(description), commands)
            });
        } else {
            // What the encoder said when the pass began is for finish() to say.
            self.recording.take();
        }
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpurenderpassencoder-setviewport
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn set_viewport(
        &self,
        _: &BrandedCallContext<'_>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        min_depth: f32,
        max_depth: f32,
    ) -> WebIdlResult<()> {
        self.recording.push(&self.device, |_| {
            PassCommand::SetViewport([x, y, width, height, min_depth, max_depth])
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpurenderpassencoder-setscissorrect
    pub(crate) fn set_scissor_rect(
        &self,
        _: &BrandedCallContext<'_>,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    ) -> WebIdlResult<()> {
        self.recording
            .push(&self.device, |_| PassCommand::SetScissorRect([x, y, width, height]));
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpurenderpassencoder-setblendconstant
    pub(crate) fn set_blend_constant(&self, _: &BrandedCallContext<'_>, color: GPUColor) -> WebIdlResult<()> {
        let color = descriptions::color(&color)?;
        self.recording
            .push(&self.device, |_| PassCommand::SetBlendConstant(color));
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpurenderpassencoder-setstencilreference
    pub(crate) fn set_stencil_reference(&self, _: &BrandedCallContext<'_>, reference: u32) -> WebIdlResult<()> {
        self.recording
            .push(&self.device, |_| PassCommand::SetStencilReference(reference));
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpurenderpassencoder-beginocclusionquery
    pub(crate) fn begin_occlusion_query(&self, _: &BrandedCallContext<'_>, query_index: u32) -> WebIdlResult<()> {
        self.recording
            .push(&self.device, |_| PassCommand::BeginOcclusionQuery(query_index));
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpurenderpassencoder-endocclusionquery
    pub(crate) fn end_occlusion_query(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        self.recording.push(&self.device, |_| PassCommand::EndOcclusionQuery);
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpurenderpassencoder-executebundles
    pub(crate) fn execute_bundles(
        &self,
        _: &BrandedCallContext<'_>,
        bundles: MarkedVec<'_, Ref<GPURenderBundle>>,
    ) -> WebIdlResult<()> {
        self.recording.push(&self.device, |kept| {
            let ids = bundles
                .values()
                .iter()
                .map(|bundle| {
                    kept.push(bundle.object().handle());
                    bundle.object().id()
                })
                .collect();
            PassCommand::ExecuteBundles(ids)
        });
        Ok(())
    }
}
