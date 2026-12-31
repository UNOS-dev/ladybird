/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUQueue, https://gpuweb.github.io/gpuweb/#gpuqueue

use core::cell::RefCell;
use std::rc::Rc;

use libjs_rust::api::{MarkedVec, Trace, Vm};
use libwebgpu_rust::messages::{Bytes, Message};
use libwebgpu_rust::wgpu_types as wgt;

use super::descriptions::{self, Kept};
use super::external_image::{Part, can_copy_to, frame_of, pixels_of};
use super::gpu_buffer::GPUBuffer;
use super::gpu_command_buffer::GPUCommandBuffer;
use super::gpu_types::{
    GPUCopyExternalImageDestInfo, GPUCopyExternalImageSourceInfo, GPUExtent3D, GPUTexelCopyBufferLayout,
    GPUTexelCopyTextureInfo, GPUTextureDimension,
};
use super::objects::{Device, dom_exception};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::{BufferSource, UsvString};
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::{BrandedCallContext, StoredPromise};
use crate::web_gl::state::reject_texture_image_source_that_is_not_origin_clean;
use crate::web_gl::web_gl_rendering_context_overloads::TexImageSource;
use crate::webidl::buffers::AllowSharedBufferSource;

// https://gpuweb.github.io/gpuweb/#gpuqueue
#[derive(Trace)]
pub(crate) struct GPUQueue {
    #[gc(untraced)]
    device: Rc<Device>,
    #[gc(untraced)]
    label: RefCell<UsvString>,
}

impl Wrappable for GPUQueue {}

impl GPUQueue {
    pub(super) fn create(vm: &Vm, device: Rc<Device>, label: UsvString) -> Ref<Self> {
        allocate(vm, |_| Self {
            device,
            label: RefCell::new(label),
        })
    }

    pub(crate) fn label(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<UsvString> {
        Ok(self.label.borrow().clone())
    }

    pub(crate) fn set_label(&self, _: &BrandedCallContext<'_>, value: UsvString) -> WebIdlResult<()> {
        self.label.replace(value);
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuqueue-submit
    pub(crate) fn submit(
        &self,
        _: &BrandedCallContext<'_>,
        command_buffers: MarkedVec<'_, Ref<GPUCommandBuffer>>,
    ) -> WebIdlResult<()> {
        let ids = command_buffers
            .values()
            .iter()
            .map(|buffer| buffer.object().id())
            .collect();
        self.device
            .send(&Message::Submit(self.device.id(), self.device.queue(), ids));
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuqueue-onsubmittedworkdone
    pub(crate) fn on_submitted_work_done(
        &self,
        _: &BrandedCallContext<'_>,
        promise: StoredPromise,
    ) -> WebIdlResult<()> {
        let queue = self.device.queue();
        self.device.request_for_promise(
            promise,
            |request| Message::WhenSubmittedWorkIsDone(request, queue),
            // NB: Nothing is left to be done on a device that is lost.
            |vm, _, promise, _| promise.resolve(vm, ()),
        );
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuqueue-writebuffer
    pub(crate) fn write_buffer(
        &self,
        _: &BrandedCallContext<'_>,
        buffer: Ref<GPUBuffer>,
        buffer_offset: u64,
        data: AllowSharedBufferSource,
        data_offset: u64,
        size: Option<u64>,
    ) -> WebIdlResult<()> {
        // 1. If data is an ArrayBuffer or DataView, let the element type be "byte". Otherwise, data is a TypedArray;
        //    let the element type be the element type of the TypedArray.
        let data = BufferSource::from(data);
        let element_size = data.extent().element_size as u64;
        // SAFETY: Nothing runs script or allocates a cell while the bytes are copied.
        let contents = unsafe {
            data.with_bytes(|bytes| {
                // 2. Let dataSize be the size of data, in elements.
                let data_size = bytes.len() as u64 / element_size;
                // 3. If size is missing, let contentsSize be dataSize - dataOffset. Otherwise, let contentsSize be size.
                // 4. If any of the following conditions are unsatisfied, throw an OperationError.
                let contents_size = match size {
                    Some(size) => size,
                    None => data_size.checked_sub(data_offset)?,
                };
                let end = data_offset.checked_add(contents_size)?;
                if end > data_size || !(contents_size * element_size).is_multiple_of(4) {
                    return None;
                }
                Some(bytes[(data_offset * element_size) as usize..(end * element_size) as usize].to_vec())
            })
        };
        let Some(bytes) = contents else {
            return Err(dom_exception(
                "OperationError",
                "What is written must be in the data, and its number of bytes a multiple of 4",
            ));
        };
        self.device.send(&Message::WriteBuffer(
            self.device.id(),
            self.device.queue(),
            buffer.object().id(),
            Bytes {
                offset: buffer_offset,
                bytes,
            },
        ));
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuqueue-writetexture
    pub(crate) fn write_texture(
        &self,
        _: &BrandedCallContext<'_>,
        destination: GPUTexelCopyTextureInfo,
        data: AllowSharedBufferSource,
        data_layout: GPUTexelCopyBufferLayout,
        size: GPUExtent3D,
    ) -> WebIdlResult<()> {
        let mut kept = Kept::new();
        let size = descriptions::extent(&size)?;
        let destination = descriptions::texture_info(&destination, &mut kept)?;
        // SAFETY: Nothing runs script or allocates a cell while the bytes are copied.
        let data = unsafe { BufferSource::from(data).with_bytes(<[u8]>::to_vec) };
        self.device.send(&Message::WriteTexture {
            device: self.device.id(),
            queue: self.device.queue(),
            destination,
            data,
            layout: descriptions::buffer_layout(&data_layout),
            size,
        });
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuqueue-copyexternalimagetotexture
    pub(crate) fn copy_external_image_to_texture(
        &self,
        _: &BrandedCallContext<'_>,
        source: GPUCopyExternalImageSourceInfo,
        destination: GPUCopyExternalImageDestInfo,
        copy_size: GPUExtent3D,
    ) -> WebIdlResult<()> {
        // 1. ? validate GPUOrigin2D shape(source.origin).
        let (x, y) = descriptions::origin_2d(&source.origin)?;
        // 2. ? validate GPUExtent3D shape(copySize).
        let size = descriptions::extent(&copy_size)?;
        let mut kept = Kept::new();
        let copy = descriptions::texture_info(&destination.parent, &mut kept)?;
        // 4. If source.source is not origin-clean, throw a SecurityError and return.
        reject_texture_image_source_that_is_not_origin_clean(&source.source)?;
        // 3. Let sourceImage be source.source
        // 6. Let usability be ? check the usability of the image argument(source).
        let Some(frame) = frame_of(&source.source) else {
            return match source.source {
                // An image that is not there yet is "bad", and an ImageBitmap that is detached throws.
                TexImageSource::HTMLImageElement(_) | TexImageSource::HTMLVideoElement(_) => {
                    self.device.validation_error("The image has no picture");
                    Ok(())
                }
                _ => Err(dom_exception("InvalidStateError", "The image has no picture")),
            };
        };
        // 5. If any of the following requirements are unmet, throw an OperationError and return.
        let fits = |start: u32, length: u32, whole: i32| {
            start
                .checked_add(length)
                .is_some_and(|end| i64::from(end) <= i64::from(whole))
        };
        if !fits(x, size.width, frame.width())
            || !fits(y, size.height, frame.height())
            || size.depth_or_array_layers > 1
        {
            return Err(dom_exception("OperationError", "What is copied is not in the image"));
        }
        // 7. Issue the subsequent steps on the Device timeline.
        let facts = destination.parent.texture.facts();
        let usage = wgt::TextureUsages::COPY_DST | wgt::TextureUsages::RENDER_ATTACHMENT;
        let format = facts.format.into();
        if facts.usage & usage.bits() != usage.bits()
            || facts.dimension != GPUTextureDimension::_2d
            || facts.sample_count != 1
            || !can_copy_to(format)
        {
            self.device.validation_error(
                "An image can't be copied to a texture of this usage, dimension, sample count or format",
            );
            return Ok(());
        }
        let part = Part {
            x,
            y,
            width: size.width,
            height: size.height,
        };
        let Some(data) = pixels_of(&frame, &part, source.flip_y, destination.premultiplied_alpha, format) else {
            return Err(dom_exception("OperationError", "There is no memory for the image"));
        };
        let texel = format.block_copy_size(None).unwrap_or(4);
        self.device.send(&Message::WriteTexture {
            device: self.device.id(),
            queue: self.device.queue(),
            destination: copy,
            data,
            layout: wgt::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.width * texel),
                rows_per_image: Some(size.height),
            },
            size,
        });
        Ok(())
    }
}
