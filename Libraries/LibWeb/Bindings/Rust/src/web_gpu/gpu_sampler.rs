/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUSampler, https://gpuweb.github.io/gpuweb/#gpusampler

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::wgpu_core::id::SamplerId;

use super::objects::{DeviceObject, labelled};
use crate::bindings::interface::{Ref, Wrappable, allocate};

// https://gpuweb.github.io/gpuweb/#gpusampler
#[derive(Trace)]
pub(crate) struct GPUSampler {
    #[gc(untraced)]
    object: DeviceObject<SamplerId>,
}

impl Wrappable for GPUSampler {}

labelled!(GPUSampler);

impl GPUSampler {
    pub(super) fn create(vm: &Vm, object: DeviceObject<SamplerId>) -> Ref<Self> {
        allocate(vm, |_| Self { object })
    }

    pub(super) fn object(&self) -> &DeviceObject<SamplerId> {
        &self.object
    }
}
