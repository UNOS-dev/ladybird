/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUBindGroup, https://gpuweb.github.io/gpuweb/#gpubindgroup

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::wgpu_core::id::BindGroupId;

use super::objects::{DeviceObject, labelled};
use crate::bindings::interface::{Ref, Wrappable, allocate};

// https://gpuweb.github.io/gpuweb/#gpubindgroup
#[derive(Trace)]
pub(crate) struct GPUBindGroup {
    #[gc(untraced)]
    object: DeviceObject<BindGroupId>,
}

impl Wrappable for GPUBindGroup {}

labelled!(GPUBindGroup);

impl GPUBindGroup {
    pub(super) fn create(vm: &Vm, object: DeviceObject<BindGroupId>) -> Ref<Self> {
        allocate(vm, |_| Self { object })
    }

    pub(super) fn object(&self) -> &DeviceObject<BindGroupId> {
        &self.object
    }
}
