/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! AudioDecoder, https://w3c.github.io/webcodecs/#audiodecoder-interface

use core::cell::Cell;
use core::ffi::c_void;
use core::ptr::NonNull;

use ak::Utf16String;
use libjs_rust::api::{Gc, Realm, ThrowCompletionOr, Trace, Value, Vm};
use libmedia_rust::track_type::TrackType;
use libmediaclient_rust::remote_page_decoder::PageDecoderReport;

use super::audio_data::AudioData;
use super::buffers::{codec_string, copy_of, is_detached, type_error};
use super::decoder::{self, Decoder, DecoderCore, Format, check_configuration_support};
use super::encoded_audio_chunk::EncodedAudioChunk;
use super::video_decoder::{CodecState, buffer_of, resolve_with};
use crate::bindings::WebIdlResult;
use crate::bindings::callback::CallbackFunction;
#[cfg(web_idl_bindings)]
use crate::bindings::conversions::ToJs;
use crate::bindings::event_target::{CppEventTarget, GetTheParent};
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::{BrandedCallContext, PromiseRoot, StoredPromise};
use crate::webidl::buffers::AllowSharedBufferSource;

// https://w3c.github.io/webcodecs/#dictdef-audiodecoderinit
pub(crate) struct AudioDecoderInit {
    pub(crate) error: CallbackFunction,
    pub(crate) output: CallbackFunction,
}

// https://w3c.github.io/webcodecs/#dictdef-audiodecodersupport
pub(crate) struct AudioDecoderSupport {
    pub(crate) config: Option<AudioDecoderConfig>,
    pub(crate) supported: Option<bool>,
}

impl AudioDecoderSupport {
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

// https://w3c.github.io/webcodecs/#dictdef-audiodecoderconfig
#[derive(Clone)]
pub(crate) struct AudioDecoderConfig {
    pub(crate) codec: Utf16String,
    pub(crate) description: Option<AllowSharedBufferSource>,
    pub(crate) number_of_channels: u32,
    pub(crate) sample_rate: u32,
}

// https://w3c.github.io/webcodecs/#audiodecoder
#[derive(Trace)]
pub(crate) struct AudioDecoder {
    core: DecoderCore<Self>,
    this: Cell<Option<Ref<AudioDecoder>>>,
}

impl Wrappable for AudioDecoder {
    fn relevant_realm(&self) -> Option<Gc<Realm>> {
        Some(self.core.realm())
    }

    fn cpp_parent(&self) -> Option<NonNull<c_void>> {
        self.core.event_target().as_cpp_parent()
    }
}

impl GetTheParent for AudioDecoder {
    fn get_the_parent(&self) -> Option<CppEventTarget> {
        None
    }
}

impl Decoder for AudioDecoder {
    const TRACK_TYPE: TrackType = TrackType::Audio;

    fn core(&self) -> &DecoderCore<Self> {
        &self.core
    }

    // https://w3c.github.io/webcodecs/#output-audiodata
    fn output(&self, vm: &Vm, report: PageDecoderReport, durations: &mut dyn FnMut(i64) -> Option<u64>) {
        let PageDecoderReport::Samples(samples) = report else {
            return;
        };
        let timestamp = samples.timestamp.to_microseconds();
        durations(timestamp);
        let data = AudioData::create_from_decoder(vm, samples, timestamp);
        self.core.output_callback().invoke_and_report(vm, (), (data,));
    }
}

/// https://w3c.github.io/webcodecs/#valid-audiodecoderconfig
fn is_valid(config: &AudioDecoderConfig) -> bool {
    // 1. If codec is empty after stripping leading and trailing ASCII whitespace, return false.
    !codec_string(&config.codec).trim().is_empty()
        // 2. If description is [[detached]], return false.
        && !config.description.is_some_and(is_detached)
        // AD-HOC: No audio has no channels or a sample rate of zero, which other browsers refuse too.
        && config.sample_rate > 0
        && config.number_of_channels > 0
    // 3. Return true.
}

impl AudioDecoder {
    fn this(&self) -> Ref<Self> {
        self.this.get().expect("a decoder knows itself once created")
    }

    // https://w3c.github.io/webcodecs/#dom-audiodecoder-audiodecoder
    pub(crate) fn construct(cx: &BrandedCallContext<'_>, init: AudioDecoderInit) -> WebIdlResult<Ref<Self>> {
        let realm = cx.realm();
        let decoder = allocate(cx.vm(), |_| Self {
            core: DecoderCore::new(realm, init.output, init.error),
            this: Cell::new(None),
        });
        decoder.this.set(Some(decoder));
        decoder.core.event_target().set_owner(decoder);
        Ok(decoder)
    }

    // https://w3c.github.io/webcodecs/#dom-audiodecoder-state
    pub(crate) fn state(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<CodecState> {
        Ok(self.core.state())
    }

    // https://w3c.github.io/webcodecs/#dom-audiodecoder-decodequeuesize
    pub(crate) fn decode_queue_size(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.core.decode_queue_size())
    }

    // https://w3c.github.io/webcodecs/#dom-audiodecoder-configure
    pub(crate) fn configure(&self, cx: &BrandedCallContext<'_>, config: AudioDecoderConfig) -> WebIdlResult<()> {
        // 1. If config is not a valid AudioDecoderConfig, throw a TypeError.
        if !is_valid(&config) {
            return Err(type_error("The configuration is not valid"));
        }
        let format = Format {
            codec: codec_string(&config.codec),
            codec_configuration: config.description.map(copy_of).unwrap_or_default(),
            sample_rate: config.sample_rate,
            // NB: The decoder refuses more channels than it knows the places of.
            channel_count: u8::try_from(config.number_of_channels).unwrap_or(u8::MAX),
        };
        decoder::configure(cx.vm(), self.this(), &format)
    }

    // https://w3c.github.io/webcodecs/#dom-audiodecoder-decode
    pub(crate) fn decode(&self, _: &BrandedCallContext<'_>, chunk: Ref<EncodedAudioChunk>) -> WebIdlResult<()> {
        decoder::decode(self.this(), chunk.chunk(), chunk.is_key())
    }

    // https://w3c.github.io/webcodecs/#dom-audiodecoder-flush
    pub(crate) fn flush(&self, cx: &BrandedCallContext<'_>, promise: StoredPromise) -> WebIdlResult<()> {
        decoder::flush(cx.vm(), self.this(), promise)
    }

    // https://w3c.github.io/webcodecs/#dom-audiodecoder-reset
    pub(crate) fn reset(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        decoder::reset(cx.vm(), self.this())
    }

    // https://w3c.github.io/webcodecs/#dom-audiodecoder-close
    pub(crate) fn close(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        decoder::close(cx.vm(), self.this())
    }

    // https://w3c.github.io/webcodecs/#dom-audiodecoder-isconfigsupported
    pub(crate) fn is_config_supported(
        _: &BrandedCallContext<'_>,
        promise: StoredPromise,
        config: AudioDecoderConfig,
    ) -> WebIdlResult<()> {
        // 1. If config is not a valid AudioDecoderConfig, return a promise rejected with TypeError.
        if !is_valid(&config) {
            return Err(type_error("The configuration is not valid"));
        }

        // 2. [...] Resolve p with an AudioDecoderSupport of a clone of config and whether it is supported.
        let promise = PromiseRoot::new(promise);
        let codec = codec_string(&config.codec);
        let description = config.description.map(copy_of);
        let config = AudioDecoderConfig {
            description: None,
            ..config
        };
        check_configuration_support(&codec, TrackType::Audio, move |supported| {
            resolve_with(&promise, |cx| {
                let description = description.map(|bytes| buffer_of(cx, &bytes));
                AudioDecoderSupport {
                    config: Some(AudioDecoderConfig { description, ..config }),
                    supported: Some(supported),
                }
                .into_js(cx)
            });
        });
        Ok(())
    }
}
