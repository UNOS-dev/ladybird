/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUCompilationMessage, https://gpuweb.github.io/gpuweb/#gpucompilationmessage

use ak::Utf16String;
use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::messages::CompilerMessage;

use super::gpu_types::GPUCompilationMessageType;
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpucompilationmessage
#[derive(Trace)]
pub(crate) struct GPUCompilationMessage {
    #[gc(untraced)]
    message: CompilerMessage,
}

impl Wrappable for GPUCompilationMessage {}

impl GPUCompilationMessage {
    pub(super) fn create(vm: &Vm, message: CompilerMessage) -> Ref<Self> {
        allocate(vm, |_| Self { message })
    }

    pub(crate) fn message(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Utf16String> {
        Ok(Utf16String::from_utf8(&self.message.text))
    }

    /// NB: naga only says what stops it.
    pub(crate) fn r#type(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<GPUCompilationMessageType> {
        Ok(GPUCompilationMessageType::Error)
    }

    pub(crate) fn line_num(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u64> {
        Ok(self.message.line)
    }

    pub(crate) fn line_pos(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u64> {
        Ok(self.message.column)
    }

    pub(crate) fn offset(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u64> {
        Ok(self.message.offset)
    }

    pub(crate) fn length(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u64> {
        Ok(self.message.length)
    }
}
