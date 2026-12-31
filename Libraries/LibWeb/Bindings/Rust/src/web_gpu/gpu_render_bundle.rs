/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPURenderBundle, https://gpuweb.github.io/gpuweb/#gpurenderbundle

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::wgpu_core::id::RenderBundleId;

use super::objects::{DeviceObject, labelled};
use crate::bindings::interface::{Ref, Wrappable, allocate};

// https://gpuweb.github.io/gpuweb/#gpurenderbundle
#[derive(Trace)]
pub(crate) struct GPURenderBundle {
    #[gc(untraced)]
    object: DeviceObject<RenderBundleId>,
}

impl Wrappable for GPURenderBundle {}

labelled!(GPURenderBundle);

impl GPURenderBundle {
    pub(super) fn create(vm: &Vm, object: DeviceObject<RenderBundleId>) -> Ref<Self> {
        allocate(vm, |_| Self { object })
    }

    pub(super) fn object(&self) -> &DeviceObject<RenderBundleId> {
        &self.object
    }
}
