/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! VideoDecoder, https://w3c.github.io/webcodecs/#videodecoder-interface

use core::cell::Cell;
use core::ffi::c_void;
use core::ptr::NonNull;

use ak::Utf16String;
use libjs_rust::api::{ArrayBuffer, ArrayBufferShared, Gc, Realm, ThrowCompletionOr, Trace, Value, Vm};
use libmedia_rust::track_type::TrackType;
use libmediaclient_rust::remote_page_decoder::PageDecoderReport;

use super::buffers::{codec_string, copy_of, is_detached, type_error};
use super::decoder::{self, Decoder, DecoderCore, Format, check_configuration_support};
use super::encoded_video_chunk::EncodedVideoChunk;
use super::media_resource::MediaResource;
use super::video_color_space::VideoColorSpaceInit;
use super::video_frame::{DecodedFrameDetails, Orientation, VideoFrame};
use crate::bindings::WebIdlResult;
use crate::bindings::callback::CallbackFunction;
#[cfg(web_idl_bindings)]
use crate::bindings::conversions::ToJs;
use crate::bindings::event_target::{CppEventTarget, GetTheParent};
use crate::bindings::interface::{Ref, Wrappable, allocate, with_temporary_execution_context_and_callbacks};
use crate::bindings::world::{BrandedCallContext, PromiseRoot, StoredPromise, with_call_context};
use crate::webidl::buffers::AllowSharedBufferSource;

// https://w3c.github.io/webcodecs/#dictdef-videodecoderinit
pub(crate) struct VideoDecoderInit {
    pub(crate) error: CallbackFunction,
    pub(crate) output: CallbackFunction,
}

// https://w3c.github.io/webcodecs/#dictdef-videodecodersupport
pub(crate) struct VideoDecoderSupport {
    pub(crate) config: Option<VideoDecoderConfig>,
    pub(crate) supported: Option<bool>,
}

impl VideoDecoderSupport {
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

// https://w3c.github.io/webcodecs/#dictdef-videodecoderconfig
#[derive(Clone)]
pub(crate) struct VideoDecoderConfig {
    pub(crate) codec: Utf16String,
    pub(crate) coded_height: Option<u32>,
    pub(crate) coded_width: Option<u32>,
    pub(crate) color_space: Option<VideoColorSpaceInit>,
    pub(crate) description: Option<AllowSharedBufferSource>,
    pub(crate) display_aspect_height: Option<u32>,
    pub(crate) display_aspect_width: Option<u32>,
    pub(crate) flip: bool,
    pub(crate) hardware_acceleration: HardwareAcceleration,
    pub(crate) optimize_for_latency: Option<bool>,
    pub(crate) rotation: f64,
}

// https://w3c.github.io/webcodecs/#enumdef-codecstate
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodecState {
    Unconfigured,
    Configured,
    Closed,
}

// https://w3c.github.io/webcodecs/#enumdef-hardwareacceleration
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum HardwareAcceleration {
    NoPreference,
    PreferHardware,
    PreferSoftware,
}

/// What the frames of a configuration are given that the decoder doesn't know.
#[derive(Clone, Copy, Default)]
struct ActiveConfiguration {
    color_space: Option<VideoColorSpaceInit>,
    orientation: Orientation,
    display_aspect: Option<(u32, u32)>,
}

// https://w3c.github.io/webcodecs/#videodecoder
#[derive(Trace)]
pub(crate) struct VideoDecoder {
    core: DecoderCore<Self>,
    this: Cell<Option<Ref<VideoDecoder>>>,
    // [[active decoder config]]
    // FIXME: The frames that a decoder still outputs after configure() should be given what its own configuration says.
    #[gc(untraced)]
    active_configuration: Cell<ActiveConfiguration>,
}

impl Wrappable for VideoDecoder {
    fn relevant_realm(&self) -> Option<Gc<Realm>> {
        Some(self.core.realm())
    }

    fn cpp_parent(&self) -> Option<NonNull<c_void>> {
        self.core.event_target().as_cpp_parent()
    }
}

impl GetTheParent for VideoDecoder {
    fn get_the_parent(&self) -> Option<CppEventTarget> {
        None
    }
}

impl Decoder for VideoDecoder {
    const TRACK_TYPE: TrackType = TrackType::Video;

    fn core(&self) -> &DecoderCore<Self> {
        &self.core
    }

    // https://w3c.github.io/webcodecs/#output-videoframes
    fn output(&self, vm: &Vm, report: PageDecoderReport, durations: &mut dyn FnMut(i64) -> Option<u64>) {
        let PageDecoderReport::Picture(picture) = report else {
            return;
        };
        let timestamp = picture.metadata.timestamp.to_microseconds();
        let duration = durations(timestamp);
        let configuration = self.active_configuration.get();
        let Some(mut resource) = MediaResource::of_decoded_picture(picture) else {
            return;
        };
        if let Some(color_space) = configuration.color_space {
            resource.color_space = color_space;
        }
        let frame = VideoFrame::create_from_decoder(
            vm,
            resource,
            &DecodedFrameDetails {
                timestamp,
                duration,
                orientation: configuration.orientation,
                display_aspect: configuration.display_aspect,
            },
        );
        self.core.output_callback().invoke_and_report(vm, (), (frame,));
    }
}

/// https://w3c.github.io/webcodecs/#valid-videodecoderconfig
fn is_valid(config: &VideoDecoderConfig) -> bool {
    let is_valid_size = |width: Option<u32>, height: Option<u32>| match (width, height) {
        (None, None) => true,
        (Some(width), Some(height)) => width > 0 && height > 0,
        _ => false,
    };

    // 1. If codec is empty after stripping leading and trailing ASCII whitespace, return false.
    !codec_string(&config.codec).trim().is_empty()
        // 2. If one of codedWidth or codedHeight is provided but the other isn’t, return false.
        // 3. If codedWidth = 0 or codedHeight = 0, return false.
        && is_valid_size(config.coded_width, config.coded_height)
        // 4. If one of displayAspectWidth or displayAspectHeight is provided but the other isn’t, return false.
        // 5. If displayAspectWidth = 0 or displayAspectHeight = 0, return false.
        && is_valid_size(config.display_aspect_width, config.display_aspect_height)
        // 6. If description is [[detached]], return false.
        && !config.description.is_some_and(is_detached)
    // 7. Return true.
}

impl VideoDecoder {
    fn this(&self) -> Ref<Self> {
        self.this.get().expect("a decoder knows itself once created")
    }

    // https://w3c.github.io/webcodecs/#dom-videodecoder-videodecoder
    pub(crate) fn construct(cx: &BrandedCallContext<'_>, init: VideoDecoderInit) -> WebIdlResult<Ref<Self>> {
        let realm = cx.realm();
        let decoder = allocate(cx.vm(), |_| Self {
            core: DecoderCore::new(realm, init.output, init.error),
            this: Cell::new(None),
            active_configuration: Cell::new(ActiveConfiguration::default()),
        });
        decoder.this.set(Some(decoder));
        decoder.core.event_target().set_owner(decoder);
        Ok(decoder)
    }

    // https://w3c.github.io/webcodecs/#dom-videodecoder-state
    pub(crate) fn state(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<CodecState> {
        Ok(self.core.state())
    }

    // https://w3c.github.io/webcodecs/#dom-videodecoder-decodequeuesize
    pub(crate) fn decode_queue_size(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.core.decode_queue_size())
    }

    // https://w3c.github.io/webcodecs/#dom-videodecoder-configure
    pub(crate) fn configure(&self, cx: &BrandedCallContext<'_>, config: VideoDecoderConfig) -> WebIdlResult<()> {
        // 1. If config is not a valid VideoDecoderConfig, throw a TypeError.
        if !is_valid(&config) {
            return Err(type_error("The configuration is not valid"));
        }
        let format = Format {
            codec: codec_string(&config.codec),
            codec_configuration: config.description.map(copy_of).unwrap_or_default(),
            sample_rate: 0,
            channel_count: 0,
        };
        decoder::configure(cx.vm(), self.this(), &format)?;
        self.active_configuration.set(ActiveConfiguration {
            color_space: config.color_space,
            orientation: Orientation::new(config.rotation, config.flip),
            display_aspect: config.display_aspect_width.zip(config.display_aspect_height),
        });
        Ok(())
    }

    // https://w3c.github.io/webcodecs/#dom-videodecoder-decode
    pub(crate) fn decode(&self, _: &BrandedCallContext<'_>, chunk: Ref<EncodedVideoChunk>) -> WebIdlResult<()> {
        decoder::decode(self.this(), chunk.chunk(), chunk.is_key())
    }

    // https://w3c.github.io/webcodecs/#dom-videodecoder-flush
    pub(crate) fn flush(&self, cx: &BrandedCallContext<'_>, promise: StoredPromise) -> WebIdlResult<()> {
        decoder::flush(cx.vm(), self.this(), promise)
    }

    // https://w3c.github.io/webcodecs/#dom-videodecoder-reset
    pub(crate) fn reset(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        decoder::reset(cx.vm(), self.this())
    }

    // https://w3c.github.io/webcodecs/#dom-videodecoder-close
    pub(crate) fn close(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        decoder::close(cx.vm(), self.this())
    }

    // https://w3c.github.io/webcodecs/#dom-videodecoder-isconfigsupported
    pub(crate) fn is_config_supported(
        _: &BrandedCallContext<'_>,
        promise: StoredPromise,
        config: VideoDecoderConfig,
    ) -> WebIdlResult<()> {
        // 1. If config is not a valid VideoDecoderConfig, return a promise rejected with TypeError.
        if !is_valid(&config) {
            return Err(type_error("The configuration is not valid"));
        }

        // 2. Let checkSupportQueue be the result of starting a new parallel queue.
        // 3. Let p be a new Promise.
        // 4. Enqueue the following steps to checkSupportQueue:
        //    1. Let supported be the result of running the Check Configuration Support algorithm with config.
        //    2. Queue a task to run the following steps:
        //       1. Let decoderSupport be a newly constructed VideoDecoderSupport, initialized as follows:
        //          1. Set config to the result of running the Clone Configuration algorithm with config.
        //          2. Set supported to supported.
        //       2. Resolve p with decoderSupport.
        // 5. Return p.
        let promise = PromiseRoot::new(promise);
        let codec = codec_string(&config.codec);
        let description = config.description.map(copy_of);
        let config = VideoDecoderConfig {
            description: None,
            ..config
        };
        check_configuration_support(&codec, TrackType::Video, move |supported| {
            resolve_with(&promise, |cx| {
                let description = description.map(|bytes| buffer_of(cx, &bytes));
                VideoDecoderSupport {
                    config: Some(VideoDecoderConfig { description, ..config }),
                    supported: Some(supported),
                }
                .into_js(cx)
            });
        });
        Ok(())
    }
}

/// A new ArrayBuffer of the bytes, for the description of a configuration that is given to script.
pub(super) fn buffer_of(cx: &BrandedCallContext<'_>, bytes: &[u8]) -> AllowSharedBufferSource {
    AllowSharedBufferSource::ArrayBuffer(ArrayBuffer::create_from_bytes(
        cx.vm(),
        cx.realm(),
        bytes,
        ArrayBufferShared::No,
    ))
}

/// Resolves the promise with the value that the function makes in its realm.
pub(super) fn resolve_with(
    promise: &PromiseRoot,
    value: impl FnOnce(&BrandedCallContext<'_>) -> ThrowCompletionOr<Value>,
) {
    let vm = Vm::of_this_thread();
    let promise = promise.promise();
    let realm = promise.realm();
    with_temporary_execution_context_and_callbacks(realm, || match with_call_context(vm, realm, |cx| value(cx)) {
        Ok(value) => promise.resolve(vm, value),
        Err(throw) => promise.reject(vm, throw.value()),
    });
}
