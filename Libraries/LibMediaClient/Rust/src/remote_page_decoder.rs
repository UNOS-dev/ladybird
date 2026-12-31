/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! A decoder in the MediaServer that a page feeds itself, for https://w3c.github.io/webcodecs/.

use crate::client::{Client, media_server_gone_error};
use crate::ipc_types::media_client;
use crate::ipc_types::media_server::messages;
use ak::time::Duration;
use libaudio_rust::channel_map::ChannelMap;
use libaudio_rust::limits::audio_sample_rate_is_outside_limits;
use libcore_rust::anonymous_buffer::AnonymousBuffer;
use libmedia_rust::decoder_error::DecoderError;
use libmedia_rust::limits::MAX_DECODED_AUDIO_BYTE_COUNT;
use libmedia_rust::video_frame_metadata::{VideoFrameMetadata, frame_plane_layout};
use std::cell::RefCell;
use std::rc::Rc;

// The planes are laid out by frame_plane_layout(), and are in memory of this process alone.
pub struct DecodedPicture {
    pub metadata: VideoFrameMetadata,
    pub planes: Box<[u8]>,
}

impl DecodedPicture {
    pub(crate) fn from_server(metadata: VideoFrameMetadata, planes: &AnonymousBuffer) -> Option<Self> {
        if !metadata.is_valid() || metadata.attached_alpha_bit_depth.is_some() {
            return None;
        }
        let layout = frame_plane_layout(
            metadata.size,
            metadata.bit_depth,
            metadata.subsampling,
            metadata.alpha_type.is_some(),
        )
        .ok()?;
        Some(Self {
            metadata,
            planes: copy_from_server(planes, layout.total_byte_count)?,
        })
    }
}

// The 32-bit samples of each channel follow those of the one before it.
pub struct DecodedSamples {
    pub timestamp: Duration,
    pub sample_rate: u32,
    pub channel_count: u32,
    pub frame_count: u64,
    pub planar_samples: Box<[u8]>,
}

impl DecodedSamples {
    pub(crate) fn from_server(message: &media_client::messages::PageDecoderAudioDecoded) -> Option<Self> {
        let byte_count = message
            .frame_count
            .checked_mul(u64::from(message.channel_count))?
            .checked_mul(size_of::<f32>() as u64)?;
        if byte_count == 0
            || byte_count > MAX_DECODED_AUDIO_BYTE_COUNT as u64
            || message.channel_count as usize > ChannelMap::capacity()
            || audio_sample_rate_is_outside_limits(u64::from(message.sample_rate))
        {
            return None;
        }
        Some(Self {
            timestamp: message.timestamp,
            sample_rate: message.sample_rate,
            channel_count: message.channel_count,
            frame_count: message.frame_count,
            planar_samples: copy_from_server(&message.planar_samples, usize::try_from(byte_count).ok()?)?,
        })
    }
}

// The server may still write to the memory, so what is in it is copied out rather than lent.
fn copy_from_server(buffer: &AnonymousBuffer, byte_count: usize) -> Option<Box<[u8]>> {
    let mapping = buffer.map_read_only().ok()?;
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(byte_count).ok()?;
    bytes.resize(byte_count, 0);
    mapping.copy_to(0, &mut bytes).ok()?;
    Some(bytes.into_boxed_slice())
}

pub enum PageDecoderReport {
    // The decoder has started on the oldest chunk that it had not started on yet.
    ChunkTaken,
    Picture(DecodedPicture),
    Samples(DecodedSamples),
    Flushed(u64),
    // Nothing is reported after this.
    Failed(DecoderError),
}

pub type PageDecoderReportCallback = Rc<dyn Fn(PageDecoderReport)>;

pub struct RemotePageDecoder {
    client: RefCell<Option<Rc<Client>>>,
    id: u64,
    on_report: PageDecoderReportCallback,
}

pub struct PageDecoderFormat<'a> {
    pub codecs_parameter: &'a str,
    pub codec_configuration: &'a [u8],
    // Zero for video.
    pub sample_rate: u32,
    pub channel_count: u8,
}

impl RemotePageDecoder {
    // The callback runs from the event loop of this thread, until the decoder is dropped.
    pub fn create(format: &PageDecoderFormat<'_>, on_report: PageDecoderReportCallback) -> Result<Rc<Self>, String> {
        let client = Client::acquire()?;
        let id = client.allocate_id();
        let decoder = Rc::new(Self {
            client: RefCell::new(Some(client.clone())),
            id,
            on_report,
        });
        client.register_page_decoder(&decoder);
        client.post(messages::CreatePageDecoder {
            decoder_id: id,
            codecs_parameter: format.codecs_parameter.into(),
            codec_configuration: format.codec_configuration.to_vec(),
            sample_rate: format.sample_rate,
            channel_count: format.channel_count,
        });
        Ok(decoder)
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn decode(&self, is_keyframe: bool, timestamp: Duration, duration: Duration, data: &[u8]) {
        if let Some(client) = self.client.borrow().as_ref() {
            client.post(messages::DecodeInPageDecoder {
                decoder_id: self.id,
                is_keyframe,
                timestamp,
                duration,
                data: data.to_vec(),
            });
        }
    }

    pub fn flush(&self, flush_id: u64) {
        if let Some(client) = self.client.borrow().as_ref() {
            client.post(messages::FlushPageDecoder {
                decoder_id: self.id,
                flush_id,
            });
        }
    }

    pub(crate) fn report(&self, report: PageDecoderReport) {
        let on_report = self.on_report.clone();
        on_report(report);
    }

    pub(crate) fn report_output(&self, report: PageDecoderReport) {
        self.report(report);
        // NB: The report may have closed the connection.
        if let Some(client) = self.client.borrow().as_ref() {
            client.post(messages::PageDecoderOutputTaken { decoder_id: self.id });
        }
    }

    pub(crate) fn connection_lost(&self) {
        self.client.borrow_mut().take();
        self.report(PageDecoderReport::Failed(media_server_gone_error()));
    }
}

impl Drop for RemotePageDecoder {
    fn drop(&mut self) {
        if let Some(client) = self.client.get_mut().take() {
            client.unregister_page_decoder(self.id);
            if client.is_open() {
                client.post(messages::DestroyPageDecoder { decoder_id: self.id });
            }
        }
    }
}
