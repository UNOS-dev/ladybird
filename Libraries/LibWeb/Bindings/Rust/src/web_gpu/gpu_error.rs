/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUError, https://gpuweb.github.io/gpuweb/#gpuerror

use core::ops::Deref;

use ak::Utf16String;
use libjs_rust::api::{ThrowCompletionOr, Trace, Value, Vm};
use libwebgpu_rust::messages::ErrorKind;

use super::gpu_internal_error::GPUInternalError;
use super::gpu_out_of_memory_error::GPUOutOfMemoryError;
use super::gpu_validation_error::GPUValidationError;
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::ToJs;
use crate::bindings::interface::{Inherits, Ref, Wrappable, allocate};
use crate::bindings::world::{self, BrandedCallContext, ToWorldValue};

// https://gpuweb.github.io/gpuweb/#gpuerror
#[derive(Trace)]
pub(crate) struct GPUError {
    #[gc(untraced)]
    message: Utf16String,
}

impl Wrappable for GPUError {}

#[derive(Clone, Copy, Trace)]
#[allow(clippy::enum_variant_names, reason = "the variants have the interfaces’ names")]
pub(crate) enum AnyGPUError {
    GPUError(Ref<GPUError>),
    GPUValidationError(Ref<GPUValidationError>),
    GPUOutOfMemoryError(Ref<GPUOutOfMemoryError>),
    GPUInternalError(Ref<GPUInternalError>),
}

impl Deref for AnyGPUError {
    type Target = GPUError;

    fn deref(&self) -> &GPUError {
        match self {
            Self::GPUError(error) => error,
            Self::GPUValidationError(error) => error.parent(),
            Self::GPUOutOfMemoryError(error) => error.parent(),
            Self::GPUInternalError(error) => error.parent(),
        }
    }
}

impl ToJs for AnyGPUError {
    fn to_js(self, cx: &BrandedCallContext<'_>) -> ThrowCompletionOr<Value> {
        match self {
            Self::GPUError(error) => error.to_js(cx),
            Self::GPUValidationError(error) => error.to_js(cx),
            Self::GPUOutOfMemoryError(error) => error.to_js(cx),
            Self::GPUInternalError(error) => error.to_js(cx),
        }
    }
}

impl ToWorldValue for AnyGPUError {
    fn to_world_value<'w>(self, cx: &BrandedCallContext<'w>) -> world::Value<'w> {
        match self {
            Self::GPUError(error) => error.to_world_value(cx),
            Self::GPUValidationError(error) => error.to_world_value(cx),
            Self::GPUOutOfMemoryError(error) => error.to_world_value(cx),
            Self::GPUInternalError(error) => error.to_world_value(cx),
        }
    }
}

impl AnyGPUError {
    pub(super) fn create(vm: &Vm, kind: ErrorKind, message: &str) -> Self {
        let error = GPUError::new(Utf16String::from_utf8(message));
        match kind {
            ErrorKind::Validation => Self::GPUValidationError(allocate(vm, |_| GPUValidationError::new(error))),
            ErrorKind::OutOfMemory => Self::GPUOutOfMemoryError(allocate(vm, |_| GPUOutOfMemoryError::new(error))),
            ErrorKind::Internal => Self::GPUInternalError(allocate(vm, |_| GPUInternalError::new(error))),
        }
    }
}

impl GPUError {
    pub(super) fn new(message: Utf16String) -> Self {
        Self { message }
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuerror-message
    pub(crate) fn message(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Utf16String> {
        Ok(self.message.clone())
    }
}
