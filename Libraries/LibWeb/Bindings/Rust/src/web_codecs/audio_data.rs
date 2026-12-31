/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! AudioData, https://w3c.github.io/webcodecs/#audiodata-interface

use core::cell::{Cell, RefCell};
use std::rc::Rc;

use ak::Utf16String;
use libjs_rust::api::{ArrayBuffer, Gc, MarkedVec, Trace, Vm};
use libmediaclient_rust::remote_page_decoder::DecodedSamples;

use super::buffers::{
    byte_length_of, check_transfer, copy_of, detach_transferred, dom_exception, type_error, with_bytes_to_write,
};
use super::sent::{self, Received, Sent};
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::structured_data::{
    Serializable, SerializationReader, SerializationWriter, TransferDataReader, TransferDataWriter, Transferable,
};
use crate::bindings::world::BrandedCallContext;
use crate::bindings::{Exception, WebIdlResult};
use crate::webidl::buffers::AllowSharedBufferSource;

// https://w3c.github.io/webcodecs/#dictdef-audiodatainit
pub(crate) struct AudioDataInit<'vm> {
    pub(crate) data: AllowSharedBufferSource,
    pub(crate) format: AudioSampleFormat,
    pub(crate) number_of_channels: u32,
    pub(crate) number_of_frames: u32,
    pub(crate) sample_rate: f32,
    pub(crate) timestamp: i64,
    pub(crate) transfer: MarkedVec<'vm, Gc<ArrayBuffer>>,
}

// https://w3c.github.io/webcodecs/#dictdef-audiodatacopytooptions
#[derive(Clone, Copy)]
pub(crate) struct AudioDataCopyToOptions {
    pub(crate) format: Option<AudioSampleFormat>,
    pub(crate) frame_count: Option<u32>,
    pub(crate) frame_offset: u32,
    pub(crate) plane_index: u32,
}

// https://w3c.github.io/webcodecs/#enumdef-audiosampleformat
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AudioSampleFormat {
    U8,
    S16,
    S32,
    F32,
    U8Planar,
    S16Planar,
    S32Planar,
    F32Planar,
}

impl AudioSampleFormat {
    const ALL: [Self; 8] = [
        Self::U8,
        Self::S16,
        Self::S32,
        Self::F32,
        Self::U8Planar,
        Self::S16Planar,
        Self::S32Planar,
        Self::F32Planar,
    ];

    fn is_planar(self) -> bool {
        matches!(
            self,
            Self::U8Planar | Self::S16Planar | Self::S32Planar | Self::F32Planar
        )
    }

    fn sample_bytes(self) -> usize {
        match self {
            Self::U8 | Self::U8Planar => 1,
            Self::S16 | Self::S16Planar => 2,
            Self::S32 | Self::S32Planar | Self::F32 | Self::F32Planar => 4,
        }
    }

    fn has_samples_of(self, other: Self) -> bool {
        self.interleaved() == other.interleaved()
    }

    fn interleaved(self) -> Self {
        match self {
            Self::U8 | Self::U8Planar => Self::U8,
            Self::S16 | Self::S16Planar => Self::S16,
            Self::S32 | Self::S32Planar => Self::S32,
            Self::F32 | Self::F32Planar => Self::F32,
        }
    }

    /// The sample in the bytes, between -1 and 1 but for a floating-point sample outside of that.
    // NB: A double holds each sample of every format exactly.
    fn read(self, bytes: &[u8]) -> f64 {
        match self.interleaved() {
            Self::U8 => (f64::from(bytes[0]) - 128.0) / 128.0,
            Self::S16 => f64::from(i16::from_ne_bytes([bytes[0], bytes[1]])) / 32768.0,
            Self::S32 => f64::from(i32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])) / 2_147_483_648.0,
            _ => f64::from(f32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        }
    }

    fn write(self, sample: f64, bytes: &mut [u8]) {
        // NB: A conversion to an integer clamps to its range.
        match self.interleaved() {
            Self::U8 => bytes[0] = (sample * 128.0 + 128.0).round() as u8,
            Self::S16 => bytes.copy_from_slice(&((sample * 32768.0).round() as i16).to_ne_bytes()),
            Self::S32 => bytes.copy_from_slice(&((sample * 2_147_483_648.0).round() as i32).to_ne_bytes()),
            _ => bytes.copy_from_slice(&(sample as f32).to_ne_bytes()),
        }
    }
}

/// The samples that AudioDatas share.
struct Samples {
    format: AudioSampleFormat,
    frame_count: u32,
    channel_count: u32,
    bytes: Box<[u8]>,
}

impl Samples {
    fn offset_of(&self, frame: usize, channel: usize) -> usize {
        let index = if self.format.is_planar() {
            channel * self.frame_count as usize + frame
        } else {
            frame * self.channel_count as usize + channel
        };
        index * self.format.sample_bytes()
    }
}

// https://w3c.github.io/webcodecs/#audiodata
#[derive(Trace)]
pub(crate) struct AudioData {
    // NB: Nothing once the data is [[Detached]].
    #[gc(untraced)]
    samples: RefCell<Option<Rc<Samples>>>,
    // [[Detached]]
    #[gc(untraced)]
    detached: Cell<bool>,
    // [[sample rate]]
    #[gc(untraced)]
    sample_rate: f32,
    // [[timestamp]]
    #[gc(untraced)]
    timestamp: i64,
}

impl Wrappable for AudioData {
    const OWNS_EXTERNAL_MEMORY: bool = true;
    const COUNTS_EXTERNAL_MEMORY_WHEN_ALLOCATED: bool = true;

    fn external_memory_size(&self) -> usize {
        self.samples.borrow().as_ref().map_or(0, |samples| samples.bytes.len())
    }
}

fn range_error(message: &str) -> Exception {
    Exception::RangeError(Utf16String::from_utf8(message))
}

impl AudioData {
    fn new(samples: Rc<Samples>, sample_rate: f32, timestamp: i64) -> Self {
        Self {
            samples: RefCell::new(Some(samples)),
            detached: Cell::new(false),
            sample_rate,
            timestamp,
        }
    }

    pub(super) fn create_from_decoder(vm: &Vm, samples: DecodedSamples, timestamp: i64) -> Ref<Self> {
        let sample_rate = samples.sample_rate as f32;
        let samples = Samples {
            format: AudioSampleFormat::F32Planar,
            frame_count: u32::try_from(samples.frame_count).expect("the samples of a report are few"),
            channel_count: samples.channel_count,
            bytes: samples.planar_samples,
        };
        allocate(vm, |_| Self::new(Rc::new(samples), sample_rate, timestamp))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-audiodata
    pub(crate) fn construct(cx: &BrandedCallContext<'_>, init: AudioDataInit<'_>) -> WebIdlResult<Self> {
        // 1. If init is not a valid AudioDataInit, throw a TypeError.
        // https://w3c.github.io/webcodecs/#valid-audiodatainit
        let total_size = (init.number_of_frames as usize)
            .checked_mul(init.number_of_channels as usize)
            .and_then(|sample_count| sample_count.checked_mul(init.format.sample_bytes()))
            .ok_or_else(|| type_error("The data is too large"))?;
        // NB: The sample rate is a number, as the bindings refuse any other.
        if init.sample_rate <= 0.0 || total_size == 0 {
            return Err(type_error(
                "The sample rate and the numbers of frames and channels must be greater than zero",
            ));
        }
        if byte_length_of(init.data) < total_size {
            return Err(type_error("The data is smaller than the frames"));
        }

        // 2. If init.transfer contains more than one reference to the same ArrayBuffer, then throw a DataCloneError
        //    DOMException.
        // 3. For each transferable in init.transfer: If [[Detached]] internal slot is true, then throw a DataCloneError
        //    DOMException.
        check_transfer(&init.transfer)?;

        // 4. Let frame be a new AudioData object, initialized as follows:
        //    [...] Let resource be a media resource containing a copy of data.
        let mut bytes = copy_of(init.data);
        bytes.truncate(total_size);
        let samples = Samples {
            format: init.format,
            frame_count: init.number_of_frames,
            channel_count: init.number_of_channels,
            bytes: bytes.into_boxed_slice(),
        };
        let data = Self::new(Rc::new(samples), init.sample_rate, init.timestamp);

        // 5. For each transferable in init.transfer: Perform DetachArrayBuffer on transferable
        detach_transferred(cx.vm(), &init.transfer)?;

        // 6. Return frame.
        Ok(data)
    }

    fn of_samples<R>(&self, value_if_closed: R, value: impl FnOnce(&Samples) -> R) -> R {
        self.samples
            .borrow()
            .as_ref()
            .map_or(value_if_closed, |samples| value(samples))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-format
    pub(crate) fn format(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<AudioSampleFormat>> {
        Ok(self.of_samples(None, |samples| Some(samples.format)))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-samplerate
    pub(crate) fn sample_rate(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<f32> {
        Ok(self.of_samples(0.0, |_| self.sample_rate))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-numberofframes
    pub(crate) fn number_of_frames(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.of_samples(0, |samples| samples.frame_count))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-numberofchannels
    pub(crate) fn number_of_channels(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.of_samples(0, |samples| samples.channel_count))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-duration
    pub(crate) fn duration(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u64> {
        // 1. Let microsecondsPerSecond be 1,000,000.
        // 2. Let durationInSeconds be the result of dividing [[number of frames]] by [[sample rate]].
        // 3. Return the product of durationInSeconds and microsecondsPerSecond.
        Ok(self.of_samples(0, |samples| {
            (f64::from(samples.frame_count) / f64::from(self.sample_rate) * 1_000_000.0) as u64
        }))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-timestamp
    pub(crate) fn timestamp(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<i64> {
        Ok(self.timestamp)
    }

    fn open_samples(&self) -> WebIdlResult<Rc<Samples>> {
        self.samples
            .borrow()
            .clone()
            .ok_or_else(|| dom_exception("InvalidStateError", "The audio data is closed"))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-allocationsize
    pub(crate) fn allocation_size(
        &self,
        _: &BrandedCallContext<'_>,
        options: AudioDataCopyToOptions,
    ) -> WebIdlResult<u32> {
        // 1. If [[Detached]] is true, throw an InvalidStateError DOMException.
        let samples = self.open_samples()?;

        // 2. Let copyElementCount be the result of running the Compute Copy Element Count algorithm with options.
        // 3. Let destFormat be the value of [[format]].
        // 4. If options.format exists, assign options.format to destFormat.
        let part = samples.part_to_copy(&options)?;

        // 5. Let bytesPerSample be the number of bytes per sample, as defined by the destFormat.
        // 6. Return the product of multiplying bytesPerSample by copyElementCount.
        u32::try_from(part.byte_count()).map_err(|_| range_error("The size does not fit"))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-copyto
    pub(crate) fn copy_to(
        &self,
        _: &BrandedCallContext<'_>,
        destination: AllowSharedBufferSource,
        options: AudioDataCopyToOptions,
    ) -> WebIdlResult<()> {
        // 1. If [[Detached]] is true, throw an InvalidStateError DOMException.
        let samples = self.open_samples()?;

        // 2. Let copyElementCount be the result of running the Compute Copy Element Count algorithm with options.
        // 3. Let destFormat be the value of [[format]].
        // 4. If options.format exists, assign options.format to destFormat.
        let part = samples.part_to_copy(&options)?;

        // 5. Let bytesPerSample be the number of bytes per sample, as defined by the destFormat.
        // 6. If the product of multiplying bytesPerSample by copyElementCount is greater than destination.byteLength,
        //    throw a RangeError.
        if part.byte_count() > byte_length_of(destination) {
            return Err(range_error("The destination is smaller than the samples"));
        }

        // 7. Let resource be the media resource referenced by [[resource reference]].
        // 8. Let planeFrames be the region of resource corresponding to options.planeIndex.
        // 9. Copy elements of planeFrames into destination, starting with the frame positioned at options.frameOffset
        //    and stopping after copyElementCount samples have been copied. If destFormat does not equal [[format]],
        //    convert elements to the destFormat AudioSampleFormat while making the copy.
        // SAFETY: Copying the samples neither runs script nor allocates a cell.
        unsafe { with_bytes_to_write(destination, |bytes| samples.copy_part(&part, bytes)) };
        Ok(())
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-clone
    pub(crate) fn clone(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<Ref<Self>> {
        // 1. If [[Detached]] is true, throw an InvalidStateError DOMException.
        let samples = self.open_samples()?;

        // 2. Return the result of running the Clone AudioData algorithm with this.
        Ok(allocate(cx.vm(), |_| {
            Self::new(samples, self.sample_rate, self.timestamp)
        }))
    }

    // https://w3c.github.io/webcodecs/#dom-audiodata-close
    pub(crate) fn close(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        self.close_now();
        Ok(())
    }

    /// https://w3c.github.io/webcodecs/#close-audiodata
    fn close_now(&self) {
        self.detached.set(true);
        self.samples.borrow_mut().take();
    }
}

/// The samples that a copy is of.
struct PartToCopy {
    format: AudioSampleFormat,
    first_frame: usize,
    frame_count: usize,
    first_channel: usize,
    channel_count: usize,
}

impl PartToCopy {
    fn byte_count(&self) -> usize {
        self.frame_count * self.channel_count * self.format.sample_bytes()
    }
}

impl Samples {
    /// https://w3c.github.io/webcodecs/#compute-copy-element-count
    fn part_to_copy(&self, options: &AudioDataCopyToOptions) -> WebIdlResult<PartToCopy> {
        // 1. Let destFormat be the value of [[format]].
        // 2. If options.format exists, assign options.format to destFormat.
        let format = options.format.unwrap_or(self.format);

        // 3. If destFormat describes an interleaved AudioSampleFormat and options.planeIndex is greater than 0, throw a
        //    RangeError.
        // 4. Otherwise, if destFormat describes a planar AudioSampleFormat and if options.planeIndex is greater or
        //    equal to [[number of channels]], throw a RangeError.
        let plane_count = if format.is_planar() { self.channel_count } else { 1 };
        if options.plane_index >= plane_count {
            return Err(range_error("There is no such plane"));
        }

        // 5. If [[format]] does not equal destFormat and the User Agent does not support the requested AudioSampleFormat
        //    conversion, throw a NotSupportedError DOMException.
        // 6. Let frameCount be the number of frames in the plane identified by options.planeIndex.
        // 7. If options.frameOffset is greater than or equal to frameCount, throw a RangeError.
        // 8. Let copyFrameCount be the difference of subtracting options.frameOffset from frameCount.
        let copy_frame_count = self
            .frame_count
            .checked_sub(options.frame_offset)
            .filter(|count| *count > 0)
            .ok_or_else(|| range_error("The offset is not inside the frames"))?;

        // 9. If options.frameCount exists:
        //    1. If options.frameCount is greater than copyFrameCount, throw a RangeError.
        //    2. Otherwise, assign options.frameCount to copyFrameCount.
        let frame_count = options.frame_count.unwrap_or(copy_frame_count);
        if frame_count > copy_frame_count {
            return Err(range_error("There are fewer frames"));
        }

        // 10. Let elementCount be copyFrameCount.
        // 11. If destFormat describes an interleaved AudioSampleFormat, mutliply elementCount by [[number of channels]].
        // 12. return elementCount.
        Ok(PartToCopy {
            format,
            first_frame: options.frame_offset as usize,
            frame_count: frame_count as usize,
            first_channel: options.plane_index as usize,
            channel_count: if format.is_planar() {
                1
            } else {
                self.channel_count as usize
            },
        })
    }

    fn copy_part(&self, part: &PartToCopy, destination: &mut [u8]) {
        let destination = &mut destination[..part.byte_count()];
        if part.format == self.format {
            let start = self.offset_of(part.first_frame, part.first_channel);
            destination.copy_from_slice(&self.bytes[start..start + destination.len()]);
            return;
        }
        let source_bytes = self.format.sample_bytes();
        let has_same_samples = part.format.has_samples_of(self.format);
        for (index, destination) in destination.chunks_exact_mut(part.format.sample_bytes()).enumerate() {
            let frame = part.first_frame + index / part.channel_count;
            let channel = part.first_channel + index % part.channel_count;
            let start = self.offset_of(frame, channel);
            let source = &self.bytes[start..start + source_bytes];
            if has_same_samples {
                destination.copy_from_slice(source);
            } else {
                part.format.write(self.format.read(source), destination);
            }
        }
    }
}

impl sent::Send for AudioData {
    fn send(&self) -> Option<Sent> {
        let samples = self.samples.borrow().clone()?;
        let mut sent = Sent::default();
        sent.one_of(&AudioSampleFormat::ALL, Some(samples.format));
        sent.u32(samples.frame_count);
        sent.u32(samples.channel_count);
        sent.u32(self.sample_rate.to_bits());
        sent.i64(self.timestamp);
        sent.rest(&samples.bytes);
        Some(sent)
    }

    fn receive(vm: &Vm, mut received: Received) -> Option<Ref<Self>> {
        let format = received.one_of(&AudioSampleFormat::ALL)??;
        let frame_count = received.u32()?;
        let channel_count = received.u32()?;
        let sample_rate = f32::from_bits(received.u32()?);
        let timestamp = received.i64()?;
        let bytes = received.rest();
        let byte_count = (frame_count as usize)
            .checked_mul(channel_count as usize)?
            .checked_mul(format.sample_bytes())?;
        if byte_count == 0 || bytes.len() != byte_count || !(sample_rate.is_finite() && sample_rate > 0.0) {
            return None;
        }
        let samples = Samples {
            format,
            frame_count,
            channel_count,
            bytes: bytes.into(),
        };
        Some(allocate(vm, |_| Self::new(Rc::new(samples), sample_rate, timestamp)))
    }
}

impl Serializable for AudioData {
    // https://w3c.github.io/webcodecs/#audiodata-transfer-serialization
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

impl Transferable for AudioData {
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
