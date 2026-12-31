/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUTextureView, https://gpuweb.github.io/gpuweb/#gputextureview

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::wgpu_core::id::TextureViewId;

use super::objects::{DeviceObject, labelled};
use crate::bindings::interface::{Ref, Wrappable, allocate};

// https://gpuweb.github.io/gpuweb/#gputextureview
#[derive(Trace)]
pub(crate) struct GPUTextureView {
    #[gc(untraced)]
    object: DeviceObject<TextureViewId>,
}

impl Wrappable for GPUTextureView {}

labelled!(GPUTextureView);

impl GPUTextureView {
    pub(super) fn create(vm: &Vm, object: DeviceObject<TextureViewId>) -> Ref<Self> {
        allocate(vm, |_| Self { object })
    }

    pub(super) fn object(&self) -> &DeviceObject<TextureViewId> {
        &self.object
    }
}
