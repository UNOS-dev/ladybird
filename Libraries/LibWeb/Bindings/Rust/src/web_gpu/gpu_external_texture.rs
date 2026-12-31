/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUExternalTexture, https://gpuweb.github.io/gpuweb/#gpuexternaltexture

use libjs_rust::api::{Trace, Vm};

use super::gpu_texture::GPUTexture;
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::UsvString;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpuexternaltexture
#[derive(Trace)]
pub(crate) struct GPUExternalTexture {
    /// A copy of the picture, which is destroyed once the external texture has expired.
    texture: Ref<GPUTexture>,
}

impl Wrappable for GPUExternalTexture {}

impl GPUExternalTexture {
    pub(super) fn create(vm: &Vm, texture: Ref<GPUTexture>) -> Ref<Self> {
        allocate(vm, |_| Self { texture })
    }

    pub(super) fn texture(&self) -> Ref<GPUTexture> {
        self.texture
    }

    pub(crate) fn label(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<UsvString> {
        self.texture.label(cx)
    }

    pub(crate) fn set_label(&self, cx: &BrandedCallContext<'_>, value: UsvString) -> WebIdlResult<()> {
        self.texture.set_label(cx, value)
    }
}
