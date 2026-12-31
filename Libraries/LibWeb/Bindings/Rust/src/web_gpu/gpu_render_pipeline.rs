/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPURenderPipeline, https://gpuweb.github.io/gpuweb/#gpurenderpipeline

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::messages::{Message, Pipeline};
use libwebgpu_rust::wgpu_core::id::RenderPipelineId;

use super::gpu_bind_group_layout::GPUBindGroupLayout;
use super::objects::{DeviceObject, labelled};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::UsvString;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpurenderpipeline
#[derive(Trace)]
pub(crate) struct GPURenderPipeline {
    #[gc(untraced)]
    object: DeviceObject<RenderPipelineId>,
}

impl Wrappable for GPURenderPipeline {}

labelled!(GPURenderPipeline);

impl GPURenderPipeline {
    pub(super) fn create(vm: &Vm, object: DeviceObject<RenderPipelineId>) -> Ref<Self> {
        allocate(vm, |_| Self { object })
    }

    pub(super) fn object(&self) -> &DeviceObject<RenderPipelineId> {
        &self.object
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpupipelinebase-getbindgrouplayout
    pub(crate) fn get_bind_group_layout(
        &self,
        cx: &BrandedCallContext<'_>,
        index: u32,
    ) -> WebIdlResult<Ref<GPUBindGroupLayout>> {
        let device = self.object.device();
        let layout = DeviceObject::new(device, UsvString::from_ascii(b""));
        device.send(&Message::GetBindGroupLayout(
            device.id(),
            Pipeline::Render(self.object.id()),
            index,
            layout.id(),
        ));
        Ok(GPUBindGroupLayout::create(cx.vm(), layout))
    }
}
