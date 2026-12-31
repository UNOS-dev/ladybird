/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUShaderModule, https://gpuweb.github.io/gpuweb/#gpushadermodule

use core::cell::RefCell;
use std::rc::Rc;

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::messages::{Answer, CompilerMessage, Message};
use libwebgpu_rust::wgpu_core::id::ShaderModuleId;

use super::gpu_compilation_info::GPUCompilationInfo;
use super::gpu_types::GPUShaderModuleDescriptor;
use super::objects::{Device, DeviceObject, dom_exception, label_of, labelled, text_of};
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate, with_temporary_execution_context_and_callbacks};
use crate::bindings::world::{BrandedCallContext, PromiseRoot, StoredPromise};

/// What the compiler said, or who waits for it.
enum Compilation {
    Pending(Vec<PromiseRoot>),
    Done(Option<Vec<CompilerMessage>>),
}

// https://gpuweb.github.io/gpuweb/#gpushadermodule
#[derive(Trace)]
pub(crate) struct GPUShaderModule {
    #[gc(untraced)]
    object: DeviceObject<ShaderModuleId>,
    #[gc(untraced)]
    compilation: Rc<RefCell<Compilation>>,
}

impl Wrappable for GPUShaderModule {}

labelled!(GPUShaderModule);

fn settle(vm: &Vm, promise: StoredPromise, messages: Option<&[CompilerMessage]>) {
    match messages {
        Some(messages) => promise.resolve(vm, GPUCompilationInfo::create(vm, messages)),
        None => promise.reject_with_exception(vm, dom_exception("OperationError", "The device is lost")),
    }
}

impl GPUShaderModule {
    // https://gpuweb.github.io/gpuweb/#dom-gpudevice-createshadermodule
    pub(super) fn create(vm: &Vm, device: &Rc<Device>, descriptor: GPUShaderModuleDescriptor<'_>) -> Ref<Self> {
        let label = label_of(&descriptor.parent.label);
        let object = DeviceObject::new(device, descriptor.parent.label);
        let compilation = Rc::new(RefCell::new(Compilation::Pending(Vec::new())));
        let compilation_of_answer = compilation.clone();
        let module = object.id();
        device.request(
            |request| Message::CreateShaderModule {
                request,
                device: device.id(),
                module,
                label,
                code: text_of(&descriptor.code),
            },
            move |answer| {
                let said = match answer {
                    Some(Answer::CompilerSaid(_, messages)) => Some(messages),
                    _ => None,
                };
                let before = compilation_of_answer.replace(Compilation::Done(said.clone()));
                if let Compilation::Pending(promises) = before {
                    for promise in promises {
                        with_temporary_execution_context_and_callbacks(promise.promise().realm(), || {
                            settle(Vm::of_this_thread(), promise.promise(), said.as_deref());
                        });
                    }
                }
            },
        );
        allocate(vm, |_| Self { object, compilation })
    }

    pub(super) fn object(&self) -> &DeviceObject<ShaderModuleId> {
        &self.object
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpushadermodule-getcompilationinfo
    pub(crate) fn get_compilation_info(&self, cx: &BrandedCallContext<'_>, promise: StoredPromise) -> WebIdlResult<()> {
        let said = match &mut *self.compilation.borrow_mut() {
            Compilation::Pending(promises) => {
                promises.push(PromiseRoot::new(promise));
                return Ok(());
            }
            Compilation::Done(said) => said.clone(),
        };
        settle(cx.vm(), promise, said.as_deref());
        Ok(())
    }
}
