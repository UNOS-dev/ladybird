/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! The pixels that VideoFrames share, https://w3c.github.io/webcodecs/#media-resource, how they are laid out in the
//! pixel formats, https://w3c.github.io/webcodecs/#pixel-format, and how they become an image that can be drawn.

use core::cell::OnceCell;
use core::ffi::c_void;

use libgfx_rust::image_frame::ImageFrameHandle;
use libmedia_rust::gfx::AlphaType;
use libmedia_rust::subsampling::Subsampling;
use libmedia_rust::video_frame_metadata::frame_plane_layout;
use libmediaclient_rust::remote_page_decoder::DecodedPicture;

use super::buffers::type_error;
use super::sent::{Received, Sent};
use super::video_color_space::VideoColorSpaceInit;
use super::video_frame::{PlaneLayout, VideoPixelFormat};
use crate::bindings::WebIdlResult;
use crate::html::image_bitmap::{BitmapFormat, frame_of_pixels, frame_with_pixels};

/// The planes that WebCodecs/VideoFrame.cpp converts, which hold rows of samples without padding between them.
#[repr(C)]
struct PlanesToConvert {
    y: *const u8,
    y_size: usize,
    u: *const u8,
    u_size: usize,
    v: *const u8,
    v_size: usize,
    // Null for a picture without alpha.
    alpha: *const u8,
    alpha_size: usize,
    width: i32,
    height: i32,
    bit_depth: u8,
    subsampling_x: bool,
    subsampling_y: bool,
    alpha_is_premultiplied: bool,
    color_primaries: u8,
    transfer_characteristics: u8,
    matrix_coefficients: u8,
    video_full_range_flag: u8,
}

unsafe extern "C" {
    /// A Gfx::DecodedImageFrame allocated with new of the picture in the planes, or null if there is no memory for it.
    fn web_video_frame_create_image(planes: &PlanesToConvert) -> *mut c_void;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rect {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) width: u32,
    pub(super) height: u32,
}

/// How a plane of a pixel format relates to the picture.
#[derive(Clone, Copy)]
pub(super) struct PlaneFormat {
    pub(super) sample_bytes: usize,
    pub(super) subsampling_x: u32,
    pub(super) subsampling_y: u32,
}

impl PlaneFormat {
    const fn new(sample_bytes: usize, subsampling_x: u32, subsampling_y: u32) -> Self {
        Self {
            sample_bytes,
            subsampling_x,
            subsampling_y,
        }
    }

    pub(super) fn row_bytes(self, width: u32) -> usize {
        width.div_ceil(self.subsampling_x) as usize * self.sample_bytes
    }

    pub(super) fn row_count(self, height: u32) -> usize {
        height.div_ceil(self.subsampling_y) as usize
    }
}

/// The bit depth, the subsampling and whether there is alpha, of a pixel format with a plane for each component.
struct PlanarFormat {
    bit_depth: u8,
    subsampling: (u32, u32),
    has_alpha: bool,
}

impl VideoPixelFormat {
    pub(super) fn is_rgb(self) -> bool {
        matches!(self, Self::RGBA | Self::RGBX | Self::BGRA | Self::BGRX)
    }

    fn planar_format(self) -> Option<PlanarFormat> {
        let (bit_depth, subsampling, has_alpha) = match self {
            Self::I420 => (8, (2, 2), false),
            Self::I420P10 => (10, (2, 2), false),
            Self::I420P12 => (12, (2, 2), false),
            Self::I420A => (8, (2, 2), true),
            Self::I420AP10 => (10, (2, 2), true),
            Self::I420AP12 => (12, (2, 2), true),
            Self::I422 => (8, (2, 1), false),
            Self::I422P10 => (10, (2, 1), false),
            Self::I422P12 => (12, (2, 1), false),
            Self::I422A => (8, (2, 1), true),
            Self::I422AP10 => (10, (2, 1), true),
            Self::I422AP12 => (12, (2, 1), true),
            Self::I444 => (8, (1, 1), false),
            Self::I444P10 => (10, (1, 1), false),
            Self::I444P12 => (12, (1, 1), false),
            Self::I444A => (8, (1, 1), true),
            Self::I444AP10 => (10, (1, 1), true),
            Self::I444AP12 => (12, (1, 1), true),
            Self::NV12 | Self::RGBA | Self::RGBX | Self::BGRA | Self::BGRX => return None,
        };
        Some(PlanarFormat {
            bit_depth,
            subsampling,
            has_alpha,
        })
    }

    fn of_decoded_picture(bit_depth: u8, subsampling: Subsampling, has_alpha: bool) -> Option<Self> {
        Some(match (subsampling.x(), subsampling.y(), bit_depth, has_alpha) {
            (true, true, 8, false) => Self::I420,
            (true, true, 10, false) => Self::I420P10,
            (true, true, 12, false) => Self::I420P12,
            (true, true, 8, true) => Self::I420A,
            (true, true, 10, true) => Self::I420AP10,
            (true, true, 12, true) => Self::I420AP12,
            (true, false, 8, false) => Self::I422,
            (true, false, 10, false) => Self::I422P10,
            (true, false, 12, false) => Self::I422P12,
            (true, false, 8, true) => Self::I422A,
            (true, false, 10, true) => Self::I422AP10,
            (true, false, 12, true) => Self::I422AP12,
            (false, false, 8, false) => Self::I444,
            (false, false, 10, false) => Self::I444P10,
            (false, false, 12, false) => Self::I444P12,
            (false, false, 8, true) => Self::I444A,
            (false, false, 10, true) => Self::I444AP10,
            (false, false, 12, true) => Self::I444AP12,
            _ => return None,
        })
    }

    pub(super) fn planes(self) -> Vec<PlaneFormat> {
        let Some(format) = self.planar_format() else {
            return if self == Self::NV12 {
                vec![PlaneFormat::new(1, 1, 1), PlaneFormat::new(2, 2, 2)]
            } else {
                vec![PlaneFormat::new(4, 1, 1)]
            };
        };
        let sample_bytes = if format.bit_depth > 8 { 2 } else { 1 };
        let (x, y) = format.subsampling;
        let mut planes = vec![
            PlaneFormat::new(sample_bytes, 1, 1),
            PlaneFormat::new(sample_bytes, x, y),
            PlaneFormat::new(sample_bytes, x, y),
        ];
        if format.has_alpha {
            planes.push(PlaneFormat::new(sample_bytes, 1, 1));
        }
        planes
    }
}

/// https://w3c.github.io/webcodecs/#computed-plane-layout
pub(super) struct ComputedPlaneLayout {
    pub(super) destination_offset: usize,
    pub(super) destination_stride: usize,
    pub(super) source_top: usize,
    pub(super) source_height: usize,
    pub(super) source_left_bytes: usize,
    pub(super) source_width_bytes: usize,
}

/// https://w3c.github.io/webcodecs/#combined-buffer-layout
pub(super) struct CombinedBufferLayout {
    pub(super) allocation_size: usize,
    pub(super) planes: Vec<ComputedPlaneLayout>,
}

/// https://w3c.github.io/webcodecs/#videoframe-verify-rect-offset-alignment
pub(super) fn verify_rect_offset_alignment(format: VideoPixelFormat, rect: Rect) -> WebIdlResult<()> {
    for plane in format.planes() {
        if !rect.x.is_multiple_of(plane.subsampling_x) || !rect.y.is_multiple_of(plane.subsampling_y) {
            return Err(type_error("The rectangle does not start at a sample of every plane"));
        }
    }
    Ok(())
}

/// https://w3c.github.io/webcodecs/#videoframe-compute-layout-and-allocation-size
pub(super) fn compute_layout_and_allocation_size(
    rect: Rect,
    format: VideoPixelFormat,
    layout: Option<&[PlaneLayout]>,
) -> WebIdlResult<CombinedBufferLayout> {
    let overflow = || type_error("The layout is too large");

    // 1. Let numPlanes be the number of planes as defined by format.
    let plane_formats = format.planes();

    // 2. If layout is not undefined and its length does not equal numPlanes, throw a TypeError.
    if layout.is_some_and(|layout| layout.len() != plane_formats.len()) {
        return Err(type_error("The layout does not have as many planes as the format"));
    }

    // 3. Let minAllocationSize be 0.
    let mut minimum_allocation_size = 0usize;

    // 4. Let computedLayouts be a new list.
    let mut planes = Vec::with_capacity(plane_formats.len());

    // 5. Let endOffsets be a new list.
    let mut end_offsets: Vec<usize> = Vec::with_capacity(plane_formats.len());

    // 6. Let planeIndex be 0.
    // 7. While planeIndex < numPlanes:
    for (index, plane_format) in plane_formats.iter().enumerate() {
        // [...] Initialize computedLayout from the subsampling factors and the sample bytes of the plane.
        let mut plane = ComputedPlaneLayout {
            source_top: rect.y.div_ceil(plane_format.subsampling_y) as usize,
            source_height: plane_format.row_count(rect.height),
            source_left_bytes: (rect.x / plane_format.subsampling_x) as usize * plane_format.sample_bytes,
            source_width_bytes: plane_format.row_bytes(rect.width),
            destination_offset: 0,
            destination_stride: 0,
        };

        // If layout is not undefined:
        if let Some(layout) = layout {
            // If planeLayout.stride is less than computedLayout's sourceWidthBytes, return a TypeError.
            if (layout[index].stride as usize) < plane.source_width_bytes {
                return Err(type_error("A stride of the layout is less than a row takes"));
            }
            plane.destination_offset = layout[index].offset as usize;
            plane.destination_stride = layout[index].stride as usize;
        } else {
            // Otherwise: [...] The planes follow each other without padding.
            plane.destination_offset = minimum_allocation_size;
            plane.destination_stride = plane.source_width_bytes;
        }

        // Let planeSize be the product of multiplying computedLayout's destinationStride and sourceHeight.
        // Let planeEnd be the sum of planeSize and computedLayout's destinationOffset.
        // If planeSize or planeEnd is greater than maximum range of unsigned long, return a TypeError.
        let plane_size = plane
            .destination_stride
            .checked_mul(plane.source_height)
            .ok_or_else(overflow)?;
        let plane_end = plane_size
            .checked_add(plane.destination_offset)
            .filter(|end| u32::try_from(*end).is_ok())
            .ok_or_else(overflow)?;

        // Assign the maximum of minAllocationSize and planeEnd to minAllocationSize.
        minimum_allocation_size = minimum_allocation_size.max(plane_end);

        // If a plane overlaps with an earlier one, return a TypeError.
        if planes
            .iter()
            .zip(&end_offsets)
            .any(|(earlier, end): (&ComputedPlaneLayout, _)| {
                plane_end > earlier.destination_offset && *end > plane.destination_offset
            })
        {
            return Err(type_error("The planes of the layout overlap"));
        }
        end_offsets.push(plane_end);
        planes.push(plane);
    }

    // 8. Let combinedLayout be a new combined buffer layout, [...]
    Ok(CombinedBufferLayout {
        allocation_size: minimum_allocation_size,
        planes,
    })
}

struct Plane {
    offset: usize,
    stride: usize,
}

enum Pixels {
    Bytes(Box<[u8]>),
    // Of an image, which has a pixel format of RGB.
    OfImage(ImageFrameHandle),
}

pub(super) struct MediaResource {
    pub(super) format: VideoPixelFormat,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) color_space: VideoColorSpaceInit,
    alpha_is_premultiplied: bool,
    pixels: Pixels,
    planes: Vec<Plane>,
    image: OnceCell<Option<ImageFrameHandle>>,
}

impl MediaResource {
    pub(super) fn of_decoded_picture(picture: DecodedPicture) -> Option<Self> {
        let metadata = &picture.metadata;
        let format = VideoPixelFormat::of_decoded_picture(
            metadata.bit_depth,
            metadata.subsampling,
            metadata.alpha_type.is_some(),
        )?;
        let layout = frame_plane_layout(
            metadata.size,
            metadata.bit_depth,
            metadata.subsampling,
            metadata.alpha_type.is_some(),
        )
        .ok()?;
        let width = u32::try_from(metadata.size.width()).ok()?;
        let height = u32::try_from(metadata.size.height()).ok()?;
        let offsets = [0, layout.u_offset, layout.v_offset, layout.alpha_offset];
        Some(Self {
            format,
            width,
            height,
            color_space: VideoColorSpaceInit::of_code_points(metadata.color_metadata.cicp),
            alpha_is_premultiplied: metadata.alpha_type == Some(AlphaType::Premultiplied),
            planes: format
                .planes()
                .iter()
                .zip(offsets)
                .map(|(plane, offset)| Plane {
                    offset,
                    stride: plane.row_bytes(width),
                })
                .collect(),
            pixels: Pixels::Bytes(picture.planes),
            image: OnceCell::new(),
        })
    }

    /// The part of the source that the layout describes, whose rows this holds without padding between them.
    pub(super) fn copy_of_buffer(
        format: VideoPixelFormat,
        width: u32,
        height: u32,
        color_space: VideoColorSpaceInit,
        source: &[u8],
        layout: &CombinedBufferLayout,
    ) -> Self {
        let mut bytes = Vec::new();
        let mut planes = Vec::with_capacity(layout.planes.len());
        for plane in &layout.planes {
            planes.push(Plane {
                offset: bytes.len(),
                stride: plane.source_width_bytes,
            });
            for row in 0..plane.source_height {
                let start = plane.destination_offset + row * plane.destination_stride;
                bytes.extend_from_slice(&source[start..start + plane.source_width_bytes]);
            }
        }
        Self {
            format,
            width,
            height,
            color_space,
            alpha_is_premultiplied: false,
            pixels: Pixels::Bytes(bytes.into_boxed_slice()),
            planes,
            image: OnceCell::new(),
        }
    }

    pub(super) fn of_image(image: ImageFrameHandle, discard_alpha: bool) -> Option<Self> {
        let width = u32::try_from(image.width()).ok()?;
        let height = u32::try_from(image.height()).ok()?;
        let bitmap_format = BitmapFormat::from_value(image.bitmap_format_value())?;
        let (format, opaque_format) = match bitmap_format {
            BitmapFormat::BGRx8888 => (VideoPixelFormat::BGRX, VideoPixelFormat::BGRX),
            BitmapFormat::BGRA8888 => (VideoPixelFormat::BGRA, VideoPixelFormat::BGRX),
            BitmapFormat::RGBx8888 => (VideoPixelFormat::RGBX, VideoPixelFormat::RGBX),
            BitmapFormat::RGBA8888 => (VideoPixelFormat::RGBA, VideoPixelFormat::RGBX),
        };
        let resource = Self {
            format,
            width,
            height,
            // FIXME: Say which color space the image is in, where it is another than sRGB.
            color_space: VideoColorSpaceInit::SRGB,
            alpha_is_premultiplied: image.alpha_type_value() == 0,
            image: OnceCell::from(Some(image.clone())),
            planes: vec![Plane {
                offset: 0,
                stride: image.pitch(),
            }],
            pixels: Pixels::OfImage(image),
        };
        if discard_alpha && opaque_format != format {
            return resource.without_alpha(opaque_format);
        }
        Some(resource)
    }

    /// The same picture in the opaque format that is equivalent to its own.
    pub(super) fn without_alpha(&self, format: VideoPixelFormat) -> Option<Self> {
        let rect = self.whole();
        let layout = compute_layout_and_allocation_size(rect, format, None).ok()?;
        let bytes = if format.is_rgb() {
            self.rgb_rows(rect, format)?
        } else {
            // NB: The planes of the opaque format are the first ones of the format with alpha.
            let mut bytes = vec![0; layout.allocation_size];
            self.copy_planes(&layout, &mut bytes);
            bytes
        };
        Some(Self::copy_of_buffer(
            format,
            self.width,
            self.height,
            self.color_space,
            &bytes,
            &layout,
        ))
    }

    pub(super) fn send(&self, sent: &mut Sent) -> Option<()> {
        sent.one_of(&VideoPixelFormat::ALL, Some(self.format));
        sent.u32(self.width);
        sent.u32(self.height);
        self.color_space.send(sent);
        let layout = compute_layout_and_allocation_size(self.whole(), self.format, None).ok()?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(layout.allocation_size).ok()?;
        bytes.resize(layout.allocation_size, 0);
        self.copy_planes(&layout, &mut bytes);
        // NB: The planes of a decoded picture keep the alpha that they have.
        sent.bool(self.alpha_is_premultiplied && !self.format.is_rgb());
        sent.rest(&bytes);
        Some(())
    }

    pub(super) fn receive(mut received: Received) -> Option<Self> {
        let format = received.one_of(&VideoPixelFormat::ALL)??;
        let width = received.u32()?;
        let height = received.u32()?;
        let color_space = VideoColorSpaceInit::receive(&mut received)?;
        let alpha_is_premultiplied = received.bool()?;
        let bytes = received.rest();
        let rect = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        let layout = compute_layout_and_allocation_size(rect, format, None).ok()?;
        if layout.allocation_size == 0 || layout.allocation_size != bytes.len() {
            return None;
        }
        Some(Self {
            alpha_is_premultiplied,
            ..Self::copy_of_buffer(format, width, height, color_space, bytes, &layout)
        })
    }

    fn whole(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }

    fn bytes(&self) -> &[u8] {
        match &self.pixels {
            Pixels::Bytes(bytes) => bytes,
            // SAFETY: The handle keeps the pixels mapped, and nothing writes to the pixels of an image.
            Pixels::OfImage(image) => unsafe {
                ak::slice_from_raw_parts(image.pixels().as_ptr(), image.size_in_bytes())
            },
        }
    }

    pub(super) fn byte_count(&self) -> usize {
        self.bytes().len()
    }

    /// Copies the parts of the planes that the layout names into the destination, which is large enough.
    pub(super) fn copy_planes(&self, layout: &CombinedBufferLayout, destination: &mut [u8]) {
        let bytes = self.bytes();
        for (plane, computed) in self.planes.iter().zip(&layout.planes) {
            for row in 0..computed.source_height {
                let source_start =
                    plane.offset + (computed.source_top + row) * plane.stride + computed.source_left_bytes;
                let destination_start = computed.destination_offset + row * computed.destination_stride;
                let row_bytes = &bytes[source_start..source_start + computed.source_width_bytes];
                let destination = &mut destination[destination_start..destination_start + computed.source_width_bytes];
                destination.copy_from_slice(row_bytes);
                if self.alpha_is_premultiplied && self.format.is_rgb() {
                    unpremultiply(destination);
                }
            }
        }
    }

    /// The rows of the rectangle in the RGB pixel format, without padding between them and with alpha that is not
    /// premultiplied, or nothing if there is no memory for the image that they are taken from.
    pub(super) fn rgb_rows(&self, rect: Rect, format: VideoPixelFormat) -> Option<Vec<u8>> {
        let image = self.image()?;
        let source_format = BitmapFormat::from_value(image.bitmap_format_value())?;
        // SAFETY: The handle keeps the pixels mapped, and nothing writes to the pixels of an image.
        let bytes = unsafe { ak::slice_from_raw_parts(image.pixels().as_ptr(), image.size_in_bytes()) };
        let is_premultiplied = image.alpha_type_value() == 0;
        let source_has_blue_first = matches!(source_format, BitmapFormat::BGRx8888 | BitmapFormat::BGRA8888);
        let source_is_opaque = matches!(source_format, BitmapFormat::BGRx8888 | BitmapFormat::RGBx8888);
        let has_blue_first = matches!(format, VideoPixelFormat::BGRA | VideoPixelFormat::BGRX);
        let is_opaque = matches!(format, VideoPixelFormat::RGBX | VideoPixelFormat::BGRX);
        let row_bytes = rect.width as usize * 4;
        let mut rows = Vec::with_capacity(row_bytes * rect.height as usize);
        for y in rect.y..rect.y + rect.height {
            let start = y as usize * image.pitch() + rect.x as usize * 4;
            let row_start = rows.len();
            rows.extend_from_slice(&bytes[start..start + row_bytes]);
            let row = &mut rows[row_start..];
            if is_premultiplied && !source_is_opaque {
                unpremultiply(row);
            }
            for pixel in row.as_chunks_mut::<4>().0 {
                if source_has_blue_first != has_blue_first {
                    pixel.swap(0, 2);
                }
                if source_is_opaque || is_opaque {
                    pixel[3] = u8::MAX;
                }
            }
        }
        Some(rows)
    }

    /// The whole picture as an image that can be drawn, or nothing if there is no memory for it.
    pub(super) fn image(&self) -> Option<&ImageFrameHandle> {
        self.image.get_or_init(|| self.create_image()).as_ref()
    }

    fn create_image(&self) -> Option<ImageFrameHandle> {
        let width = i32::try_from(self.width).ok()?;
        let height = i32::try_from(self.height).ok()?;
        let bytes = self.bytes();
        let bitmap_format = match self.format {
            VideoPixelFormat::RGBA => Some(BitmapFormat::RGBA8888),
            VideoPixelFormat::RGBX => Some(BitmapFormat::RGBx8888),
            VideoPixelFormat::BGRA => Some(BitmapFormat::BGRA8888),
            VideoPixelFormat::BGRX => Some(BitmapFormat::BGRx8888),
            _ => None,
        };
        if let Some(bitmap_format) = bitmap_format {
            return frame_of_pixels(width, height, self.planes[0].stride, bitmap_format, bytes);
        }

        let plane = |index: usize, plane_format: PlaneFormat| {
            let plane = &self.planes[index];
            &bytes[plane.offset..plane.offset + plane.stride * plane_format.row_count(self.height)]
        };
        let plane_formats = self.format.planes();
        let y = plane(0, plane_formats[0]);
        // NB: The planes of chroma that NV12 interleaves.
        let (mut separated_u, mut separated_v) = (Vec::new(), Vec::new());
        let (u, v, alpha, bit_depth, subsampling) = if let Some(format) = self.format.planar_format() {
            (
                plane(1, plane_formats[1]),
                plane(2, plane_formats[2]),
                format.has_alpha.then(|| plane(3, plane_formats[3])),
                format.bit_depth,
                format.subsampling,
            )
        } else {
            for [u, v] in plane(1, plane_formats[1]).as_chunks::<2>().0 {
                separated_u.push(*u);
                separated_v.push(*v);
            }
            (separated_u.as_slice(), separated_v.as_slice(), None, 8, (2, 2))
        };
        let code_points = self.color_space.code_points();
        let planes = PlanesToConvert {
            y: y.as_ptr(),
            y_size: y.len(),
            u: u.as_ptr(),
            u_size: u.len(),
            v: v.as_ptr(),
            v_size: v.len(),
            alpha: alpha.map_or(core::ptr::null(), <[u8]>::as_ptr),
            alpha_size: alpha.map_or(0, <[u8]>::len),
            width,
            height,
            bit_depth,
            subsampling_x: subsampling.0 > 1,
            subsampling_y: subsampling.1 > 1,
            alpha_is_premultiplied: self.alpha_is_premultiplied,
            color_primaries: code_points.color_primaries() as u8,
            transfer_characteristics: code_points.transfer_characteristics() as u8,
            matrix_coefficients: code_points.matrix_coefficients() as u8,
            video_full_range_flag: code_points.video_full_range_flag() as u8,
        };
        // SAFETY: The planes are lent for the call, which hands over a frame that it allocated with new, or null.
        unsafe {
            let image = web_video_frame_create_image(&planes);
            (!image.is_null()).then(|| ImageFrameHandle::adopt(image))
        }
    }
}

/// The part of the image in the rectangle, turned clockwise by the rotation in degrees and then flipped horizontally.
pub(super) fn oriented_part_of_image(
    image: &ImageFrameHandle,
    rect: Rect,
    rotation: u16,
    flip: bool,
) -> Option<ImageFrameHandle> {
    let is_whole_image =
        rect.x == 0 && rect.y == 0 && rect.width as i32 == image.width() && rect.height as i32 == image.height();
    if is_whole_image && rotation == 0 && !flip {
        return Some(image.clone());
    }
    // SAFETY: The handle keeps the pixels mapped, and nothing writes to the pixels of an image.
    let bytes = unsafe { ak::slice_from_raw_parts(image.pixels().as_ptr(), image.size_in_bytes()) };
    let (width, height) = if rotation == 90 || rotation == 270 {
        (rect.height, rect.width)
    } else {
        (rect.width, rect.height)
    };
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        for x in 0..width {
            let x = if flip { width - 1 - x } else { x };
            let (source_x, source_y) = match rotation {
                90 => (y, rect.height - 1 - x),
                180 => (rect.width - 1 - x, rect.height - 1 - y),
                270 => (rect.width - 1 - y, x),
                _ => (x, y),
            };
            let start = (rect.y + source_y) as usize * image.pitch() + (rect.x + source_x) as usize * 4;
            pixels.extend_from_slice(&bytes[start..start + 4]);
        }
    }
    frame_with_pixels(image, i32::try_from(width).ok()?, i32::try_from(height).ok()?, &pixels)
}

fn unpremultiply(row: &mut [u8]) {
    for pixel in row.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for component in &mut pixel[..3] {
            *component = ((u32::from(*component) * 255 + alpha / 2) / alpha).min(255) as u8;
        }
    }
}
