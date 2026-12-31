/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! The process with the graphics devices of one renderer, see LibWebGPU. What a page has a device do can't be stopped,
//! and a driver can crash on it, so each renderer has a process for it that can end.

#[cfg(feature = "allocator")]
extern crate ladybird_allocator;

#[path = "../../../../Libraries/RustDemangle.rs"]
mod rust_demangle;

#[path = "../../../../Libraries/RustPanic.rs"]
mod rust_panic;

use std::sync::Arc;

use libcore_rust::anonymous_buffer::AnonymousBuffer;
use libipc_rust::EndpointMessage;
use libipc_rust::startup_transport::take_over_startup_transport;
use libipc_rust::transport::Transport;
use libwebgpu_rust::messages::{Answer, CanvasFormat};
use libwebgpu_rust::server::{Presentation, Server};
use libwebgpu_rust::wgpu_core::id::{Id, Marker, RawId};
use libwebgpu_rust::wire;

#[allow(clippy::all, unused_imports, non_camel_case_types)]
pub(crate) mod ipc_types {
    pub use libcore_rust::anonymous_buffer::AnonymousBuffer as Core_AnonymousBuffer;
    include!(concat!(env!("OUT_DIR"), "/WebGPUServerEndpoint.rs"));
    include!(concat!(env!("OUT_DIR"), "/WebGPUClientEndpoint.rs"));
}

use ipc_types::web_gpuclient::messages::{Answers, Presented};
use ipc_types::web_gpuserver::Message;
use ipc_types::web_gpuserver::messages::Present;

fn post<M: EndpointMessage>(transport: &Transport, message: M) {
    // Once the renderer is gone, so is this process.
    if let Ok((bytes, attachments)) = message.encode_message() {
        let _ = transport.post_message(bytes, attachments);
    }
}

/// A number of 16 bits as one of the 256 steps from 0 to 1.
fn byte_of_half(bytes: [u8; 2]) -> u8 {
    let bits = u32::from(u16::from_le_bytes(bytes));
    let (is_negative, exponent, fraction) = (bits & 0x8000 != 0, (bits >> 10) & 0x1f, bits & 0x3ff);
    if is_negative || (exponent == 31 && fraction != 0) {
        return 0;
    }
    if exponent >= 15 {
        return 255;
    }
    let (fraction, exponent) = if exponent == 0 {
        (fraction, 1)
    } else {
        (fraction | 0x400, exponent)
    };
    let value = fraction as f32 * 2_f32.powi(exponent as i32 - 25);
    (value * 255.0 + 0.5) as u8
}

/// Copies the rows to where they follow one another without gaps, as blue, green, red and alpha.
fn copy_rows(
    rows: &[u8],
    stride: usize,
    width: usize,
    format: CanvasFormat,
    opaque: bool,
    pixels: &AnonymousBuffer,
) -> bool {
    let Ok(pixels) = pixels.map_read_write() else {
        return false;
    };
    let mut converted = vec![0; width * 4];
    let length = width * format.bytes_per_pixel() as usize;
    rows.chunks_exact(stride).enumerate().all(|(index, line)| {
        let line = &line[..length];
        let line = if format == CanvasFormat::Bgra8Unorm && !opaque {
            line
        } else {
            let targets = converted.as_chunks_mut::<4>().0.iter_mut();
            match format {
                CanvasFormat::Bgra8Unorm => converted.copy_from_slice(line),
                CanvasFormat::Rgba8Unorm => {
                    for (target, &[r, g, b, a]) in targets.zip(line.as_chunks::<4>().0) {
                        *target = [b, g, r, a];
                    }
                }
                CanvasFormat::Rgba16Float => {
                    for (target, &[r0, r1, g0, g1, b0, b1, a0, a1]) in targets.zip(line.as_chunks::<8>().0) {
                        *target = [[b0, b1], [g0, g1], [r0, r1], [a0, a1]].map(byte_of_half);
                    }
                }
            }
            if opaque {
                for pixel in converted.as_chunks_mut::<4>().0 {
                    pixel[3] = 255;
                }
            }
            &converted
        };
        pixels.copy_from(index * width * 4, line).is_ok()
    })
}

fn id<T: Marker>(raw: u64) -> Option<Id<T>> {
    let (index, epoch) = (raw as u32, (raw >> 32) as u32);
    // SAFETY: An id of nothing ends the server, which the renderer has only itself to blame for.
    (raw != 0 && index < wire::MOST_OBJECTS).then(|| unsafe { Id::from_raw(RawId::zip(index, epoch)) })
}

fn present(server: &Server, transport: &Arc<Transport>, message: Present) {
    let request = message.request;
    let to_renderer = transport.clone();
    let (Some(device), Some(queue), Some(texture), Some(format)) = (
        id(message.device),
        id(message.queue),
        id(message.texture),
        CanvasFormat::from_raw(message.format),
    ) else {
        return post(
            transport,
            Presented {
                request,
                success: false,
            },
        );
    };
    let Present {
        width,
        height,
        opaque,
        pixels,
        ..
    } = message;
    server.present(Presentation {
        device,
        queue,
        texture,
        width,
        height,
        bytes_per_pixel: format.bytes_per_pixel(),
        show: Box::new(move |rows| {
            let success =
                rows.is_some_and(|(rows, stride)| copy_rows(rows, stride, width as usize, format, opaque, &pixels));
            post(&to_renderer, Presented { request, success });
        }),
    });
}

fn run(mach_server_name: &str) -> Result<(), String> {
    let transport = Arc::new(take_over_startup_transport(mach_server_name)?);
    let to_renderer = transport.clone();
    let answer = move |answer: Answer| {
        post(
            &to_renderer,
            Answers {
                answers: wire::to_bytes(&answer),
            },
        );
        if let Answer::Ended(reason) = answer {
            ak::warnln!("WebGPU: {reason}");
            to_renderer.flush();
            // What a page left running goes on until the process ends.
            libcore_rust::process::terminate_immediately(0);
        }
    };
    let server =
        Server::start(libwebgpu_rust::wgpu_types::Backends::all(), answer).map_err(|error| error.to_string())?;
    while let Some(message) = transport.receive() {
        let (bytes, attachments) = message.into_parts();
        match Message::decode(bytes.as_ref(), attachments).map_err(|error| format!("{error:?}"))? {
            Message::Messages(messages) => server.send(messages.messages),
            Message::Present(message) => present(&server, &transport, message),
        }
    }
    Ok(())
}

#[unsafe(no_mangle)]
pub extern "C" fn web_gpu_run(mach_server_name: ak::Span<'_, u8>) -> i32 {
    let mach_server_name = String::from_utf8_lossy(mach_server_name.as_slice());
    libcore_rust::process::terminate_immediately(match run(&mach_server_name) {
        Ok(()) => 0,
        Err(error) => {
            ak::warnln!("WebGPU: {error}");
            1
        }
    })
}
