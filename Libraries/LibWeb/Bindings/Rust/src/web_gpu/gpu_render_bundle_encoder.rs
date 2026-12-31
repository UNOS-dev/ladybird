/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPURenderBundleEncoder, https://gpuweb.github.io/gpuweb/#gpurenderbundleencoder

use core::cell::RefCell;
use std::rc::Rc;

use libjs_rust::api::{Gc, Trace, TypedArrayBase, Vm};
use libwebgpu_rust::messages::{Message, PassCommand};
use libwebgpu_rust::wgpu_core::command::RenderBundleEncoderDescriptor;

use super::gpu_bind_group::GPUBindGroup;
use super::gpu_buffer::GPUBuffer;
use super::gpu_render_bundle::GPURenderBundle;
use super::gpu_render_pipeline::GPURenderPipeline;
use super::gpu_types::{GPUIndexFormat, GPURenderBundleDescriptor};
use super::objects::{Device, DeviceObject, label_of, text_of};
use super::recording::{EncoderState, Recording, binding_commands, debug_commands, offsets_of_array, render_commands};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::UsvString;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpurenderbundleencoder
#[derive(Trace)]
pub(crate) struct GPURenderBundleEncoder {
    #[gc(untraced)]
    device: Rc<Device>,
    #[gc(untraced)]
    label: RefCell<UsvString>,
    #[gc(untraced)]
    description: RenderBundleEncoderDescriptor<'static>,
    #[gc(untraced)]
    recording: Recording<PassCommand>,
}

impl Wrappable for GPURenderBundleEncoder {}

debug_commands!(GPURenderBundleEncoder, PassCommand);
binding_commands!(GPURenderBundleEncoder);
render_commands!(GPURenderBundleEncoder);

impl GPURenderBundleEncoder {
    pub(super) fn create(
        vm: &Vm,
        device: &Rc<Device>,
        label: UsvString,
        description: RenderBundleEncoderDescriptor<'static>,
    ) -> Ref<Self> {
        allocate(vm, |_| Self {
            device: device.clone(),
            label: RefCell::new(label),
            description,
            recording: Recording::new(),
        })
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpurenderbundleencoder-finish
    pub(crate) fn finish(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPURenderBundleDescriptor,
    ) -> WebIdlResult<Ref<GPURenderBundle>> {
        let was_open = self.recording.state() == EncoderState::Open;
        self.recording.set_state(EncoderState::Ended);
        let (commands, kept, error) = self.recording.take();
        let error = if was_open {
            error
        } else {
            Some("The encoder has been finished already".to_string())
        };
        let label = label_of(&descriptor.parent.label);
        let bundle = DeviceObject::new(&self.device, descriptor.parent.label);
        self.device.send(&Message::CreateRenderBundle {
            device: self.device.id(),
            bundle: bundle.id(),
            encoder: self.description.clone(),
            label,
            commands,
            error,
        });
        drop(kept);
        Ok(GPURenderBundle::create(cx.vm(), bundle))
    }
}
