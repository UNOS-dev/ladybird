/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUCommandBuffer, https://gpuweb.github.io/gpuweb/#gpucommandbuffer

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::wgpu_core::id::CommandBufferId;

use super::objects::{DeviceObject, labelled};
use crate::bindings::interface::{Ref, Wrappable, allocate};

// https://gpuweb.github.io/gpuweb/#gpucommandbuffer
#[derive(Trace)]
pub(crate) struct GPUCommandBuffer {
    #[gc(untraced)]
    object: DeviceObject<CommandBufferId>,
}

impl Wrappable for GPUCommandBuffer {}

labelled!(GPUCommandBuffer);

impl GPUCommandBuffer {
    pub(super) fn create(vm: &Vm, object: DeviceObject<CommandBufferId>) -> Ref<Self> {
        allocate(vm, |_| Self { object })
    }

    pub(super) fn object(&self) -> &DeviceObject<CommandBufferId> {
        &self.object
    }
}
