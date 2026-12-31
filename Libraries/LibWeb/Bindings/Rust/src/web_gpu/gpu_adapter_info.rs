/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUAdapterInfo, https://gpuweb.github.io/gpuweb/#gpuadapterinfo

use ak::Utf16String;
use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::messages::Adapter;

use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpuadapterinfo
#[derive(Trace)]
pub(crate) struct GPUAdapterInfo {
    #[gc(untraced)]
    vendor: Utf16String,
    #[gc(untraced)]
    architecture: Utf16String,
    #[gc(untraced)]
    description: Utf16String,
    #[gc(untraced)]
    is_fallback_adapter: bool,
}

impl Wrappable for GPUAdapterInfo {}

impl GPUAdapterInfo {
    /// https://gpuweb.github.io/gpuweb/#abstract-opdef-new-adapter-info
    pub(super) fn create(vm: &Vm, adapter: &Adapter) -> Ref<Self> {
        allocate(vm, |_| Self {
            vendor: Utf16String::from_utf8(&adapter.vendor),
            architecture: Utf16String::from_utf8(&adapter.architecture),
            description: Utf16String::from_utf8(&adapter.description),
            is_fallback_adapter: adapter.is_fallback,
        })
    }

    pub(crate) fn vendor(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Utf16String> {
        Ok(self.vendor.clone())
    }

    pub(crate) fn architecture(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Utf16String> {
        Ok(self.architecture.clone())
    }

    /// NB: Not said, as it would help a page to tell computers apart.
    pub(crate) fn device(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Utf16String> {
        Ok(Utf16String::default())
    }

    pub(crate) fn description(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Utf16String> {
        Ok(self.description.clone())
    }

    /// If "subgroups" is not supported, 4.
    pub(crate) fn subgroup_min_size(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(4)
    }

    /// If "subgroups" is not supported, 128.
    pub(crate) fn subgroup_max_size(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(128)
    }

    pub(crate) fn is_fallback_adapter(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<bool> {
        Ok(self.is_fallback_adapter)
    }
}
