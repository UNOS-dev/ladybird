/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUCanvasContext, https://gpuweb.github.io/gpuweb/#canvas-context

use core::cell::{Cell, RefCell};
use core::ffi::c_void;
use std::rc::Rc;

use libcompositing_rust::display_list::canvas_2d_recorder::{AlphaType, ColorSpace};
use libgfx_rust::image_frame::ImageFrameHandle;
use libjs_rust::api::{DeferGc, ForeignCellSlot, Gc, GcRefCell, GcWeak, Realm, Trace, Vm};
use libwebgpu_rust::client::Picture;
use libwebgpu_rust::messages::{CanvasFormat, Request};
use libwebgpu_rust::wgpu_types as wgt;

use super::gpu_device::GPUDevice;
use super::gpu_texture::{GPUTexture, TextureFacts};
use super::gpu_types::{
    CanvasToneMapping, GPUCanvasAlphaMode, GPUCanvasConfiguration, GPUTextureDimension, GPUTextureFormat,
};
use super::objects::{dom_exception, type_error};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::UsvString;
use crate::bindings::interface::{Ref, Wrappable};
use crate::bindings::world::BrandedCallContext;
use crate::compositor_connection::SharedBuffer;
use crate::html::offscreen_canvas::OffscreenCanvas;
use crate::html::predefined_color_space::PredefinedColorSpace;
use crate::web_gl::canvas::Canvas;
use crate::web_gl::web_gl_rendering_context_base::HTMLCanvasElementOrOffscreenCanvas;

/// How many pictures can be on their way before the page waits for the first of them.
const MOST_ON_THEIR_WAY: usize = 2;

unsafe extern "C" {
    // Defined in Libraries/LibWeb/WebGPU/GPUCanvasContext.cpp.
    fn web_gpu_canvas_picture_changed(canvas_host: *mut c_void);
}

#[derive(Trace)]
struct Configuration {
    device: Ref<GPUDevice>,
    #[gc(untraced)]
    format: GPUTextureFormat,
    #[gc(untraced)]
    canvas_format: CanvasFormat,
    #[gc(untraced)]
    usage: u32,
    #[gc(untraced)]
    view_formats: Vec<GPUTextureFormat>,
    #[gc(untraced)]
    color_space: PredefinedColorSpace,
    #[gc(untraced)]
    tone_mapping: CanvasToneMapping,
    #[gc(untraced)]
    alpha_mode: GPUCanvasAlphaMode,
}

// https://gpuweb.github.io/gpuweb/#canvas-context
#[derive(Trace)]
pub(crate) struct GPUCanvasContext {
    canvas_cell: ForeignCellSlot,
    #[gc(untraced = "canvas_cell keeps the canvas alive")]
    canvas: Canvas,
    // [[configuration]]
    configuration: GcRefCell<Option<Configuration>>,
    // [[currentTexture]]
    current_texture: GcRefCell<Option<Ref<GPUTexture>>>,
    /// What the canvas shows, or none while it is transparent.
    #[gc(untraced)]
    picture: RefCell<Option<ImageFrameHandle>>,
    /// Whether the canvas is to be transparent unless it gets a texture before the page is shown.
    #[gc(untraced)]
    is_cleared: Cell<bool>,
    #[gc(untraced)]
    on_their_way: RefCell<Vec<Request>>,
}

impl Wrappable for GPUCanvasContext {
    fn relevant_realm(&self) -> Option<Gc<Realm>> {
        self.canvas.relevant_realm()
    }

    const OWNS_EXTERNAL_MEMORY: bool = true;

    fn external_memory_size(&self) -> usize {
        // NB: LibGC asks while it sweeps, when nothing borrows the picture mutably.
        match self.picture.try_borrow().as_deref() {
            Ok(Some(picture)) => picture.size_in_bytes(),
            _ => 0,
        }
    }
}

impl GPUCanvasContext {
    pub(crate) fn new(_: &DeferGc<'_>, canvas: Canvas) -> Self {
        let canvas_cell = ForeignCellSlot::empty();
        // SAFETY: The canvas is a live cell of the heap that the runtime allocates from.
        unsafe { canvas_cell.set(Some(canvas.cell())) };
        Self {
            canvas_cell,
            canvas,
            configuration: GcRefCell::new(None),
            current_texture: GcRefCell::new(None),
            picture: RefCell::new(None),
            is_cleared: Cell::new(false),
            on_their_way: RefCell::new(Vec::new()),
        }
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucanvascontext-canvas
    pub(crate) fn canvas(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<HTMLCanvasElementOrOffscreenCanvas> {
        Ok(self.canvas.wrapper(cx.realm()))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucanvascontext-configure
    pub(crate) fn configure(
        &self,
        _: &BrandedCallContext<'_>,
        configuration: GPUCanvasConfiguration,
    ) -> WebIdlResult<()> {
        // 2. Validate texture format required features of configuration.format and of each of the view formats.
        let device = configuration.device.device();
        device.format(configuration.format)?;
        for format in &configuration.view_formats {
            device.format(*format)?;
        }
        // 4. If Supported context formats does not contain configuration.format, throw a TypeError.
        let canvas_format = match configuration.format {
            GPUTextureFormat::Bgra8unorm => CanvasFormat::Bgra8Unorm,
            GPUTextureFormat::Rgba8unorm => CanvasFormat::Rgba8Unorm,
            GPUTextureFormat::Rgba16float => CanvasFormat::Rgba16Float,
            _ => return Err(type_error("A canvas can't have this format")),
        };
        // FIXME: Validate the descriptor of the texture here too, and not only when the page asks for one.
        // 6. Set this.[[configuration]] to configuration.
        self.configuration.replace(Some(Configuration {
            device: configuration.device,
            format: configuration.format,
            canvas_format,
            usage: configuration.usage,
            view_formats: configuration.view_formats,
            color_space: configuration.color_space,
            tone_mapping: configuration.tone_mapping,
            alpha_mode: configuration.alpha_mode,
        }));
        self.replace_drawing_buffer();
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucanvascontext-unconfigure
    pub(crate) fn unconfigure(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        self.configuration.replace(None);
        self.replace_drawing_buffer();
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucanvascontext-getconfiguration
    pub(crate) fn get_configuration(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<GPUCanvasConfiguration>> {
        let configuration = self.configuration.borrow();
        Ok(configuration.as_ref().map(|configuration| GPUCanvasConfiguration {
            alpha_mode: configuration.alpha_mode,
            color_space: configuration.color_space,
            device: configuration.device,
            format: configuration.format,
            tone_mapping: configuration.tone_mapping.clone(),
            usage: configuration.usage,
            view_formats: configuration.view_formats.clone(),
        }))
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpucanvascontext-getcurrenttexture
    pub(crate) fn get_current_texture(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<Ref<GPUTexture>> {
        // 1. If this.[[configuration]] is null, throw an InvalidStateError and return.
        let configuration = self.configuration.borrow();
        let Some(configuration) = &*configuration else {
            return Err(dom_exception("InvalidStateError", "The canvas is not configured"));
        };
        // 4. If this.[[currentTexture]] is null, replace the drawing buffer, and create a texture with it.
        if let Some(texture) = *self.current_texture.borrow() {
            return Ok(texture);
        }
        let (width, height) = self.canvas.bitmap_size();
        let device = configuration.device.device();
        let texture = GPUTexture::create(
            cx.vm(),
            device,
            UsvString::from_ascii(b""),
            TextureFacts {
                size: wgt::Extent3d {
                    width: width.max(0).cast_unsigned(),
                    height: height.max(0).cast_unsigned(),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: GPUTextureDimension::_2d,
                format: configuration.format,
                usage: configuration.usage,
            },
            // The picture is copied out of the texture.
            wgt::TextureUsages::COPY_SRC,
            device.formats(configuration.view_formats.clone())?,
        );
        self.current_texture.replace(Some(texture));
        // The page is shown again, which shows the picture.
        self.canvas.did_change_content();
        Ok(texture)
    }

    /// https://gpuweb.github.io/gpuweb/#abstract-opdef-replace-the-drawing-buffer
    fn replace_drawing_buffer(&self) {
        // 1. Expire the current texture of context.
        if let Some(texture) = self.current_texture.replace(None) {
            texture.destroy_on_server();
        }
        // NB: Most pages draw a new picture right away, so the old one stays until the page is shown.
        self.is_cleared.set(true);
        self.canvas.did_change_content();
    }

    /// https://gpuweb.github.io/gpuweb/#abstract-opdef-update-the-canvas-size
    pub(crate) fn canvas_size_changed(&self) {
        self.replace_drawing_buffer();
    }

    fn set_picture(&self, picture: Option<ImageFrameHandle>) {
        self.picture.replace(picture);
        match self.canvas {
            // SAFETY: The host is the canvas, which the context keeps alive.
            Canvas::Element { host, .. } => unsafe { web_gpu_canvas_picture_changed(host.as_ptr()) },
            Canvas::Offscreen(canvas) => OffscreenCanvas::commit_picture(canvas, self.picture()),
        }
    }

    /// Has the picture in the texture come to the canvas.
    fn fetch(this: Ref<Self>, vm: &Vm, texture: Ref<GPUTexture>) -> Option<Request> {
        let configuration = this.configuration.borrow();
        let configuration = configuration.as_ref()?;
        let device = configuration.device.device();
        let size = texture.facts().size;
        if device.is_lost() || size.width == 0 || size.height == 0 {
            return None;
        }
        let buffer = SharedBuffer::create(size.width as usize * size.height as usize * 4)?;
        let picture = Picture {
            width: size.width,
            height: size.height,
            format: configuration.canvas_format,
            opaque: configuration.alpha_mode == GPUCanvasAlphaMode::Opaque,
            pixels: buffer.for_message(),
        };
        let color_space = match configuration.color_space {
            PredefinedColorSpace::DisplayP3 => ColorSpace::DisplayP3,
            _ => ColorSpace::Srgb,
        };
        let context = GcWeak::new(vm.heap(), this);
        let number = Rc::new(Cell::new(None));
        let number_of_done = number.clone();
        let request = device.client().present(
            device.id(),
            device.queue(),
            texture.object().id(),
            picture,
            move |success| {
                let Some(context) = context.get() else { return };
                let number = number_of_done.get();
                context
                    .on_their_way
                    .borrow_mut()
                    .retain(|request| Some(*request) != number);
                if success
                    && let Some(frame) = buffer.into_image_frame(
                        size.width as i32,
                        size.height as i32,
                        AlphaType::Premultiplied,
                        color_space,
                    )
                {
                    context.set_picture(Some(frame));
                }
            },
        )?;
        number.set(Some(request));
        this.on_their_way.borrow_mut().push(request);
        Some(request)
    }

    /// https://gpuweb.github.io/gpuweb/#abstract-opdef-updating-the-rendering-of-a-webgpu-canvas
    pub(crate) fn update_the_rendering(this: Ref<Self>, vm: &Vm) {
        let is_cleared = this.is_cleared.replace(false);
        let Some(texture) = this.current_texture.replace(None) else {
            if is_cleared && this.picture.borrow().is_some() {
                this.set_picture(None);
            }
            return;
        };
        let oldest = {
            let on_their_way = this.on_their_way.borrow();
            (on_their_way.len() >= MOST_ON_THEIR_WAY).then(|| on_their_way[0])
        };
        if let Some(oldest) = oldest {
            texture.object().device().client().wait_for_picture(oldest);
        }
        Self::fetch(this, vm, texture);
        texture.destroy_on_server();
    }

    /// https://gpuweb.github.io/gpuweb/#abstract-opdef-get-a-copy-of-the-image-contents-of-a-context
    pub(crate) fn bring_up_to_date(this: Ref<Self>, vm: &Vm) {
        let texture = *this.current_texture.borrow();
        let last = match texture {
            Some(texture) => Self::fetch(this, vm, texture),
            None if this.is_cleared.get() => {
                this.set_picture(None);
                None
            }
            None => this.on_their_way.borrow().last().copied(),
        };
        let client = this
            .configuration
            .borrow()
            .as_ref()
            .map(|configuration| configuration.device.device().client().clone());
        if let (Some(last), Some(client)) = (last, client) {
            client.wait_for_picture(last);
        }
    }

    /// What the canvas shows, or none while it is transparent.
    pub(crate) fn picture(&self) -> Option<ImageFrameHandle> {
        self.picture.borrow().clone()
    }

    /// Takes what the canvas shows, which leaves it transparent, for transferToImageBitmap().
    pub(crate) fn take_picture(this: Ref<Self>, vm: &Vm) -> Option<ImageFrameHandle> {
        Self::bring_up_to_date(this, vm);
        let picture = this.picture();
        this.replace_drawing_buffer();
        // NB: Nothing shows the page of a canvas without a placeholder, so this can't wait for that.
        this.is_cleared.set(false);
        this.set_picture(None);
        picture
    }

    /// The picture as a Gfx::DecodedImageFrame, which stays valid until the canvas has another one, or null.
    pub(crate) fn raw_picture(&self) -> *const c_void {
        self.picture
            .borrow()
            .as_ref()
            .map_or(core::ptr::null(), ImageFrameHandle::as_raw)
    }
}
