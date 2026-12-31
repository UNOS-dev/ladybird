/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUDeviceLostInfo, https://gpuweb.github.io/gpuweb/#gpudevicelostinfo

use ak::Utf16String;
use libjs_rust::api::{Trace, Vm};

use super::gpu_types::GPUDeviceLostReason;
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpudevicelostinfo
#[derive(Trace)]
pub(crate) struct GPUDeviceLostInfo {
    #[gc(untraced)]
    reason: GPUDeviceLostReason,
    #[gc(untraced)]
    message: Utf16String,
}

impl Wrappable for GPUDeviceLostInfo {}

impl GPUDeviceLostInfo {
    pub(super) fn create(vm: &Vm, destroyed: bool, message: &str) -> Ref<Self> {
        allocate(vm, |_| Self {
            reason: if destroyed {
                GPUDeviceLostReason::Destroyed
            } else {
                GPUDeviceLostReason::Unknown
            },
            message: Utf16String::from_utf8(message),
        })
    }

    pub(crate) fn reason(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<GPUDeviceLostReason> {
        Ok(self.reason)
    }

    pub(crate) fn message(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Utf16String> {
        Ok(self.message.clone())
    }
}
