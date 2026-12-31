/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! VideoFrame, https://w3c.github.io/webcodecs/#videoframe-interface

use core::cell::{Cell, RefCell};
use std::rc::Rc;

use libcompositing_rust::display_list::canvas_2d_recorder::ColorSpace;
use libgfx_rust::IntSize;
use libgfx_rust::image_frame::ImageFrameHandle;
use libjs_rust::api::{ArrayBuffer, Gc, MarkedVec, ThrowCompletionOr, Trace, Value, Vm};

use super::buffers::{
    byte_length_of, check_transfer, copy_of, detach_transferred, dom_exception, type_error, with_bytes_to_write,
};
use super::media_resource::{
    CombinedBufferLayout, MediaResource, Rect, compute_layout_and_allocation_size, oriented_part_of_image,
    verify_rect_offset_alignment,
};
use super::sent::{self, Received, Sent};
use super::video_color_space::{VideoColorSpace, VideoColorSpaceInit};
use crate::bindings::WebIdlResult;
#[cfg(web_idl_bindings)]
use crate::bindings::conversions::ToJs;
use crate::bindings::conversions::sequence_to_js;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::structured_data::{
    Serializable, SerializationReader, SerializationWriter, TransferDataReader, TransferDataWriter, Transferable,
};
use crate::bindings::world::{BrandedCallContext, StoredPromise};
use crate::geometry::dictionaries::DOMRectInit;
use crate::geometry::dom_rect_read_only::DOMRectReadOnly;
use crate::html::canvas_draw_image::CanvasImageSource;
use crate::html::canvas_pattern::read_back_current_video_frame;
use crate::html::predefined_color_space::PredefinedColorSpace;
use crate::webidl::buffers::AllowSharedBufferSource;

// https://w3c.github.io/webcodecs/#dictdef-videoframeinit
pub(crate) struct VideoFrameInit {
    pub(crate) alpha: AlphaOption,
    pub(crate) display_height: Option<u32>,
    pub(crate) display_width: Option<u32>,
    pub(crate) duration: Option<u64>,
    pub(crate) flip: bool,
    #[expect(dead_code, reason = "none of the metadata of the registry is implemented")]
    pub(crate) metadata: Option<VideoFrameMetadata>,
    pub(crate) rotation: f64,
    pub(crate) timestamp: Option<i64>,
    pub(crate) visible_rect: Option<DOMRectInit>,
}

// https://w3c.github.io/webcodecs/#dictdef-videoframebufferinit
pub(crate) struct VideoFrameBufferInit<'vm> {
    pub(crate) coded_height: u32,
    pub(crate) coded_width: u32,
    pub(crate) color_space: Option<VideoColorSpaceInit>,
    pub(crate) display_height: Option<u32>,
    pub(crate) display_width: Option<u32>,
    pub(crate) duration: Option<u64>,
    pub(crate) flip: bool,
    pub(crate) format: VideoPixelFormat,
    pub(crate) layout: Option<Vec<PlaneLayout>>,
    #[expect(dead_code, reason = "none of the metadata of the registry is implemented")]
    pub(crate) metadata: Option<VideoFrameMetadata>,
    pub(crate) rotation: f64,
    pub(crate) timestamp: i64,
    pub(crate) transfer: MarkedVec<'vm, Gc<ArrayBuffer>>,
    pub(crate) visible_rect: Option<DOMRectInit>,
}

// https://w3c.github.io/webcodecs/#dictdef-videoframemetadata
#[derive(Clone, Copy)]
pub(crate) struct VideoFrameMetadata {}

// https://w3c.github.io/webcodecs/#dictdef-videoframecopytooptions
pub(crate) struct VideoFrameCopyToOptions {
    #[expect(dead_code, reason = "a picture is only converted to sRGB")]
    pub(crate) color_space: Option<PredefinedColorSpace>,
    pub(crate) format: Option<VideoPixelFormat>,
    pub(crate) layout: Option<Vec<PlaneLayout>>,
    pub(crate) rect: Option<DOMRectInit>,
}

// https://w3c.github.io/webcodecs/#dictdef-planelayout
#[derive(Clone, Copy)]
pub(crate) struct PlaneLayout {
    pub(crate) offset: u32,
    pub(crate) stride: u32,
}

impl PlaneLayout {
    fn into_js(self, cx: &BrandedCallContext<'_>) -> ThrowCompletionOr<Value> {
        // NB: The generated bindings convert the dictionary, which a build of the crate on its own leaves out.
        #[cfg(web_idl_bindings)]
        return ToJs::to_js(self, cx);
        #[cfg(not(web_idl_bindings))]
        {
            let _ = (self, cx);
            unreachable!("only the generated bindings resolve a promise with the dictionary")
        }
    }
}

// https://w3c.github.io/webcodecs/#enumdef-alphaoption
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AlphaOption {
    Keep,
    Discard,
}

// https://w3c.github.io/webcodecs/#enumdef-videopixelformat
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::upper_case_acronyms, reason = "the names of the formats")]
pub(crate) enum VideoPixelFormat {
    I420,
    I420P10,
    I420P12,
    I420A,
    I420AP10,
    I420AP12,
    I422,
    I422P10,
    I422P12,
    I422A,
    I422AP10,
    I422AP12,
    I444,
    I444P10,
    I444P12,
    I444A,
    I444AP10,
    I444AP12,
    NV12,
    RGBA,
    RGBX,
    BGRA,
    BGRX,
}

impl VideoPixelFormat {
    pub(super) const ALL: [Self; 23] = [
        Self::I420,
        Self::I420P10,
        Self::I420P12,
        Self::I420A,
        Self::I420AP10,
        Self::I420AP12,
        Self::I422,
        Self::I422P10,
        Self::I422P12,
        Self::I422A,
        Self::I422AP10,
        Self::I422AP12,
        Self::I444,
        Self::I444P10,
        Self::I444P12,
        Self::I444A,
        Self::I444AP10,
        Self::I444AP12,
        Self::NV12,
        Self::RGBA,
        Self::RGBX,
        Self::BGRA,
        Self::BGRX,
    ];

    /// https://w3c.github.io/webcodecs/#equivalent-opaque-format
    fn equivalent_opaque_format(self) -> Self {
        match self {
            Self::I420A => Self::I420,
            Self::I420AP10 => Self::I420P10,
            Self::I420AP12 => Self::I420P12,
            Self::I422A => Self::I422,
            Self::I422AP10 => Self::I422P10,
            Self::I422AP12 => Self::I422P12,
            Self::I444A => Self::I444,
            Self::I444AP10 => Self::I444P10,
            Self::I444AP12 => Self::I444P12,
            Self::RGBA => Self::RGBX,
            Self::BGRA => Self::BGRX,
            _ => self,
        }
    }
}

/// How a picture is turned clockwise, in degrees, and then flipped horizontally.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Orientation {
    rotation: u16,
    flip: bool,
}

impl Orientation {
    /// https://w3c.github.io/webcodecs/#videoframe-parse-rotation
    pub(super) fn new(rotation: f64, flip: bool) -> Self {
        // 1. Let alignedRotation be the nearest multiple of 90 to rotation, rounding ties towards positive infinity.
        // 2. Let fullTurns be the greatest multiple of 360 less than or equal to alignedRotation.
        // 3. Return |alignedRotation - fullTurns|.
        let quarter_turns = (rotation / 90.0 + 0.5).floor();
        Self {
            rotation: quarter_turns.rem_euclid(4.0) as u16 * 90,
            flip,
        }
    }

    /// https://w3c.github.io/webcodecs/#videoframe-add-rotations
    fn then(self, next: Self) -> Self {
        // NB: Turning a flipped picture clockwise is as flipping one that was turned counterclockwise.
        let rotation = if self.flip { 360 - next.rotation } else { next.rotation };
        Self {
            rotation: (self.rotation + rotation) % 360,
            flip: self.flip != next.flip,
        }
    }

    fn swaps_dimensions(self) -> bool {
        self.rotation == 90 || self.rotation == 270
    }
}

/// What a VideoFrame has until it is closed.
#[derive(Clone)]
struct Contents {
    // [[resource reference]]
    resource: Rc<MediaResource>,
    // [[format]]
    format: VideoPixelFormat,
    // [[visible left]], [[visible top]], [[visible width]] and [[visible height]]
    visible_rect: Rect,
    // [[rotation]] and [[flip]]
    orientation: Orientation,
    // [[display width]] and [[display height]]
    display_width: u32,
    display_height: u32,
}

// https://w3c.github.io/webcodecs/#videoframe
#[derive(Trace)]
pub(crate) struct VideoFrame {
    // NB: Nothing once the frame is [[Detached]].
    #[gc(untraced)]
    contents: RefCell<Option<Contents>>,
    // [[Detached]]
    #[gc(untraced)]
    detached: Cell<bool>,
    // [[duration]]
    #[gc(untraced)]
    duration: Option<u64>,
    // [[timestamp]]
    #[gc(untraced)]
    timestamp: i64,
    // [[color space]]
    color_space: Cell<Option<Ref<VideoColorSpace>>>,
    /// The visible part of the picture as it is drawn, once something drew it.
    #[gc(untraced)]
    drawn_image: RefCell<Option<ImageFrameHandle>>,
    /// What happens when the frame is closed.
    #[gc(untraced)]
    when_closed: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl Wrappable for VideoFrame {
    const OWNS_EXTERNAL_MEMORY: bool = true;
    const COUNTS_EXTERNAL_MEMORY_WHEN_ALLOCATED: bool = true;

    fn external_memory_size(&self) -> usize {
        self.contents
            .borrow()
            .as_ref()
            .map_or(0, |contents| contents.resource.byte_count())
    }
}

/// The members that VideoFrameInit and VideoFrameBufferInit share, for the size and the orientation of a frame.
struct Geometry {
    visible_rect: Option<DOMRectInit>,
    orientation: Orientation,
    display_width: Option<u32>,
    display_height: Option<u32>,
}

impl Geometry {
    /// https://w3c.github.io/webcodecs/#videoframe-initialize-visible-rect-orientation-and-display-size
    /// The default display size is that of the default visible rectangle before it is turned.
    fn contents(
        &self,
        resource: Rc<MediaResource>,
        format: VideoPixelFormat,
        default_visible_rect: Rect,
        default_orientation: Orientation,
        default_display_size: (u32, u32),
    ) -> WebIdlResult<Contents> {
        // https://w3c.github.io/webcodecs/#valid-videoframeinit
        let visible_rect = match &self.visible_rect {
            Some(rect) => rect_within(rect, resource.width, resource.height, format)?,
            None => default_visible_rect,
        };
        let display_size = match (self.display_width, self.display_height) {
            (None, None) => None,
            (Some(width), Some(height)) if width > 0 && height > 0 => Some((width, height)),
            _ => {
                return Err(type_error(
                    "The display size needs a width and a height, neither of them zero",
                ));
            }
        };

        let orientation = default_orientation.then(self.orientation);
        let (display_width, display_height) = display_size.unwrap_or_else(|| {
            let width_scale = f64::from(default_display_size.0) / f64::from(default_visible_rect.width);
            let height_scale = f64::from(default_display_size.1) / f64::from(default_visible_rect.height);
            let width = (f64::from(visible_rect.width) * width_scale).round() as u32;
            let height = (f64::from(visible_rect.height) * height_scale).round() as u32;
            if orientation.swaps_dimensions() {
                (height, width)
            } else {
                (width, height)
            }
        });
        Ok(Contents {
            resource,
            format,
            visible_rect,
            orientation,
            display_width,
            display_height,
        })
    }

    fn contents_of_whole(&self, resource: MediaResource) -> WebIdlResult<Contents> {
        let rect = Rect {
            x: 0,
            y: 0,
            width: resource.width,
            height: resource.height,
        };
        let format = resource.format;
        self.contents(
            Rc::new(resource),
            format,
            rect,
            Orientation::default(),
            (rect.width, rect.height),
        )
    }
}

impl From<&VideoFrameInit> for Geometry {
    fn from(init: &VideoFrameInit) -> Self {
        Self {
            visible_rect: init.visible_rect,
            orientation: Orientation::new(init.rotation, init.flip),
            display_width: init.display_width,
            display_height: init.display_height,
        }
    }
}

/// The rectangle, if it is one that the picture has, for the steps that throw a TypeError if it isn't,
/// https://w3c.github.io/webcodecs/#videoframe-parse-visible-rect
fn rect_within(rect: &DOMRectInit, width: u32, height: u32, format: VideoPixelFormat) -> WebIdlResult<Rect> {
    let is_inside = [rect.x, rect.y, rect.width, rect.height]
        .iter()
        .all(|value| value.is_finite() && *value >= 0.0)
        && rect.x + rect.width <= f64::from(width)
        && rect.y + rect.height <= f64::from(height);
    let rect = Rect {
        x: rect.x as u32,
        y: rect.y as u32,
        width: rect.width as u32,
        height: rect.height as u32,
    };
    if !is_inside || rect.width == 0 || rect.height == 0 {
        return Err(type_error("The rectangle is empty or not inside the picture"));
    }
    verify_rect_offset_alignment(format, rect)?;
    Ok(rect)
}

/// The timestamp and the duration that a decoder gives a frame, and what its configuration says of how to show it.
pub(super) struct DecodedFrameDetails {
    pub(super) timestamp: i64,
    pub(super) duration: Option<u64>,
    pub(super) orientation: Orientation,
    pub(super) display_aspect: Option<(u32, u32)>,
}

impl VideoFrame {
    fn create(vm: &Vm, contents: Contents, timestamp: i64, duration: Option<u64>) -> Ref<Self> {
        let color_space_values = contents.resource.color_space;
        let frame = allocate(vm, |_| Self {
            contents: RefCell::new(Some(contents)),
            detached: Cell::new(false),
            duration,
            timestamp,
            color_space: Cell::new(None),
            drawn_image: RefCell::new(None),
            when_closed: RefCell::default(),
        });
        frame
            .color_space
            .set(Some(allocate(vm, |_| VideoColorSpace::new(color_space_values))));
        frame
    }

    /// https://w3c.github.io/webcodecs/#create-a-videoframe
    pub(super) fn create_from_decoder(vm: &Vm, resource: MediaResource, details: &DecodedFrameDetails) -> Ref<Self> {
        let (width, height) = (resource.width, resource.height);
        // NB: The picture is made larger rather than smaller to give it the aspect ratio.
        let display_size = match details.display_aspect {
            Some((aspect_width, aspect_height)) => {
                let aspect = f64::from(aspect_width) / f64::from(aspect_height);
                if aspect >= f64::from(width) / f64::from(height) {
                    ((f64::from(height) * aspect).round() as u32, height)
                } else {
                    (width, (f64::from(width) / aspect).round() as u32)
                }
            }
            None => (width, height),
        };
        let format = resource.format;
        let contents = Contents {
            resource: Rc::new(resource),
            format,
            visible_rect: Rect {
                x: 0,
                y: 0,
                width,
                height,
            },
            orientation: details.orientation,
            display_width: if details.orientation.swaps_dimensions() {
                display_size.1
            } else {
                display_size.0
            },
            display_height: if details.orientation.swaps_dimensions() {
                display_size.0
            } else {
                display_size.1
            },
        };
        Self::create(vm, contents, details.timestamp, details.duration)
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-videoframe
    pub(crate) fn construct_with_image(
        cx: &BrandedCallContext<'_>,
        image: CanvasImageSource,
        init: VideoFrameInit,
    ) -> WebIdlResult<Ref<Self>> {
        let vm = cx.vm();

        // 1. Check the usability of the image argument. If this throws an exception or returns bad, then throw an
        //    InvalidStateError DOMException.
        if !matches!(image.check_usability(), Ok(true)) {
            return Err(dom_exception("InvalidStateError", "The image is not usable"));
        }

        // 2. If image is not origin-clean, then throw a SecurityError DOMException.
        if image.is_not_origin_clean() {
            return Err(dom_exception("SecurityError", "The image is not origin-clean"));
        }

        // 3. Let frame be a new VideoFrame.
        // 4. Switch on image:
        let geometry = Geometry::from(&init);
        let discard_alpha = init.alpha == AlphaOption::Discard;
        let missing_timestamp = || type_error("A frame of an image needs a timestamp");
        let (picture, timestamp) =
            match image {
                // VideoFrame
                CanvasImageSource::VideoFrame(other_frame) => {
                    // 1. Run the Initialize Frame From Other Frame algorithm with init, frame, and image.
                    let contents = other_frame
                        .contents
                        .borrow()
                        .clone()
                        .ok_or_else(|| dom_exception("InvalidStateError", "The frame is closed"))?;
                    let format = if discard_alpha {
                        contents.format.equivalent_opaque_format()
                    } else {
                        contents.format
                    };
                    let display_size = if contents.orientation.swaps_dimensions() {
                        (contents.display_height, contents.display_width)
                    } else {
                        (contents.display_width, contents.display_height)
                    };
                    let mut contents = geometry.contents(
                        contents.resource,
                        format,
                        contents.visible_rect,
                        contents.orientation,
                        display_size,
                    )?;
                    if contents.resource.format != format {
                        contents.resource =
                            Rc::new(contents.resource.without_alpha(format).ok_or_else(|| {
                                dom_exception("InvalidStateError", "There is no memory for the frame")
                            })?);
                    }
                    return Ok(Self::create(
                        vm,
                        contents,
                        init.timestamp.unwrap_or(other_frame.timestamp),
                        init.duration.or(other_frame.duration),
                    ));
                }
                // HTMLVideoElement
                CanvasImageSource::HTMLVideoElement(video) => {
                    // 1. If image’s networkState attribute is NETWORK_EMPTY, then throw an InvalidStateError DOMException.
                    // 2. Let currentPlaybackFrame be the VideoFrame at the current playback position.
                    // FIXME: Without a timestamp of init's, the timestamp should be that of the frame at the current
                    //        playback position.
                    // NB: The colors of a video can be outside the gamut of sRGB, but the picture says that it is in sRGB.
                    (
                        read_back_current_video_frame(video, ColorSpace::Srgb),
                        init.timestamp.unwrap_or(0),
                    )
                }
                // HTMLImageElement, SVGImageElement, HTMLCanvasElement, OffscreenCanvas and ImageBitmap
                _ => {
                    // 1. If init.timestamp does not exist, throw a TypeError.
                    let timestamp = init.timestamp.ok_or_else(missing_timestamp)?;
                    (image.frame(), timestamp)
                }
            };

        // [...] Run the Initialize Frame With Resource algorithm with init, frame, resource, codedWidth, codedHeight, [...]
        let resource = picture
            .and_then(|picture| MediaResource::of_image(picture, discard_alpha))
            .ok_or_else(|| dom_exception("InvalidStateError", "The image has no picture"))?;

        // 5. Return frame.
        Ok(Self::create(
            vm,
            geometry.contents_of_whole(resource)?,
            timestamp,
            init.duration,
        ))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-videoframe-data-init
    pub(crate) fn construct_with_data(
        cx: &BrandedCallContext<'_>,
        data: AllowSharedBufferSource,
        init: VideoFrameBufferInit<'_>,
    ) -> WebIdlResult<Ref<Self>> {
        // 1. If init is not a valid VideoFrameBufferInit, throw a TypeError.
        let (width, height) = (init.coded_width, init.coded_height);
        if width == 0 || height == 0 {
            return Err(type_error("The coded size must not be zero"));
        }
        // AD-HOC: A picture is at most as large as a bitmap.
        if width > 0xffff || height > 0xffff {
            return Err(type_error("The coded size is too large"));
        }
        let geometry = Geometry {
            visible_rect: init.visible_rect,
            orientation: Orientation::new(init.rotation, init.flip),
            display_width: init.display_width,
            display_height: init.display_height,
        };

        // 2. Let defaultRect be «[ "x:" → 0, "y" → 0, "width" → init.codedWidth, "height" → init.codedWidth ]».
        // 3. Let overrideRect be undefined.
        // 4. If init.visibleRect exists, assign its value to overrideRect.
        // 5. Let parsedRect be the result of running the Parse Visible Rect algorithm with defaultRect, overrideRect,
        //    init.codedWidth, init.codedHeight, and init.format.
        // 6. If parsedRect is an exception, return parsedRect.
        if let Some(rect) = &init.visible_rect {
            rect_within(rect, width, height, init.format)?;
        }

        // 7. Let optLayout be undefined.
        // 8. If init.layout exists, assign its value to optLayout.
        // 9. Let combinedLayout be the result of running the Compute Layout and Allocation Size algorithm with
        //    parsedRect, init.format, and optLayout.
        // 10. If combinedLayout is an exception, throw combinedLayout.
        // NB: The data is of the whole picture, of which the visible rectangle is a part, as it is in other browsers.
        let whole_rect = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let layout = compute_layout_and_allocation_size(whole_rect, init.format, init.layout.as_deref())?;

        // 11. If data.byteLength is less than combinedLayout’s allocationSize, throw a TypeError.
        if byte_length_of(data) < layout.allocation_size {
            return Err(type_error("The data is smaller than the picture"));
        }

        // 12. If init.transfer contains more than one reference to the same ArrayBuffer, then throw a DataCloneError
        //     DOMException.
        // 13. For each transferable in init.transfer: If [[Detached]] internal slot is true, then throw a
        //     DataCloneError DOMException.
        check_transfer(&init.transfer)?;

        // 14. [...] Otherwise: Let resource be a new media resource containing a copy of data. Use visibleRect and
        //     layout to determine where in data the pixels for each plane reside.
        // https://w3c.github.io/webcodecs/#videoframe-pick-color-space
        let color_space = init.color_space.unwrap_or(if init.format.is_rgb() {
            VideoColorSpaceInit::SRGB
        } else {
            VideoColorSpaceInit::REC709
        });
        let resource = MediaResource::copy_of_buffer(init.format, width, height, color_space, &copy_of(data), &layout);
        let contents = geometry.contents_of_whole(resource)?;

        // 15. For each transferable in init.transfer: Perform DetachArrayBuffer on transferable
        detach_transferred(cx.vm(), &init.transfer)?;

        // 16. [...] Return frame.
        Ok(Self::create(cx.vm(), contents, init.timestamp, init.duration))
    }

    fn of_contents<R>(&self, value_if_closed: R, value: impl FnOnce(&Contents) -> R) -> R {
        self.contents.borrow().as_ref().map_or(value_if_closed, value)
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-format
    pub(crate) fn format(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<VideoPixelFormat>> {
        Ok(self.of_contents(None, |contents| Some(contents.format)))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-codedwidth
    pub(crate) fn coded_width(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.of_contents(0, |contents| contents.resource.width))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-codedheight
    pub(crate) fn coded_height(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.of_contents(0, |contents| contents.resource.height))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-codedrect
    pub(crate) fn coded_rect(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<Option<Ref<DOMRectReadOnly>>> {
        let size = self.of_contents(None, |contents| {
            Some((contents.resource.width, contents.resource.height))
        });
        Ok(size.map(|(width, height)| {
            allocate(cx.vm(), |_| {
                DOMRectReadOnly::new(0.0, 0.0, f64::from(width), f64::from(height))
            })
        }))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-visiblerect
    pub(crate) fn visible_rect(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<Option<Ref<DOMRectReadOnly>>> {
        let rect = self.of_contents(None, |contents| Some(contents.visible_rect));
        Ok(rect.map(|rect| {
            allocate(cx.vm(), |_| {
                DOMRectReadOnly::new(
                    f64::from(rect.x),
                    f64::from(rect.y),
                    f64::from(rect.width),
                    f64::from(rect.height),
                )
            })
        }))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-rotation
    pub(crate) fn rotation(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<f64> {
        Ok(self.of_contents(0.0, |contents| f64::from(contents.orientation.rotation)))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-flip
    pub(crate) fn flip(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<bool> {
        Ok(self.of_contents(false, |contents| contents.orientation.flip))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-displaywidth
    pub(crate) fn display_width(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.of_contents(0, |contents| contents.display_width))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-displayheight
    pub(crate) fn display_height(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.of_contents(0, |contents| contents.display_height))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-duration
    pub(crate) fn duration(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<u64>> {
        Ok(self.duration)
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-timestamp
    pub(crate) fn timestamp(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<i64> {
        Ok(self.timestamp)
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-colorspace
    pub(crate) fn color_space(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Ref<VideoColorSpace>> {
        Ok(self
            .color_space
            .get()
            .expect("a VideoFrame has its color space once created"))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-metadata
    pub(crate) fn metadata(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<VideoFrameMetadata> {
        // 1. If [[Detached]] is true, throw an InvalidStateError DOMException.
        self.open_contents()?;

        // 2. Return the result of calling Copy VideoFrame metadata with [[metadata]].
        Ok(VideoFrameMetadata {})
    }

    fn open_contents(&self) -> WebIdlResult<Contents> {
        self.contents
            .borrow()
            .clone()
            .ok_or_else(|| dom_exception("InvalidStateError", "The frame is closed"))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-allocationsize
    pub(crate) fn allocation_size(
        &self,
        _: &BrandedCallContext<'_>,
        options: VideoFrameCopyToOptions,
    ) -> WebIdlResult<u32> {
        // 1. If [[Detached]] is true, throw an InvalidStateError DOMException.
        let contents = self.open_contents()?;

        // 2. If [[format]] is null, throw a NotSupportedError DOMException.
        // 3. Let combinedLayout be the result of running the Parse VideoFrameCopyToOptions algorithm with options.
        // 4. If combinedLayout is an exception, throw combinedLayout.
        let (layout, _) = contents.parse_copy_to_options(&options)?;

        // 5. Return combinedLayout’s allocationSize.
        Ok(u32::try_from(layout.allocation_size).expect("a layout is at most as large as an unsigned long says"))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-copyto
    pub(crate) fn copy_to(
        &self,
        cx: &BrandedCallContext<'_>,
        promise: StoredPromise,
        destination: AllowSharedBufferSource,
        options: VideoFrameCopyToOptions,
    ) -> WebIdlResult<()> {
        // 1. If [[Detached]] is true, return a promise rejected with an InvalidStateError DOMException.
        let contents = self.open_contents()?;

        // 2. If [[format]] is null, return a promise rejected with a NotSupportedError DOMException.
        // 3. Let combinedLayout be the result of running the Parse VideoFrameCopyToOptions algorithm with options.
        // 4. If combinedLayout is an exception, return a promise rejected with combinedLayout.
        let (layout, rect) = contents.parse_copy_to_options(&options)?;

        // 5. If destination.byteLength is less than combinedLayout’s allocationSize, return a promise rejected with a
        //    TypeError.
        if byte_length_of(destination) < layout.allocation_size {
            return Err(type_error("The destination is smaller than the picture"));
        }

        // 6. If options.format is equal to one of RGBA, RGBX, BGRA, BGRX then:
        //    [...] Return the result of calling copyTo() on an RGB frame converted from this one.
        // FIXME: Convert to the color space of the options, which is display-p3 or sRGB.
        let format = options.format.unwrap_or(contents.format);
        let converted_rows = if format == contents.format {
            None
        } else {
            Some(
                contents
                    .resource
                    .rgb_rows(rect, format)
                    .ok_or_else(|| dom_exception("OperationError", "There is no memory for the picture"))?,
            )
        };

        // 7. Let p be a new Promise.
        // 8. Let copyStepsQueue be the result of starting a new parallel queue.
        // 9. Let planeLayouts be a new list.
        // 10. Enqueue the following steps to copyStepsQueue: [...] copy the planes, and queue a task to resolve p with
        //     planeLayouts.
        // NB: The planes are in memory, so they are copied at once.
        // SAFETY: Copying the planes neither runs script nor allocates a cell.
        unsafe {
            with_bytes_to_write(destination, |bytes| {
                if let Some(rows) = &converted_rows {
                    let plane = &layout.planes[0];
                    for (index, row) in rows.chunks_exact(plane.source_width_bytes).enumerate() {
                        let start = plane.destination_offset + index * plane.destination_stride;
                        bytes[start..start + row.len()].copy_from_slice(row);
                    }
                } else {
                    contents.resource.copy_planes(&layout, bytes);
                }
            });
        }

        // 11. Return p.
        let plane_layouts = layout
            .planes
            .iter()
            .map(|plane| PlaneLayout {
                offset: plane.destination_offset as u32,
                stride: plane.destination_stride as u32,
            })
            .collect();
        let value = sequence_to_js(cx, plane_layouts, |layout| layout.into_js(cx))?;
        promise.resolve(cx.vm(), value);
        Ok(())
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-clone
    pub(crate) fn clone(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<Ref<Self>> {
        // 1. If frame is [[Detached]], throw an InvalidStateError DOMException.
        let contents = self.open_contents()?;

        // 2. Return the result of running the Clone VideoFrame algorithm with this.
        Ok(Self::create(cx.vm(), contents, self.timestamp, self.duration))
    }

    // https://w3c.github.io/webcodecs/#dom-videoframe-close
    pub(crate) fn close(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        self.close_now();
        Ok(())
    }

    /// https://w3c.github.io/webcodecs/#close-videoframe
    fn close_now(&self) {
        self.detached.set(true);
        self.contents.borrow_mut().take();
        self.drawn_image.borrow_mut().take();
        for steps in self.when_closed.take() {
            steps();
        }
    }

    /// Has the steps, which hold no cells, run once the frame is closed.
    pub(crate) fn when_closed(&self, steps: impl FnOnce() + 'static) {
        self.when_closed.borrow_mut().push(Box::new(steps));
    }

    pub(crate) fn is_detached(&self) -> bool {
        self.detached.get()
    }

    /// The size that the frame is drawn at.
    pub(crate) fn display_size(&self) -> IntSize {
        self.of_contents(IntSize::default(), |contents| IntSize {
            width: i32::try_from(contents.display_width).unwrap_or(i32::MAX),
            height: i32::try_from(contents.display_height).unwrap_or(i32::MAX),
        })
    }

    /// The visible part of the picture, turned as it is to be shown, but not scaled to the display size.
    pub(crate) fn image(&self) -> Option<ImageFrameHandle> {
        if let Some(image) = self.drawn_image.borrow().as_ref() {
            return Some(image.clone());
        }
        let contents = self.contents.borrow().clone()?;
        let image = oriented_part_of_image(
            contents.resource.image()?,
            contents.visible_rect,
            contents.orientation.rotation,
            contents.orientation.flip,
        )?;
        *self.drawn_image.borrow_mut() = Some(image.clone());
        Some(image)
    }
}

impl Contents {
    /// https://w3c.github.io/webcodecs/#videoframe-parse-videoframecopytooptions
    /// The layout, and the part of the picture that it is of.
    fn parse_copy_to_options(&self, options: &VideoFrameCopyToOptions) -> WebIdlResult<(CombinedBufferLayout, Rect)> {
        // 1. Let defaultRect be the result of performing the getter steps for visibleRect.
        // 2. Let overrideRect be undefined.
        // 3. If options.rect exists, assign the value of options.rect to overrideRect.
        // 4. Let parsedRect be the result of running the Parse Visible Rect algorithm with defaultRect, overrideRect,
        //    [[coded width]], [[coded height]], and [[format]].
        // 5. If parsedRect is an exception, return parsedRect.
        let rect = match &options.rect {
            Some(rect) => rect_within(rect, self.resource.width, self.resource.height, self.format)?,
            None => self.visible_rect,
        };

        // 6. Let optLayout be undefined.
        // 7. If options.layout exists, assign its value to optLayout.
        // 8. Let format be undefined.
        // 9. If options.format does not exist, assign [[format]] to format.
        // 10. Otherwise, if options.format is equal to one of RGBA, RGBX, BGRA, BGRX, then assign options.format to
        //     format, otherwise return NotSupportedError.
        let format = options.format.unwrap_or(self.format);
        if format != self.format && !format.is_rgb() {
            return Err(dom_exception(
                "NotSupportedError",
                "A picture is only converted to a format of RGB",
            ));
        }
        // 11. Let combinedLayout be the result of running the Compute Layout and Allocation Size algorithm with
        //     parsedRect, format, and optLayout.
        // 12. Return combinedLayout.
        Ok((
            compute_layout_and_allocation_size(rect, format, options.layout.as_deref())?,
            rect,
        ))
    }
}

impl sent::Send for VideoFrame {
    fn send(&self) -> Option<Sent> {
        let contents = self.contents.borrow().clone()?;
        let mut sent = Sent::default();
        sent.i64(self.timestamp);
        sent.optional_u64(self.duration);
        sent.one_of(&VideoPixelFormat::ALL, Some(contents.format));
        let rect = contents.visible_rect;
        for value in [
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            u32::from(contents.orientation.rotation),
            contents.display_width,
            contents.display_height,
        ] {
            sent.u32(value);
        }
        sent.bool(contents.orientation.flip);
        contents.resource.send(&mut sent)?;
        Some(sent)
    }

    fn receive(vm: &Vm, mut received: Received) -> Option<Ref<Self>> {
        let timestamp = received.i64()?;
        let duration = received.optional_u64()?;
        let format = received.one_of(&VideoPixelFormat::ALL)??;
        let visible_rect = Rect {
            x: received.u32()?,
            y: received.u32()?,
            width: received.u32()?,
            height: received.u32()?,
        };
        let rotation = received.u32()?;
        let display_width = received.u32()?;
        let display_height = received.u32()?;
        let flip = received.bool()?;
        let resource = MediaResource::receive(received)?;
        let is_inside = visible_rect
            .x
            .checked_add(visible_rect.width)
            .is_some_and(|right| right <= resource.width)
            && visible_rect
                .y
                .checked_add(visible_rect.height)
                .is_some_and(|bottom| bottom <= resource.height);
        // NB: A frame has the format of its picture, or the opaque one that is equivalent to it.
        let has_format_of_resource = format == resource.format || format == resource.format.equivalent_opaque_format();
        if !is_inside
            || !has_format_of_resource
            || visible_rect.width == 0
            || visible_rect.height == 0
            || display_width == 0
            || display_height == 0
        {
            return None;
        }
        let contents = Contents {
            resource: Rc::new(resource),
            format,
            visible_rect,
            orientation: Orientation::new(f64::from(rotation), flip),
            display_width,
            display_height,
        };
        Some(Self::create(vm, contents, timestamp, duration))
    }
}

impl Serializable for VideoFrame {
    // https://w3c.github.io/webcodecs/#videoframe-transfer-serialization
    fn serialization_steps(
        &self,
        _: &BrandedCallContext<'_>,
        serialized: &mut SerializationWriter,
        for_storage: bool,
    ) -> WebIdlResult<()> {
        sent::serialize(self, serialized, for_storage)
    }

    fn deserialization_steps(
        cx: &BrandedCallContext<'_>,
        serialized: &mut SerializationReader,
    ) -> WebIdlResult<Ref<Self>> {
        sent::deserialize(cx.vm(), serialized)
    }
}

impl Transferable for VideoFrame {
    fn detached(&self) -> &Cell<bool> {
        &self.detached
    }

    fn transfer_steps(
        this: &Ref<Self>,
        _: &BrandedCallContext<'_>,
        data_holder: &mut TransferDataWriter,
    ) -> WebIdlResult<()> {
        sent::transfer::<Self>(this, data_holder)?;
        this.close_now();
        Ok(())
    }

    fn transfer_receiving_steps(
        cx: &BrandedCallContext<'_>,
        data_holder: &mut TransferDataReader,
    ) -> WebIdlResult<Ref<Self>> {
        sent::receive_transferred(cx.vm(), data_holder)
    }
}
