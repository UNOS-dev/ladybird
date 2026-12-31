/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! A decoder that a page feeds coded chunks and takes decoded output from: the VideoDecoder or AudioDecoder of
//! https://w3c.github.io/webcodecs/. Each decodes on a thread of its own, in the order it is asked to.

use crate::connection_from_client::ClientConnection;
use crate::decoders::registry::{create_audio_decoder, create_video_decoder};
use crate::ipc_types::media_client::messages;
use ak::time::Duration;
use libaudio_rust::channel_map::ChannelMap;
use libaudio_rust::sample_specification::SampleSpecification;
use libcore_rust::anonymous_buffer::AnonymousBuffer;
use libipc_rust::wire::EndpointMessage;
use libmedia_rust::audio_block::AudioBlock;
use libmedia_rust::audio_decoder::AudioDecoder;
use libmedia_rust::codec_id::track_type_from_codec_id;
use libmedia_rust::codec_parameters::{ParsedCodec, coded_frame_describes_its_codec, parsed_codec_for_coded_frame};
use libmedia_rust::coded_frame::CodedFrame;
use libmedia_rust::color::color_metadata::ColorMetadata;
use libmedia_rust::decoder_error::{DecoderError, DecoderErrorCategory, DecoderErrorOr};
use libmedia_rust::decoder_selection::{AudioDecoderSelection, VideoDecoderSelection};
use libmedia_rust::frame_flags::{FrameFlags, has_flag};
use libmedia_rust::track_type::TrackType;
use libmedia_rust::video_decoder::{DecodeIntent, VideoDecoder};
use libmedia_rust::video_decoder_registry::VideoStreamTraits;
use libmedia_rust::video_frame::VideoFrame;
use libmedia_rust::video_frame_metadata::VideoFrameMetadata;
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

// The output a page has been sent and has not taken yet. The decoder waits once there is this much of it, so that a page
// that hands over a whole film at once does not have all its pictures in memory.
const MAXIMUM_UNTAKEN_OUTPUT: usize = 16;

// How long to wait for a decoder that is still busy with what it was given, in case it does not say when it is done.
const BUSY_DECODER_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

pub(crate) struct PageDecoderConfiguration {
    pub(crate) codec: ParsedCodec,
    pub(crate) codec_configuration: Vec<u8>,
    // Of the audio, where the page decodes audio.
    pub(crate) sample_rate: u32,
    pub(crate) channel_count: u8,
}

enum Command {
    Decode(CodedFrame),
    Flush(u64),
}

#[derive(Default)]
struct State {
    commands: VecDeque<Command>,
    untaken_output: usize,
    // Set where a decoder has finished a decode or has room again.
    decoder_woke: bool,
    stopped: bool,
}

struct Queue {
    decoder_id: u64,
    state: Mutex<State>,
    wake: Condvar,
    connection: Arc<ClientConnection>,
}

pub(crate) struct PageDecoder {
    queue: Arc<Queue>,
    configuration: Arc<PageDecoderConfiguration>,
}

impl PageDecoder {
    pub(crate) fn new(
        decoder_id: u64,
        configuration: PageDecoderConfiguration,
        connection: Arc<ClientConnection>,
    ) -> Self {
        let queue = Arc::new(Queue {
            decoder_id,
            state: Mutex::default(),
            wake: Condvar::new(),
            connection,
        });
        let configuration = Arc::new(configuration);
        let (worker, worker_configuration) = (queue.clone(), configuration.clone());
        if std::thread::Builder::new()
            .name("PageDecoder".into())
            .spawn(move || worker.run(&worker_configuration))
            .is_err()
        {
            queue.post(messages::PageDecoderFailed {
                decoder_id,
                error: DecoderError::with_description(DecoderErrorCategory::Memory, "Unable to start a decoder"),
            });
        }
        Self { queue, configuration }
    }

    pub(crate) fn decode(&self, is_keyframe: bool, timestamp: Duration, duration: Duration, data: Vec<u8>) {
        let flags = if is_keyframe {
            FrameFlags::Keyframe
        } else {
            FrameFlags::None
        };
        // Every chunk that a decoder can start at carries the configuration, as a flush makes the decoder start again.
        let configuration = is_keyframe.then(|| self.configuration.codec_configuration.clone().into_boxed_slice());
        let frame = CodedFrame::new(
            self.configuration.codec.codec_id(),
            timestamp,
            timestamp,
            duration,
            flags,
            data.into_boxed_slice(),
            configuration,
        );
        self.queue.push(Command::Decode(frame));
    }

    pub(crate) fn flush(&self, flush_id: u64) {
        self.queue.push(Command::Flush(flush_id));
    }

    pub(crate) fn output_taken(&self) {
        let mut state = self.queue.state.lock().unwrap();
        state.untaken_output = state.untaken_output.saturating_sub(1);
        drop(state);
        self.queue.wake.notify_one();
    }
}

impl Drop for PageDecoder {
    fn drop(&mut self) {
        self.queue.state.lock().unwrap().stopped = true;
        self.queue.wake.notify_one();
    }
}

// Why a decoder's thread ends.
enum Ending {
    Stopped,
    Failed(DecoderError),
}

impl From<DecoderError> for Ending {
    fn from(error: DecoderError) -> Self {
        Self::Failed(error)
    }
}

trait MediaDecoder {
    fn decode(&mut self, queue: &Arc<Queue>, frame: &CodedFrame) -> Result<(), Ending>;
    fn flush(&mut self, queue: &Arc<Queue>) -> Result<(), Ending>;
}

impl Queue {
    fn push(&self, command: Command) {
        self.state.lock().unwrap().commands.push_back(command);
        self.wake.notify_one();
    }

    fn post<M: EndpointMessage<Endpoint = crate::ipc_types::media_client::Endpoint>>(&self, message: M) {
        let _ = self.connection.post(message);
    }

    fn next_command(&self) -> Option<Command> {
        let mut state = self.state.lock().unwrap();
        loop {
            if state.stopped {
                return None;
            }
            if let Some(command) = state.commands.pop_front() {
                return Some(command);
            }
            state = self.wake.wait(state).unwrap();
        }
    }

    fn wait_for_room_for_output(&self) -> Result<(), Ending> {
        let mut state = self.state.lock().unwrap();
        while !state.stopped && state.untaken_output >= MAXIMUM_UNTAKEN_OUTPUT {
            state = self.wake.wait(state).unwrap();
        }
        if state.stopped {
            return Err(Ending::Stopped);
        }
        state.untaken_output = state.untaken_output.saturating_add(1);
        Ok(())
    }

    fn wake_decoder(&self) {
        self.state.lock().unwrap().decoder_woke = true;
        self.wake.notify_one();
    }

    fn wait_for_decoder(&self) -> Result<(), Ending> {
        let state = self.state.lock().unwrap();
        let (mut state, _) = self
            .wake
            .wait_timeout_while(state, BUSY_DECODER_WAIT, |state| !state.stopped && !state.decoder_woke)
            .unwrap();
        state.decoder_woke = false;
        if state.stopped { Err(Ending::Stopped) } else { Ok(()) }
    }

    fn run(self: Arc<Self>, configuration: &PageDecoderConfiguration) {
        let mut decoder: Box<dyn MediaDecoder> =
            if track_type_from_codec_id(configuration.codec.codec_id()) == TrackType::Audio {
                Box::new(PageAudioDecoder::new(configuration))
            } else {
                Box::new(PageVideoDecoder::new(configuration))
            };
        while let Some(command) = self.next_command() {
            let decoder_id = self.decoder_id;
            let result = match command {
                Command::Decode(frame) => {
                    self.post(messages::PageDecoderChunkTaken { decoder_id });
                    decoder.decode(&self, &frame)
                }
                Command::Flush(flush_id) => decoder
                    .flush(&self)
                    .map(|()| self.post(messages::PageDecoderFlushed { decoder_id, flush_id })),
            };
            match result {
                Ok(()) => {}
                Err(Ending::Stopped) => return,
                Err(Ending::Failed(error)) => {
                    self.post(messages::PageDecoderFailed { decoder_id, error });
                    return;
                }
            }
        }
    }
}

struct PageVideoDecoder {
    codec: ParsedCodec,
    decoder: Option<Box<dyn VideoDecoder>>,
    selection: VideoDecoderSelection,
    has_produced_output: bool,
}

impl PageVideoDecoder {
    fn new(configuration: &PageDecoderConfiguration) -> Self {
        Self {
            codec: configuration.codec,
            decoder: None,
            selection: VideoDecoderSelection::default(),
            has_produced_output: false,
        }
    }

    // Creates the first decoder for the stream that the frame starts, or the first after the current one.
    fn create_decoder(&mut self, queue: &Arc<Queue>, frame: &CodedFrame) -> DecoderErrorOr<()> {
        let codec = parsed_codec_for_coded_frame(frame, &self.codec);
        let configuration = frame.new_codec_configuration().unwrap_or_default();
        let created = create_video_decoder(&codec, configuration, self.selection, &VideoStreamTraits::default())?;
        let mut decoder = created.decoder;
        let woken = queue.clone();
        decoder.set_storage_freed_callback(Some(Box::new(move || woken.wake_decoder())));
        let woken = queue.clone();
        decoder.set_decode_completed_callback(Some(Box::new(move |_| woken.wake_decoder())));
        self.selection = created.selection;
        self.decoder = Some(decoder);
        Ok(())
    }

    // Sends what the decoder has ready, and what it is still working on. Returns whether its stream has ended.
    fn send_output(&mut self, queue: &Arc<Queue>) -> Result<bool, Ending> {
        let Some(decoder) = &mut self.decoder else {
            return Ok(true);
        };
        loop {
            match decoder.take_next_output(&ColorMetadata::default(), None) {
                Ok(frame) => {
                    queue.wait_for_room_for_output()?;
                    let planes = copy_planes(&frame)?;
                    let metadata = VideoFrameMetadata {
                        // Every plane is in the buffer.
                        attached_alpha_bit_depth: None,
                        alpha_type: frame.alpha_type_in_storage(),
                        ..VideoFrameMetadata::for_frame(&frame)
                    };
                    self.has_produced_output = true;
                    queue.post(messages::PageDecoderVideoFrameDecoded {
                        decoder_id: queue.decoder_id,
                        metadata,
                        planes,
                    });
                }
                Err(error) => match error.category() {
                    DecoderErrorCategory::EndOfStream => return Ok(true),
                    DecoderErrorCategory::NeedsMoreInput if !decoder.has_any_decode_in_progress() => return Ok(false),
                    DecoderErrorCategory::NeedsMoreInput | DecoderErrorCategory::TryAgain => {
                        queue.wait_for_decoder()?
                    }
                    _ => return Err(error.into()),
                },
            }
        }
    }
}

impl MediaDecoder for PageVideoDecoder {
    fn decode(&mut self, queue: &Arc<Queue>, frame: &CodedFrame) -> Result<(), Ending> {
        if self.decoder.is_none() {
            if !has_flag(frame.flags(), FrameFlags::Keyframe) || !coded_frame_describes_its_codec(frame) {
                return Err(DecoderError::corrupted("The first chunk is not one that decoding can start at").into());
            }
            self.create_decoder(queue, frame)?;
        }
        loop {
            let decoder = self.decoder.as_mut().expect("a decoder was created above");
            let result = decoder
                .receive_coded_data(frame, DecodeIntent::Output)
                .map_err(Ending::from)
                .and_then(|()| self.send_output(queue).map(|_| ()));
            match result {
                // A decoder that turns out not to decode the stream makes way for the next one.
                Err(Ending::Failed(error))
                    if error.category() == DecoderErrorCategory::NotImplemented
                        && !self.has_produced_output
                        && has_flag(frame.flags(), FrameFlags::Keyframe) =>
                {
                    self.create_decoder(queue, frame)?;
                }
                result => return result,
            }
        }
    }

    fn flush(&mut self, queue: &Arc<Queue>) -> Result<(), Ending> {
        if let Some(decoder) = &mut self.decoder {
            decoder.signal_end_of_stream();
        }
        while !self.send_output(queue)? {
            queue.wait_for_decoder()?;
        }
        if let Some(decoder) = &mut self.decoder {
            decoder.flush();
        }
        Ok(())
    }
}

// The frame's planes, laid out by frame_plane_layout(), in memory that no decoder writes to again.
fn copy_planes(frame: &VideoFrame) -> DecoderErrorOr<AnonymousBuffer> {
    let no_memory = || DecoderError::with_description(DecoderErrorCategory::Memory, "No memory for a decoded picture");
    // FIXME: Read back pictures that a hardware decoder left on the graphics card.
    let pixels = frame
        .storage()
        .pixel_buffer()
        .ok_or_else(DecoderError::not_implemented)?;
    let layout = frame.plane_layout_in_buffer().map_err(|_| no_memory())?;
    let source = pixels.map_read_only().map_err(|_| no_memory())?;
    if source.len() < layout.total_byte_count {
        return Err(DecoderError::corrupted("A decoded picture is smaller than it says"));
    }
    let copy = AnonymousBuffer::create(layout.total_byte_count).map_err(|_| no_memory())?;
    let destination = copy.map_read_write().map_err(|_| no_memory())?;
    // SAFETY: Both mappings are at least as long as the layout says, and they are of different memory.
    unsafe {
        std::ptr::copy_nonoverlapping(source.as_ptr(), destination.as_mut_ptr(), layout.total_byte_count);
    }
    drop(destination);
    Ok(copy)
}

struct PageAudioDecoder {
    codec: ParsedCodec,
    specification: SampleSpecification,
    decoder: Option<Box<dyn AudioDecoder>>,
    block: AudioBlock,
}

impl PageAudioDecoder {
    fn new(configuration: &PageDecoderConfiguration) -> Self {
        let channels = match configuration.channel_count {
            1 => ChannelMap::mono(),
            4 => ChannelMap::quadrophonic(),
            6 => ChannelMap::surround_5_1(),
            8 => ChannelMap::surround_7_1(),
            _ => ChannelMap::stereo(),
        };
        Self {
            codec: configuration.codec,
            specification: SampleSpecification::new(configuration.sample_rate, channels),
            decoder: None,
            block: AudioBlock::default(),
        }
    }

    // Returns whether the decoder's stream has ended.
    fn send_output(&mut self, queue: &Arc<Queue>) -> Result<bool, Ending> {
        let Some(decoder) = &mut self.decoder else {
            return Ok(true);
        };
        loop {
            self.block.clear();
            match decoder.write_next_block(&mut self.block) {
                Ok(()) if self.block.is_empty() || self.block.frame_count() == 0 => {}
                Ok(()) => {
                    queue.wait_for_room_for_output()?;
                    queue.post(messages::PageDecoderAudioDecoded {
                        decoder_id: queue.decoder_id,
                        timestamp: self.block.media_time_start(),
                        sample_rate: self.block.sample_rate(),
                        channel_count: u32::from(self.block.channel_count()),
                        frame_count: self.block.frame_count() as u64,
                        planar_samples: copy_samples(&self.block)?,
                    });
                }
                Err(error) => match error.category() {
                    DecoderErrorCategory::EndOfStream => return Ok(true),
                    DecoderErrorCategory::NeedsMoreInput => return Ok(false),
                    _ => return Err(error.into()),
                },
            }
        }
    }
}

impl MediaDecoder for PageAudioDecoder {
    fn decode(&mut self, queue: &Arc<Queue>, frame: &CodedFrame) -> Result<(), Ending> {
        if self.decoder.is_none() {
            let created = create_audio_decoder(
                &parsed_codec_for_coded_frame(frame, &self.codec),
                &self.specification,
                frame.new_codec_configuration().unwrap_or_default(),
                AudioDecoderSelection::default(),
            )?;
            self.decoder = Some(created.decoder);
        }
        let decoder = self.decoder.as_mut().expect("a decoder was created above");
        decoder.receive_coded_data(frame)?;
        self.send_output(queue).map(|_| ())
    }

    fn flush(&mut self, queue: &Arc<Queue>) -> Result<(), Ending> {
        if let Some(decoder) = &mut self.decoder {
            decoder.signal_end_of_stream();
        }
        self.send_output(queue)?;
        if let Some(decoder) = &mut self.decoder {
            decoder.flush();
        }
        Ok(())
    }
}

// The samples of each channel after those of the one before it.
fn copy_samples(block: &AudioBlock) -> DecoderErrorOr<AnonymousBuffer> {
    let no_memory = || DecoderError::with_description(DecoderErrorCategory::Memory, "No memory for decoded audio");
    let channel_byte_count = block
        .frame_count()
        .checked_mul(size_of::<f32>())
        .ok_or_else(no_memory)?;
    let byte_count = channel_byte_count
        .checked_mul(usize::from(block.channel_count()))
        .ok_or_else(no_memory)?;
    let buffer = AnonymousBuffer::create(byte_count).map_err(|_| no_memory())?;
    let mapping = buffer.map_read_write().map_err(|_| no_memory())?;
    let mut offset = 0usize;
    for channel in 0..usize::from(block.channel_count()) {
        let samples = block.channel_data(channel);
        // SAFETY: Any f32 is four bytes that can be read.
        let bytes = unsafe { std::slice::from_raw_parts(samples.as_ptr().cast::<u8>(), size_of_val(samples)) };
        mapping.copy_from(offset, bytes).map_err(|_| no_memory())?;
        offset = offset.saturating_add(channel_byte_count);
    }
    drop(mapping);
    Ok(buffer)
}
