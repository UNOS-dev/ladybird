/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUOutOfMemoryError, https://gpuweb.github.io/gpuweb/#gpuoutofmemoryerror

use ak::Utf16String;
use libjs_rust::api::Trace;

use super::gpu_error::GPUError;
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Inherits, Wrappable};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpuoutofmemoryerror
#[derive(Trace)]
pub(crate) struct GPUOutOfMemoryError {
    error: GPUError,
}

impl Wrappable for GPUOutOfMemoryError {}

impl Inherits<GPUError> for GPUOutOfMemoryError {
    fn parent(&self) -> &GPUError {
        &self.error
    }
}

impl GPUOutOfMemoryError {
    pub(super) fn new(error: GPUError) -> Self {
        Self { error }
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuoutofmemoryerror-gpuoutofmemoryerror
    pub(crate) fn construct(_: &BrandedCallContext<'_>, message: Utf16String) -> WebIdlResult<Self> {
        Ok(Self::new(GPUError::new(message)))
    }
}
