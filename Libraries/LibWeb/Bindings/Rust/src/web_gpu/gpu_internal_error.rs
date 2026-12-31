/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUInternalError, https://gpuweb.github.io/gpuweb/#gpuinternalerror

use ak::Utf16String;
use libjs_rust::api::Trace;

use super::gpu_error::GPUError;
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Inherits, Wrappable};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpuinternalerror
#[derive(Trace)]
pub(crate) struct GPUInternalError {
    error: GPUError,
}

impl Wrappable for GPUInternalError {}

impl Inherits<GPUError> for GPUInternalError {
    fn parent(&self) -> &GPUError {
        &self.error
    }
}

impl GPUInternalError {
    pub(super) fn new(error: GPUError) -> Self {
        Self { error }
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuinternalerror-gpuinternalerror
    pub(crate) fn construct(_: &BrandedCallContext<'_>, message: Utf16String) -> WebIdlResult<Self> {
        Ok(Self::new(GPUError::new(message)))
    }
}
