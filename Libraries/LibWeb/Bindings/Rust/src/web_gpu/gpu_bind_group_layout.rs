/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUBindGroupLayout, https://gpuweb.github.io/gpuweb/#gpubindgrouplayout

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::wgpu_core::id::BindGroupLayoutId;

use super::objects::{DeviceObject, labelled};
use crate::bindings::interface::{Ref, Wrappable, allocate};

// https://gpuweb.github.io/gpuweb/#gpubindgrouplayout
#[derive(Trace)]
pub(crate) struct GPUBindGroupLayout {
    #[gc(untraced)]
    object: DeviceObject<BindGroupLayoutId>,
}

impl Wrappable for GPUBindGroupLayout {}

labelled!(GPUBindGroupLayout);

impl GPUBindGroupLayout {
    pub(super) fn create(vm: &Vm, object: DeviceObject<BindGroupLayoutId>) -> Ref<Self> {
        allocate(vm, |_| Self { object })
    }

    pub(super) fn object(&self) -> &DeviceObject<BindGroupLayoutId> {
        &self.object
    }
}
