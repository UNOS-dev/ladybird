/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUValidationError, https://gpuweb.github.io/gpuweb/#gpuvalidationerror

use ak::Utf16String;
use libjs_rust::api::Trace;

use super::gpu_error::GPUError;
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Inherits, Wrappable};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpuvalidationerror
#[derive(Trace)]
pub(crate) struct GPUValidationError {
    error: GPUError,
}

impl Wrappable for GPUValidationError {}

impl Inherits<GPUError> for GPUValidationError {
    fn parent(&self) -> &GPUError {
        &self.error
    }
}

impl GPUValidationError {
    pub(super) fn new(error: GPUError) -> Self {
        Self { error }
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuvalidationerror-gpuvalidationerror
    pub(crate) fn construct(_: &BrandedCallContext<'_>, message: Utf16String) -> WebIdlResult<Self> {
        Ok(Self::new(GPUError::new(message)))
    }
}
