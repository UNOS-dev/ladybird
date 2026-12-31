/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! https://w3c.github.io/webcodecs/

pub(crate) mod audio_data;
pub(crate) mod audio_decoder;
mod buffers;
mod decoder;
pub(crate) mod encoded_audio_chunk;
mod encoded_chunk;
pub(crate) mod encoded_video_chunk;
mod media_resource;
mod sent;
pub(crate) mod video_color_space;
pub(crate) mod video_decoder;
pub(crate) mod video_frame;
