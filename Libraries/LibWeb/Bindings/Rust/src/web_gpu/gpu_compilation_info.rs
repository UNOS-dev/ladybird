/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUCompilationInfo, https://gpuweb.github.io/gpuweb/#gpucompilationinfo

use libjs_rust::api::{GcRefCell, MarkedVec, Trace, Vm};
use libwebgpu_rust::messages::CompilerMessage;

use super::gpu_compilation_message::GPUCompilationMessage;
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpucompilationinfo
#[derive(Trace)]
pub(crate) struct GPUCompilationInfo {
    messages: GcRefCell<Vec<Ref<GPUCompilationMessage>>>,
}

impl Wrappable for GPUCompilationInfo {}

impl GPUCompilationInfo {
    pub(super) fn create(vm: &Vm, messages: &[CompilerMessage]) -> Ref<Self> {
        let objects = MarkedVec::new(vm);
        for message in messages {
            objects.push(GPUCompilationMessage::create(vm, message.clone()));
        }
        allocate(vm, |_| Self {
            messages: GcRefCell::new(objects.to_vec()),
        })
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucompilationinfo-messages
    pub(crate) fn messages<'vm>(
        &self,
        cx: &BrandedCallContext<'vm>,
    ) -> WebIdlResult<MarkedVec<'vm, Ref<GPUCompilationMessage>>> {
        let messages = MarkedVec::new(cx.vm());
        messages.extend_from_slice(&self.messages.borrow());
        Ok(messages)
    }
}
