/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! The pixels of images of the page, in the formats of textures.
//! https://gpuweb.github.io/gpuweb/#dom-gpuqueue-copyexternalimagetotexture

use libcompositing_rust::display_list::canvas_2d_recorder::ColorSpace;
use libgfx_rust::image_frame::ImageFrameHandle;
use libwebgpu_rust::messages::Message;
use libwebgpu_rust::wgpu_core::command::TexelCopyTextureInfo;
use libwebgpu_rust::wgpu_core::id::TextureId;
use libwebgpu_rust::wgpu_types as wgt;
use libwebgpu_rust::wgpu_types::TextureFormat;

use super::objects::Device;
use crate::canvas_2d::canvas::image_frame_from_pixels;
use crate::html::canvas_pattern::read_back_current_video_frame;
use crate::html::image_bitmap::BitmapFormat;
use crate::web_gl::canvas::{TexImageSourceKind, texture_image_frame};
use crate::web_gl::web_gl_rendering_context_overloads::TexImageSource;

/// The image as it is now, or none if it has no picture.
pub(super) fn frame_of(source: &TexImageSource) -> Option<ImageFrameHandle> {
    match *source {
        TexImageSource::ImageBitmap(bitmap) => bitmap.frame(),
        TexImageSource::ImageData(data) => {
            let (width, height) = data.size();
            // SAFETY: Nothing runs script while the pixels are copied.
            unsafe {
                image_frame_from_pixels(
                    data.pixels()?,
                    width as usize * 4,
                    width as i32,
                    height as i32,
                    ColorSpace::Srgb,
                )
            }
        }
        TexImageSource::HTMLImageElement(image) => texture_image_frame(image, TexImageSourceKind::HTMLImageElement),
        TexImageSource::HTMLCanvasElement(canvas) => texture_image_frame(canvas, TexImageSourceKind::HTMLCanvasElement),
        TexImageSource::HTMLVideoElement(video) => read_back_current_video_frame(video, ColorSpace::Srgb),
        TexImageSource::OffscreenCanvas(canvas) => canvas.get_srgb_frame_from_surface(),
        TexImageSource::VideoFrame(frame) => frame.image(),
    }
}

fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let fraction = bits & 0x7f_ffff;
    if exponent <= 0 {
        // The numbers of a color are at most 1, and those that are this close to 0 have fewer bits.
        if exponent < -10 {
            return sign;
        }
        let fraction = fraction | 0x80_0000;
        let shift = 14 - exponent;
        return sign | ((fraction + (1 << (shift - 1))) >> shift) as u16;
    }
    sign | (((exponent as u32) << 10) + ((fraction + 0x1000) >> 13)).min(0x7bff) as u16
}

/// How to write one pixel of red, green, blue and alpha, or none for a format that images can't be copied to.
fn writer(format: TextureFormat) -> Option<fn([f32; 4], &mut Vec<u8>)> {
    fn byte(value: f32) -> u8 {
        (value * 255.0 + 0.5) as u8
    }
    Some(match format {
        TextureFormat::R8Unorm => |[r, ..], out| out.push(byte(r)),
        TextureFormat::Rg8Unorm => |[r, g, ..], out| out.extend([r, g].map(byte)),
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => |color, out| out.extend(color.map(byte)),
        TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb => {
            |[r, g, b, a], out| out.extend([b, g, r, a].map(byte))
        }
        TextureFormat::Rgb10a2Unorm => |[r, g, b, a], out| {
            let ten = |value: f32| (value * 1023.0 + 0.5) as u32;
            let bits = ten(r) | ten(g) << 10 | ten(b) << 20 | ((a * 3.0 + 0.5) as u32) << 30;
            out.extend(bits.to_le_bytes());
        },
        TextureFormat::R16Float => |[r, ..], out| out.extend(half(r).to_le_bytes()),
        TextureFormat::Rg16Float => {
            |[r, g, ..], out| out.extend([r, g].map(|value| half(value).to_le_bytes()).as_flattened())
        }
        TextureFormat::Rgba16Float => {
            |color, out| out.extend(color.map(|value| half(value).to_le_bytes()).as_flattened())
        }
        TextureFormat::R32Float => |[r, ..], out| out.extend(r.to_le_bytes()),
        TextureFormat::Rg32Float => |[r, g, ..], out| out.extend([r, g].map(f32::to_le_bytes).as_flattened()),
        TextureFormat::Rgba32Float => |color, out| out.extend(color.map(f32::to_le_bytes).as_flattened()),
        _ => return None,
    })
}

pub(super) fn can_copy_to(format: TextureFormat) -> bool {
    writer(format).is_some()
}

pub(super) struct Part {
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) width: u32,
    pub(super) height: u32,
}

/// What writes the whole image, with premultiplied alpha, into the texture of the format rgba8unorm and the image's size.
pub(super) fn message_with_image(device: &Device, texture: TextureId, frame: &ImageFrameHandle) -> Option<Message> {
    let part = Part {
        x: 0,
        y: 0,
        width: u32::try_from(frame.width()).ok()?,
        height: u32::try_from(frame.height()).ok()?,
    };
    Some(Message::WriteTexture {
        device: device.id(),
        queue: device.queue(),
        destination: TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgt::Origin3d::ZERO,
            aspect: wgt::TextureAspect::All,
        },
        data: pixels_of(frame, &part, false, true, TextureFormat::Rgba8Unorm)?,
        layout: wgt::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(part.width * 4),
            rows_per_image: Some(part.height),
        },
        size: wgt::Extent3d {
            width: part.width,
            height: part.height,
            depth_or_array_layers: 1,
        },
    })
}

/// The pixels of the part of the image, which is in it, in rows without gaps.
// FIXME: Respect the color space of the image and the one that is asked for.
pub(super) fn pixels_of(
    frame: &ImageFrameHandle,
    part: &Part,
    flip_y: bool,
    premultiplied: bool,
    format: TextureFormat,
) -> Option<Vec<u8>> {
    let write = writer(format)?;
    let bitmap_format = BitmapFormat::from_value(frame.bitmap_format_value())?;
    let (is_bgr, is_opaque) = match bitmap_format {
        BitmapFormat::BGRx8888 => (true, true),
        BitmapFormat::BGRA8888 => (true, false),
        BitmapFormat::RGBx8888 => (false, true),
        BitmapFormat::RGBA8888 => (false, false),
    };
    let is_premultiplied = frame.alpha_type_value() == 0;
    let is_plain_copy = (is_opaque || is_premultiplied == premultiplied)
        && !is_opaque
        && match format {
            TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => !is_bgr,
            TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb => is_bgr,
            _ => false,
        };
    let mut out = Vec::new();
    let texel = format.block_copy_size(None)? as usize;
    out.try_reserve_exact(part.width as usize * part.height as usize * texel)
        .ok()?;
    for row in 0..part.height {
        let y = part.y + if flip_y { part.height - 1 - row } else { row };
        // SAFETY: The caller asks for a part of the picture, whose rows are the pitch apart.
        let row = unsafe {
            core::slice::from_raw_parts(
                frame
                    .pixels()
                    .as_ptr()
                    .add(y as usize * frame.pitch() + part.x as usize * 4),
                part.width as usize * 4,
            )
        };
        if is_plain_copy {
            out.extend_from_slice(row);
            continue;
        }
        for pixel in row.as_chunks::<4>().0 {
            let [mut r, g, mut b, mut a] = pixel.map(|value| f32::from(value) / 255.0);
            if is_bgr {
                core::mem::swap(&mut r, &mut b);
            }
            if is_opaque {
                a = 1.0;
            }
            let factor = match (is_opaque || is_premultiplied == premultiplied, premultiplied) {
                (true, _) => 1.0,
                (false, true) => a,
                (false, false) if a > 0.0 => 1.0 / a,
                (false, false) => 0.0,
            };
            write(
                [r * factor, g * factor, b * factor, a].map(|value| value.min(1.0)),
                &mut out,
            );
        }
    }
    Some(out)
}
