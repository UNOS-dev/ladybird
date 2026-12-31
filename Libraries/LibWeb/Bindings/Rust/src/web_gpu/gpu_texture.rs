/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUTexture, https://gpuweb.github.io/gpuweb/#gputexture

use core::cell::OnceCell;
use std::rc::Rc;

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::client::Handle;
use libwebgpu_rust::messages::Message;
use libwebgpu_rust::wgpu_core::id::{TextureId, TextureViewId};
use libwebgpu_rust::wgpu_core::resource::{TextureDescriptor, TextureViewDescriptor};
use libwebgpu_rust::wgpu_types as wgt;

use super::descriptions::flags;
use super::gpu_texture_view::GPUTextureView;
use super::gpu_types::{GPUTextureDimension, GPUTextureFormat, GPUTextureViewDescriptor, GPUTextureViewDimension};
use super::objects::{Device, DeviceObject, label_of, labelled};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::UsvString;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

/// What the attributes of a texture say of it.
#[derive(Clone, Copy)]
pub(super) struct TextureFacts {
    pub(super) size: wgt::Extent3d,
    pub(super) mip_level_count: u32,
    pub(super) sample_count: u32,
    pub(super) dimension: GPUTextureDimension,
    pub(super) format: GPUTextureFormat,
    pub(super) usage: u32,
}

// https://gpuweb.github.io/gpuweb/#gputexture
#[derive(Trace)]
pub(crate) struct GPUTexture {
    #[gc(untraced)]
    object: DeviceObject<TextureId>,
    #[gc(untraced)]
    facts: TextureFacts,
    /// What the texture is where a view is wanted, https://gpuweb.github.io/gpuweb/#abstract-opdef-get-as-texture-view.
    #[gc(untraced)]
    default_view: OnceCell<Rc<Handle<TextureViewId>>>,
}

impl Wrappable for GPUTexture {}

labelled!(GPUTexture);

impl GPUTexture {
    /// Has the server make the texture.
    pub(super) fn create(
        vm: &Vm,
        device: &Rc<Device>,
        label: UsvString,
        facts: TextureFacts,
        extra_usage: wgt::TextureUsages,
        view_formats: Vec<wgt::TextureFormat>,
    ) -> Ref<Self> {
        let label_for_server = label_of(&label);
        let object = DeviceObject::new(device, label);
        let usage = flags!(wgt::TextureUsages, facts.usage);
        device.send(&Message::CreateTexture(
            device.id(),
            object.id(),
            TextureDescriptor {
                label: label_for_server,
                size: facts.size,
                mip_level_count: facts.mip_level_count,
                sample_count: facts.sample_count,
                dimension: facts.dimension.into(),
                format: facts.format.into(),
                usage: usage | extra_usage,
                view_formats,
            },
        ));
        allocate(vm, |_| Self {
            object,
            facts,
            default_view: OnceCell::new(),
        })
    }

    pub(super) fn object(&self) -> &DeviceObject<TextureId> {
        &self.object
    }

    pub(super) fn facts(&self) -> &TextureFacts {
        &self.facts
    }

    fn make_view(&self, label: UsvString, descriptor: TextureViewDescriptor<'static>) -> DeviceObject<TextureViewId> {
        let device = self.object.device();
        let view = DeviceObject::new(device, label);
        device.send(&Message::CreateTextureView(
            device.id(),
            self.object.id(),
            view.id(),
            descriptor,
        ));
        view
    }

    pub(super) fn default_view(&self) -> Rc<Handle<TextureViewId>> {
        self.default_view
            .get_or_init(|| {
                self.make_view(UsvString::from_ascii(b""), TextureViewDescriptor::default())
                    .handle()
            })
            .clone()
    }

    pub(crate) fn width(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.facts.size.width)
    }

    pub(crate) fn height(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.facts.size.height)
    }

    pub(crate) fn depth_or_array_layers(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.facts.size.depth_or_array_layers)
    }

    pub(crate) fn mip_level_count(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.facts.mip_level_count)
    }

    pub(crate) fn sample_count(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.facts.sample_count)
    }

    pub(crate) fn dimension(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<GPUTextureDimension> {
        Ok(self.facts.dimension)
    }

    pub(crate) fn format(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<GPUTextureFormat> {
        Ok(self.facts.format)
    }

    pub(crate) fn usage(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.facts.usage)
    }

    /// NB: Only a device without "core-features-and-limits" has a dimension here.
    pub(crate) fn texture_binding_view_dimension(
        &self,
        _: &BrandedCallContext<'_>,
    ) -> WebIdlResult<Option<GPUTextureViewDimension>> {
        Ok(None)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gputexture-createview
    pub(crate) fn create_view(
        &self,
        cx: &BrandedCallContext<'_>,
        descriptor: GPUTextureViewDescriptor,
    ) -> WebIdlResult<Ref<GPUTextureView>> {
        let device = self.object.device();
        let format = descriptor.format.map(|format| device.format(format)).transpose()?;
        // FIXME: Support "texture-component-swizzle".
        if !"rgba".encode_utf16().eq(descriptor.swizzle.to_utf16().iter().copied()) {
            device.validation_error("The device does not have the feature that a swizzle needs");
        }
        let label = label_of(&descriptor.parent.label);
        let view = self.make_view(
            descriptor.parent.label,
            TextureViewDescriptor {
                label,
                format,
                dimension: descriptor.dimension.map(Into::into),
                usage: (descriptor.usage != 0).then(|| flags!(wgt::TextureUsages, descriptor.usage)),
                range: wgt::ImageSubresourceRange {
                    aspect: descriptor.aspect.into(),
                    base_mip_level: descriptor.base_mip_level,
                    mip_level_count: descriptor.mip_level_count,
                    base_array_layer: descriptor.base_array_layer,
                    array_layer_count: descriptor.array_layer_count,
                },
            },
        );
        Ok(GPUTextureView::create(cx.vm(), view))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gputexture-destroy
    pub(crate) fn destroy(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        self.destroy_on_server();
        Ok(())
    }

    pub(super) fn destroy_on_server(&self) {
        self.object.device().send(&Message::DestroyTexture(self.object.id()));
    }
}
