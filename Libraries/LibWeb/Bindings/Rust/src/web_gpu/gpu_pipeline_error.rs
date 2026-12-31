/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUPipelineError, https://gpuweb.github.io/gpuweb/#gpupipelineerror

use ak::Utf16String;
use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::messages::ErrorKind;

use super::gpu_types::{GPUPipelineErrorInit, GPUPipelineErrorReason};
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Inherits, Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;
use crate::webidl::dom_exception::DOMException;

// https://gpuweb.github.io/gpuweb/#gpupipelineerror
#[derive(Trace)]
pub(crate) struct GPUPipelineError {
    dom_exception: DOMException,
    #[gc(untraced)]
    reason: GPUPipelineErrorReason,
}

impl Wrappable for GPUPipelineError {}

impl Inherits<DOMException> for GPUPipelineError {
    fn parent(&self) -> &DOMException {
        &self.dom_exception
    }
}

impl GPUPipelineError {
    fn new(message: Utf16String, reason: GPUPipelineErrorReason) -> Self {
        Self {
            dom_exception: DOMException::new(Utf16String::from_utf8("GPUPipelineError"), message),
            reason,
        }
    }

    pub(super) fn create(vm: &Vm, kind: ErrorKind, message: &str) -> Ref<Self> {
        let reason = match kind {
            ErrorKind::Validation => GPUPipelineErrorReason::Validation,
            ErrorKind::OutOfMemory | ErrorKind::Internal => GPUPipelineErrorReason::Internal,
        };
        allocate(vm, |_| Self::new(Utf16String::from_utf8(message), reason))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpupipelineerror-constructor
    pub(crate) fn construct(
        _: &BrandedCallContext<'_>,
        message: Utf16String,
        options: GPUPipelineErrorInit,
    ) -> WebIdlResult<Self> {
        Ok(Self::new(message, options.reason))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpupipelineerror-reason
    pub(crate) fn reason(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<GPUPipelineErrorReason> {
        Ok(self.reason)
    }
}
