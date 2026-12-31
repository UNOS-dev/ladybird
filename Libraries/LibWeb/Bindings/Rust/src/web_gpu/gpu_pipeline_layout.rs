/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUPipelineLayout, https://gpuweb.github.io/gpuweb/#gpupipelinelayout

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::wgpu_core::id::PipelineLayoutId;

use super::objects::{DeviceObject, labelled};
use crate::bindings::interface::{Ref, Wrappable, allocate};

// https://gpuweb.github.io/gpuweb/#gpupipelinelayout
#[derive(Trace)]
pub(crate) struct GPUPipelineLayout {
    #[gc(untraced)]
    object: DeviceObject<PipelineLayoutId>,
}

impl Wrappable for GPUPipelineLayout {}

labelled!(GPUPipelineLayout);

impl GPUPipelineLayout {
    pub(super) fn create(vm: &Vm, object: DeviceObject<PipelineLayoutId>) -> Ref<Self> {
        allocate(vm, |_| Self { object })
    }

    pub(super) fn object(&self) -> &DeviceObject<PipelineLayoutId> {
        &self.object
    }
}
