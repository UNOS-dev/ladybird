/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! What a VideoDecoder and an AudioDecoder have in common: all but their configurations and what they output.
//!
//! The decoders themselves run in the MediaServer, each in a thread of its own, which stands for the codec work queue.
//! The connection to it keeps messages in order, so it stands for the control message queue.

use core::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use ak::Utf16String;
use ak::time::Duration;
use libjs_rust::api::{CellRoot, EmbedderCell, Gc, GcRefCell, GcWeak, Realm, Trace, Value, Vm};
use libmedia_rust::codec_id::track_type_from_codec_id;
use libmedia_rust::codec_parameters::parse_codec_parameters_string;
use libmedia_rust::decoder_error::{DecoderError, DecoderErrorCategory};
use libmedia_rust::track_type::TrackType;
use libmediaclient_rust::client::Client;
use libmediaclient_rust::remote_page_decoder::{PageDecoderFormat, PageDecoderReport, RemotePageDecoder};

use super::buffers::dom_exception;
use super::encoded_chunk::EncodedChunk;
use super::video_decoder::CodecState;
use crate::bindings::callback::CallbackFunction;
use crate::bindings::event_target::{CppEventTarget, GetTheParent};
use crate::bindings::interface::{Ref, Wrapped, with_temporary_execution_context_and_callbacks};
use crate::bindings::promise::{TaskSource, queue_a_global_task};
use crate::bindings::world::{PromiseRoot, StoredPromise};
use crate::bindings::{Exception, WebIdlResult};
use crate::dom::event::Event;
use crate::webidl::dom_exception;

/// An interface whose objects decode.
pub(super) trait Decoder: GetTheParent + Sized + 'static {
    const TRACK_TYPE: TrackType;

    fn core(&self) -> &DecoderCore<Self>;

    /// Gives the output of a report to script, with the duration of the chunk that it is of.
    fn output(&self, vm: &Vm, report: PageDecoderReport, durations: &mut dyn FnMut(i64) -> Option<u64>);
}

/// How to decode what a configuration describes.
pub(super) struct Format {
    pub(super) codec: String,
    // Of the description, or empty without one.
    pub(super) codec_configuration: Vec<u8>,
    // Zero for video.
    pub(super) sample_rate: u32,
    pub(super) channel_count: u8,
}

#[derive(Trace)]
struct PendingFlush {
    #[gc(untraced)]
    id: u64,
    promise: StoredPromise,
}

/// A decoder of one configuration, with the reports of it that must wait for a decoder of an earlier one to finish.
struct Stage {
    decoder: Rc<RemotePageDecoder>,
    waiting_reports: VecDeque<PageDecoderReport>,
}

#[derive(Trace)]
pub(super) struct DecoderCore<D: Trace + 'static> {
    event_target: CppEventTarget,
    realm: Gc<Realm>,
    // [[output callback]]
    output_callback: CallbackFunction,
    // [[error callback]]
    error_callback: CallbackFunction,
    // [[state]]
    #[gc(untraced)]
    state: Cell<CodecState>,
    // [[decodeQueueSize]]
    #[gc(untraced)]
    decode_queue_size: Cell<u32>,
    // [[dequeue event scheduled]]
    #[gc(untraced)]
    dequeue_event_scheduled: Cell<bool>,
    // [[key chunk required]]
    #[gc(untraced)]
    key_chunk_required: Cell<bool>,
    // [[pending flush promises]]
    pending_flushes: GcRefCell<Vec<PendingFlush>>,
    #[gc(untraced)]
    next_flush_id: Cell<u64>,
    /// [[codec implementation]], after those of earlier configurations that still have work.
    #[gc(untraced)]
    stages: RefCell<VecDeque<Stage>>,
    /// The durations of the chunks by their timestamps, until there is an output with the timestamp.
    #[gc(untraced)]
    durations: RefCell<HashMap<i64, VecDeque<Option<u64>>>>,
    /// Keeps the object alive while it has work that script can notice.
    #[gc(untraced)]
    alive_for_work: RefCell<Option<CellRoot<EmbedderCell<Wrapped<D>>>>>,
}

/// The flush that finishes a decoder after a newer configuration replaced it.
const FINISHING_FLUSH_ID: u64 = 0;

impl<D: Trace + 'static> DecoderCore<D> {
    pub(super) fn new(realm: Gc<Realm>, output_callback: CallbackFunction, error_callback: CallbackFunction) -> Self {
        Self {
            event_target: CppEventTarget::new(),
            realm,
            output_callback,
            error_callback,
            state: Cell::new(CodecState::Unconfigured),
            decode_queue_size: Cell::new(0),
            dequeue_event_scheduled: Cell::new(false),
            key_chunk_required: Cell::new(true),
            pending_flushes: GcRefCell::new(Vec::new()),
            next_flush_id: Cell::new(FINISHING_FLUSH_ID + 1),
            stages: RefCell::new(VecDeque::new()),
            durations: RefCell::new(HashMap::new()),
            alive_for_work: RefCell::new(None),
        }
    }

    pub(super) fn event_target(&self) -> &CppEventTarget {
        &self.event_target
    }

    pub(super) fn realm(&self) -> Gc<Realm> {
        self.realm
    }

    pub(super) fn output_callback(&self) -> &CallbackFunction {
        &self.output_callback
    }

    pub(super) fn state(&self) -> CodecState {
        self.state.get()
    }

    pub(super) fn decode_queue_size(&self) -> u32 {
        self.decode_queue_size.get()
    }

    fn check_is_not_closed(&self) -> WebIdlResult<()> {
        if self.state.get() == CodecState::Closed {
            return Err(dom_exception("InvalidStateError", "The decoder is closed"));
        }
        Ok(())
    }

    fn check_is_configured(&self) -> WebIdlResult<()> {
        if self.state.get() != CodecState::Configured {
            return Err(dom_exception("InvalidStateError", "The decoder is not configured"));
        }
        Ok(())
    }
}

/// https://w3c.github.io/webcodecs/#dom-videodecoder-configure, but for whether the configuration is valid.
pub(super) fn configure<D: Decoder>(vm: &Vm, decoder: Ref<D>, format: &Format) -> WebIdlResult<()> {
    let core = decoder.core();

    // 2. If [[state]] is “closed”, throw an InvalidStateError.
    core.check_is_not_closed()?;

    // 3. Set [[state]] to "configured".
    core.state.set(CodecState::Configured);

    // 4. Set [[key chunk required]] to true.
    core.key_chunk_required.set(true);

    // 5. Queue a control message to configure the decoder with config.
    // NB: The decoder of the previous configuration outputs what it still has before this one outputs anything.
    if let Some(stage) = core.stages.borrow().back() {
        stage.decoder.flush(FINISHING_FLUSH_ID);
    }

    // [...] If supported is false, [...] run the Close VideoDecoder algorithm with NotSupportedError.
    if track_type_of_codec(&format.codec) != Some(D::TRACK_TYPE) {
        close_with_error_in_a_task(vm, decoder, "NotSupportedError", "The codec is not supported");
        return Ok(());
    }
    let weak_decoder = GcWeak::new(vm.heap(), decoder);
    let id = Rc::new(Cell::new(None));
    let id_of_report = Rc::clone(&id);
    let remote_decoder = RemotePageDecoder::create(
        &PageDecoderFormat {
            codecs_parameter: &format.codec,
            codec_configuration: &format.codec_configuration,
            sample_rate: format.sample_rate,
            channel_count: format.channel_count,
        },
        Rc::new(move |report| {
            if let (Some(decoder), Some(id)) = (weak_decoder.get(), id_of_report.get()) {
                take_report(Vm::of_this_thread(), decoder, id, report);
            }
        }),
    );
    match remote_decoder {
        Ok(remote_decoder) => {
            id.set(Some(remote_decoder.id()));
            core.stages.borrow_mut().push_back(Stage {
                decoder: remote_decoder,
                waiting_reports: VecDeque::new(),
            });
        }
        Err(message) => close_with_error_in_a_task(vm, decoder, "OperationError", &message),
    }
    Ok(())
}

/// https://w3c.github.io/webcodecs/#dom-videodecoder-decode
pub(super) fn decode<D: Decoder>(decoder: Ref<D>, chunk: &EncodedChunk, is_key: bool) -> WebIdlResult<()> {
    let core = decoder.core();

    // 1. If [[state]] is not "configured", throw an InvalidStateError.
    core.check_is_configured()?;

    // 2. If [[key chunk required]] is true:
    if core.key_chunk_required.get() {
        // 1. If chunk.[[type]] is not key, throw a DataError.
        if !is_key {
            return Err(dom_exception(
                "DataError",
                "The first chunk after configure() or flush() must be a key chunk",
            ));
        }
        // FIXME: 2. Implementers SHOULD inspect the chunk’s [[internal data]] to verify that it is truly a key chunk. If
        //           a mismatch is detected, throw a DataError.
        // 3. Otherwise, assign false to [[key chunk required]].
        core.key_chunk_required.set(false);
    }

    // 3. Increment [[decodeQueueSize]].
    core.decode_queue_size.set(core.decode_queue_size.get() + 1);

    // 4. Queue a control message to decode the chunk.
    core.durations
        .borrow_mut()
        .entry(chunk.timestamp)
        .or_default()
        .push_back(chunk.duration);
    // NB: A decoder that could not be made closes this in a task, after which nothing waits for the chunk.
    if let Some(stage) = core.stages.borrow().back() {
        stage.decoder.decode(
            is_key,
            Duration::from_microseconds(chunk.timestamp),
            Duration::from_microseconds(
                chunk
                    .duration
                    .and_then(|duration| i64::try_from(duration).ok())
                    .unwrap_or(0),
            ),
            &chunk.data,
        );
    }
    update_whether_kept_alive(decoder);
    Ok(())
}

/// https://w3c.github.io/webcodecs/#dom-videodecoder-flush
pub(super) fn flush<D: Decoder>(vm: &Vm, decoder: Ref<D>, promise: StoredPromise) -> WebIdlResult<()> {
    let core = decoder.core();

    // 1. If [[state]] is not "configured", return a promise rejected with InvalidStateError DOMException.
    core.check_is_configured()?;

    // 2. Set [[key chunk required]] to true.
    core.key_chunk_required.set(true);

    // 3. Let promise be a new Promise.
    // 4. Append promise to [[pending flush promises]].
    let id = core.next_flush_id.get();
    core.next_flush_id.set(id + 1);
    core.pending_flushes.borrow_mut(vm).push(PendingFlush { id, promise });

    // 5. Queue a control message to flush the codec with promise.
    if let Some(stage) = core.stages.borrow().back() {
        stage.decoder.flush(id);
    }
    update_whether_kept_alive(decoder);

    // 7. Return promise.
    Ok(())
}

/// https://w3c.github.io/webcodecs/#dom-videodecoder-reset
pub(super) fn reset<D: Decoder>(vm: &Vm, decoder: Ref<D>) -> WebIdlResult<()> {
    reset_with_exception(vm, decoder, "AbortError", "The decoder was reset")
}

/// https://w3c.github.io/webcodecs/#dom-videodecoder-close
pub(super) fn close<D: Decoder>(vm: &Vm, decoder: Ref<D>) -> WebIdlResult<()> {
    reset_with_exception(vm, decoder, "AbortError", "The decoder was closed")?;
    decoder.core().state.set(CodecState::Closed);
    Ok(())
}

/// https://w3c.github.io/webcodecs/#reset-videodecoder
fn reset_with_exception<D: Decoder>(vm: &Vm, decoder: Ref<D>, name: &'static str, message: &str) -> WebIdlResult<()> {
    let core = decoder.core();

    // 1. If [[state]] is "closed", throw an InvalidStateError.
    core.check_is_not_closed()?;

    // 2. Set [[state]] to "unconfigured".
    core.state.set(CodecState::Unconfigured);

    // 3. Signal [[codec implementation]] to cease producing output for the previous configuration.
    // 4. Remove all control messages from the [[control message queue]].
    // NB: Dropping the last reference to a decoder ends it, which must not happen while its list is borrowed.
    let stages = core.stages.take();
    drop(stages);
    core.durations.borrow_mut().clear();

    // 5. If [[decodeQueueSize]] is greater than zero:
    if core.decode_queue_size.get() > 0 {
        // 1. Set [[decodeQueueSize]] to zero.
        core.decode_queue_size.set(0);
        // 2. Run the Schedule Dequeue Event algorithm.
        schedule_dequeue_event(vm, decoder);
    }

    // 6. For each promise in [[pending flush promises]]:
    //    1. Reject promise with exception.
    //    2. Remove promise from [[pending flush promises]].
    loop {
        let Some(flush) = core.pending_flushes.borrow_mut(vm).pop() else {
            break;
        };
        let promise = PromiseRoot::new(flush.promise);
        promise
            .promise()
            .reject_with_exception(vm, Exception::Dom(name, Utf16String::from_utf8(message)));
    }
    update_whether_kept_alive(decoder);
    Ok(())
}

/// https://w3c.github.io/webcodecs/#close-videodecoder, with an exception that is not an AbortError
fn close_with_error<D: Decoder>(vm: &Vm, decoder: Ref<D>, name: &'static str, message: &str) {
    let core = decoder.core();

    // 1. Run the Reset VideoDecoder algorithm with exception.
    if reset_with_exception(vm, decoder, name, message).is_err() {
        return;
    }

    // 2. Set [[state]] to "closed".
    core.state.set(CodecState::Closed);

    // 3. Clear [[codec implementation]] and release associated system resources.
    // 4. If exception is not an AbortError DOMException, invoke the [[error callback]] with exception.
    let exception = dom_exception::create(
        core.realm,
        Utf16String::from_utf8(name),
        Utf16String::from_utf8(message),
    );
    core.error_callback
        .invoke_and_report(vm, (), (Value::from_object(exception),));
}

#[derive(Trace)]
struct ErrorToCloseWith<D: Trace + 'static> {
    decoder: Ref<D>,
    #[gc(untraced)]
    name: &'static str,
    #[gc(untraced)]
    message: Rc<str>,
}

// NB: A derived implementation would want the decoder itself to be Clone.
impl<D: Trace + 'static> Clone for ErrorToCloseWith<D> {
    fn clone(&self) -> Self {
        Self {
            decoder: self.decoder,
            name: self.name,
            message: Rc::clone(&self.message),
        }
    }
}

fn close_with_error_in_a_task<D: Decoder>(vm: &Vm, decoder: Ref<D>, name: &'static str, message: &str) {
    queue_a_global_task(
        vm,
        decoder.core().realm.global_object(),
        TaskSource::DOMManipulation,
        ErrorToCloseWith {
            decoder,
            name,
            message: message.into(),
        },
        |vm, captures: ErrorToCloseWith<D>| {
            with_temporary_execution_context_and_callbacks(captures.decoder.core().realm, || {
                close_with_error(vm, captures.decoder, captures.name, &captures.message);
            });
        },
    );
}

/// https://w3c.github.io/webcodecs/#videodecoder-schedule-dequeue-event
fn schedule_dequeue_event<D: Decoder>(vm: &Vm, decoder: Ref<D>) {
    let core = decoder.core();

    // 1. If [[dequeue event scheduled]] equals true, return.
    // 2. Assign true to [[dequeue event scheduled]].
    if core.dequeue_event_scheduled.replace(true) {
        return;
    }

    // 3. Queue a task to run the following steps:
    queue_a_global_task(
        vm,
        core.realm.global_object(),
        TaskSource::DOMManipulation,
        decoder,
        |_, decoder: Ref<D>| {
            let core = decoder.core();
            with_temporary_execution_context_and_callbacks(core.realm, || {
                // 1. Fire a simple event named dequeue at this.
                core.event_target
                    .dispatch_event(Event::create(core.realm, "dequeue", false, false, false));
                // 2. Assign false to [[dequeue event scheduled]].
                core.dequeue_event_scheduled.set(false);
            });
        },
    );
}

fn update_whether_kept_alive<D: Decoder>(decoder: Ref<D>) {
    let core = decoder.core();
    let has_work = core.decode_queue_size.get() > 0
        || !core.pending_flushes.borrow().is_empty()
        || !core.durations.borrow().is_empty();
    let mut alive_for_work = core.alive_for_work.borrow_mut();
    if has_work != alive_for_work.is_some() {
        *alive_for_work = has_work.then(|| CellRoot::new(decoder));
    }
}

fn take_report<D: Decoder>(vm: &Vm, decoder: Ref<D>, id: u64, report: PageDecoderReport) {
    let core = decoder.core();
    let is_of_first_stage = {
        let mut stages = core.stages.borrow_mut();
        let Some(index) = stages.iter().position(|stage| stage.decoder.id() == id) else {
            return;
        };
        if index > 0 {
            stages[index].waiting_reports.push_back(report);
            return;
        }
        true
    };
    debug_assert!(is_of_first_stage);

    // NB: Script that the report runs can drop the last reference that keeps the decoder alive.
    let alive = CellRoot::new(decoder);
    with_temporary_execution_context_and_callbacks(core.realm, || process_report(vm, decoder, report));

    // NB: What the first decoder reported can have finished it, after which the reports of the next one are due.
    loop {
        let next_report = {
            let mut stages = core.stages.borrow_mut();
            stages.front_mut().and_then(|stage| stage.waiting_reports.pop_front())
        };
        let Some(next_report) = next_report else {
            break;
        };
        with_temporary_execution_context_and_callbacks(core.realm, || process_report(vm, decoder, next_report));
    }
    update_whether_kept_alive(decoder);
    drop(alive);
}

fn process_report<D: Decoder>(vm: &Vm, decoder: Ref<D>, report: PageDecoderReport) {
    let core = decoder.core();
    match report {
        PageDecoderReport::ChunkTaken => {
            // https://w3c.github.io/webcodecs/#dom-videodecoder-decode
            // [...] Decrement [[decodeQueueSize]] and run the Schedule Dequeue Event algorithm.
            core.decode_queue_size
                .set(core.decode_queue_size.get().saturating_sub(1));
            schedule_dequeue_event(vm, decoder);
        }
        PageDecoderReport::Picture(_) | PageDecoderReport::Samples(_) => {
            // https://w3c.github.io/webcodecs/#output-videoframes
            decoder.output(vm, report, &mut |timestamp| {
                let mut durations = core.durations.borrow_mut();
                let of_timestamp = durations.get_mut(&timestamp)?;
                let duration = of_timestamp.pop_front().flatten();
                if of_timestamp.is_empty() {
                    durations.remove(&timestamp);
                }
                duration
            });
        }
        PageDecoderReport::Flushed(FINISHING_FLUSH_ID) => {
            let finished = core.stages.borrow_mut().pop_front();
            drop(finished);
        }
        PageDecoderReport::Flushed(id) => {
            // https://w3c.github.io/webcodecs/#dom-videodecoder-flush
            // [...] Remove promise from [[pending flush promises]] and resolve promise.
            let flush = {
                let mut pending_flushes = core.pending_flushes.borrow_mut(vm);
                let Some(index) = pending_flushes.iter().position(|flush| flush.id == id) else {
                    return;
                };
                let flush = pending_flushes.remove(index);
                // NB: A chunk without an output, such as one of a picture that is not to be shown, has none after this.
                if pending_flushes.is_empty() && core.decode_queue_size.get() == 0 && core.stages.borrow().len() == 1 {
                    core.durations.borrow_mut().clear();
                }
                PromiseRoot::new(flush.promise)
            };
            flush.promise().resolve(vm, ());
        }
        PageDecoderReport::Failed(error) => {
            let (name, message) = exception_of(&error);
            close_with_error(vm, decoder, name, &message);
        }
    }
}

fn exception_of(error: &DecoderError) -> (&'static str, String) {
    match error.category() {
        DecoderErrorCategory::NotImplemented => (
            "NotSupportedError",
            "The codec or the configuration is not supported".to_string(),
        ),
        DecoderErrorCategory::Corrupted
        | DecoderErrorCategory::Invalid
        | DecoderErrorCategory::UnrecognizedFormat
        | DecoderErrorCategory::NeedsResubmission => (
            "EncodingError",
            format!("The data can't be decoded: {}", error.description()),
        ),
        _ => ("OperationError", format!("Decoding failed: {}", error.description())),
    }
}

/// Whether the codec is of video or of audio, if it is a codec that LibMedia knows.
fn track_type_of_codec(codec: &str) -> Option<TrackType> {
    parse_codec_parameters_string(codec).map(|codec| track_type_from_codec_id(codec.codec_id()))
}

/// https://w3c.github.io/webcodecs/#check-configuration-support
/// Calls the function with whether the codec can be decoded, now or later.
pub(super) fn check_configuration_support(codec: &str, track_type: TrackType, answer: impl FnOnce(bool) + 'static) {
    let client = if track_type_of_codec(codec) == Some(track_type) {
        Client::acquire().ok()
    } else {
        None
    };
    let Some(client) = client else {
        answer(false);
        return;
    };
    let answer = Rc::new(Cell::new(Some(answer)));
    let rejected_answer = Rc::clone(&answer);
    client
        .request_decoder_capabilities(codec)
        .when_resolved(move |capabilities| {
            if let Some(answer) = answer.take() {
                answer(capabilities.is_some());
            }
        })
        .when_rejected(move |_| {
            if let Some(answer) = rejected_answer.take() {
                answer(false);
            }
        });
}
