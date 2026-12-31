/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUQuerySet, https://gpuweb.github.io/gpuweb/#gpuqueryset

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::messages::Message;
use libwebgpu_rust::wgpu_core::id::QuerySetId;

use super::gpu_types::GPUQueryType;
use super::objects::{DeviceObject, labelled};
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpuqueryset
#[derive(Trace)]
pub(crate) struct GPUQuerySet {
    #[gc(untraced)]
    object: DeviceObject<QuerySetId>,
    #[gc(untraced)]
    r#type: GPUQueryType,
    #[gc(untraced)]
    count: u32,
}

impl Wrappable for GPUQuerySet {}

labelled!(GPUQuerySet);

impl GPUQuerySet {
    pub(super) fn create(vm: &Vm, object: DeviceObject<QuerySetId>, r#type: GPUQueryType, count: u32) -> Ref<Self> {
        allocate(vm, |_| Self { object, r#type, count })
    }

    pub(super) fn object(&self) -> &DeviceObject<QuerySetId> {
        &self.object
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuqueryset-type
    pub(crate) fn r#type(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<GPUQueryType> {
        Ok(self.r#type)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuqueryset-count
    pub(crate) fn count(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.count)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuqueryset-destroy
    pub(crate) fn destroy(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        self.object.device().send(&Message::DestroyQuerySet(self.object.id()));
        Ok(())
    }
}
