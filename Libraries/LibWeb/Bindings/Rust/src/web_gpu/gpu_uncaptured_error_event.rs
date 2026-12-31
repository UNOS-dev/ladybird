/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUUncapturedErrorEvent, https://gpuweb.github.io/gpuweb/#gpuuncapturederrorevent

use core::mem::offset_of;

use ak::Utf16String;
use libjs_rust::api::{Gc, Realm, Trace, Vm};

use super::gpu_error::AnyGPUError;
use super::gpu_types::GPUUncapturedErrorEventInit;
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Inherits, Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;
use crate::dom::event::{Event, EventInit};

// https://gpuweb.github.io/gpuweb/#gpuuncapturederrorevent
#[derive(Trace)]
#[repr(C)]
pub(crate) struct GPUUncapturedErrorEvent {
    event: Event,
    error: AnyGPUError,
}

impl Inherits<Event> for GPUUncapturedErrorEvent {
    const PARENT_IS_AT_START: bool = offset_of!(Self, event) == 0;

    fn parent(&self) -> &Event {
        &self.event
    }
}

impl Wrappable for GPUUncapturedErrorEvent {}

impl GPUUncapturedErrorEvent {
    /// The event of an error that no scope caught.
    pub(super) fn create(vm: &Vm, realm: Gc<Realm>, error: AnyGPUError) -> Ref<Self> {
        let init = EventInit {
            bubbles: false,
            cancelable: true,
            composed: false,
        };
        let event = Event::new::<Self>(realm, &Utf16String::from_utf8("uncapturederror"), &init);
        allocate(vm, |_| Self { event, error })
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuuncapturederrorevent-gpuuncapturederrorevent
    pub(crate) fn construct(
        cx: &BrandedCallContext<'_>,
        r#type: Utf16String,
        gpu_uncaptured_error_event_init_dict: GPUUncapturedErrorEventInit,
    ) -> WebIdlResult<Ref<Self>> {
        let event = Event::new::<Self>(cx.realm(), &r#type, &gpu_uncaptured_error_event_init_dict.parent);
        let error = gpu_uncaptured_error_event_init_dict.error;
        Ok(allocate(cx.vm(), |_| Self { event, error }))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuuncapturederrorevent-error
    pub(crate) fn error(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<AnyGPUError> {
        Ok(self.error)
    }
}
