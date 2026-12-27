/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

use core::cell::{Cell, RefCell};
use core::time::Duration;
use std::time::Instant;

use ak::Utf16String;
use libjs_rust::api::{EmbedderCell, GcWeak, MarkedVec, Vm};

use super::canvas::Canvas;
use super::exports::create_remote_context;
use super::state::{ContextRef, RenderingContext, WebGL1, WebGL2};
use super::web_gl_context_event::{WebGLContextEvent, WebGLContextEventInit};
use crate::bindings::interface::{Wrapped, with_temporary_execution_context_and_callbacks};
use crate::bindings::promise::{TaskSource, queue_a_task};
use crate::dom::event::EventInit;

#[derive(Clone)]
enum WeakContext {
    WebGL1(GcWeak<EmbedderCell<Wrapped<RenderingContext<WebGL1>>>>),
    WebGL2(GcWeak<EmbedderCell<Wrapped<RenderingContext<WebGL2>>>>),
}

impl WeakContext {
    fn get(&self) -> Option<ContextRef> {
        match self {
            Self::WebGL1(context) => context.get().map(ContextRef::WebGL1),
            Self::WebGL2(context) => context.get().map(ContextRef::WebGL2),
        }
    }
}

struct ContextsOfThisThread {
    contexts: Vec<WeakContext>,
    live_after_pruning: usize,
}

impl ContextsOfThisThread {
    const CONTEXTS_BEFORE_FIRST_PRUNING: usize = 128;

    fn add(&mut self, vm: &Vm, context: ContextRef) {
        if self.contexts.len() >= (2 * self.live_after_pruning).max(Self::CONTEXTS_BEFORE_FIRST_PRUNING) {
            self.contexts.retain(|context| context.get().is_some());
            self.live_after_pruning = self.contexts.len();
        }
        self.contexts.push(match context {
            ContextRef::WebGL1(context) => WeakContext::WebGL1(GcWeak::new(vm.heap(), context)),
            ContextRef::WebGL2(context) => WeakContext::WebGL2(GcWeak::new(vm.heap(), context)),
        });
    }
}

thread_local! {
    static CONTEXTS_OF_THIS_THREAD: RefCell<ContextsOfThisThread> = const {
        RefCell::new(ContextsOfThisThread {
            contexts: Vec::new(),
            live_after_pruning: 0,
        })
    };
}

/// A frame that takes longer than this holds up the rest of the browser.
const LONGEST_GOOD_FRAME: Duration = Duration::from_millis(33);
/// How far behind the frames of a thread may fall before it goes on without WebGL.
const LONGEST_DELAY: Duration = Duration::from_secs(3);
/// Compiling the shaders makes the first frames of a page slow, which says little about the ones after them.
const FRAMES_BEFORE_LOSS: u32 = 8;

/// By how much the frames were too slow so far. Good frames and the time between frames make up for slow ones.
#[derive(Clone, Copy)]
struct Delay {
    total: Duration,
    slow_frames: u32,
}

impl Delay {
    const NONE: Self = Self {
        total: Duration::ZERO,
        slow_frames: 0,
    };

    fn after(self, time_since_last_frame: Duration, frame_time: Duration) -> Self {
        let made_up = time_since_last_frame / 4 + LONGEST_GOOD_FRAME.saturating_sub(frame_time);
        let total = self.total.saturating_sub(made_up);
        if total.is_zero() && frame_time <= LONGEST_GOOD_FRAME {
            return Self::NONE;
        }
        Self {
            total: total + frame_time.saturating_sub(LONGEST_GOOD_FRAME),
            slow_frames: self.slow_frames + u32::from(frame_time > LONGEST_GOOD_FRAME),
        }
    }

    fn is_too_long(self) -> bool {
        self.total >= LONGEST_DELAY && self.slow_frames >= FRAMES_BEFORE_LOSS
    }
}

thread_local! {
    static DELAY: Cell<Delay> = const { Cell::new(Delay::NONE) };
    static LAST_FRAME_ENDED: Cell<Option<Instant>> = const { Cell::new(None) };
    static WEBGL_IS_TOO_SLOW: Cell<bool> = const { Cell::new(false) };
}

/// Whether this machine proved too slow for the WebGL of this thread's pages, which get no contexts any more.
pub(crate) fn webgl_is_too_slow() -> bool {
    WEBGL_IS_TOO_SLOW.get()
}

/// Notes how long a frame took to draw. Returns true once, when the frames have fallen too far behind.
pub(crate) fn note_frame(started: Instant) -> bool {
    let ended = Instant::now();
    let since_last_frame = LAST_FRAME_ENDED
        .replace(Some(ended))
        .map_or(Duration::ZERO, |last| started.saturating_duration_since(last));
    let delay = DELAY.get().after(since_last_frame, ended - started);
    DELAY.set(delay);
    delay.is_too_long() && !WEBGL_IS_TOO_SLOW.replace(true)
}

/// Loses the contexts for good. The page finds out as it would about a GPU that was reset.
pub(crate) fn lose_too_slow_contexts(vm: &Vm, context: ContextRef) {
    ak::warnln!("WebGL is too slow on this machine: the page goes on without it");
    queue_a_task(vm, TaskSource::WebGL, context, |vm, _| lose_contexts_of_this_thread(vm));
}

pub(crate) fn register_context(vm: &Vm, context: ContextRef) {
    CONTEXTS_OF_THIS_THREAD.with_borrow_mut(|contexts| contexts.add(vm, context));
}

pub(crate) fn forget_contexts_of_agent() {
    CONTEXTS_OF_THIS_THREAD.with_borrow_mut(|contexts| {
        contexts.contexts.clear();
        contexts.live_after_pruning = 0;
    });
}

fn live_contexts_of_this_thread(vm: &Vm) -> MarkedVec<'_, ContextRef> {
    let live_contexts = MarkedVec::new(vm);
    CONTEXTS_OF_THIS_THREAD.with_borrow(|contexts| {
        for context in contexts.contexts.iter().filter_map(WeakContext::get) {
            live_contexts.push(context);
        }
    });
    live_contexts
}

// https://www.khronos.org/registry/webgl/specs/latest/1.0/#fire-a-webgl-context-event
pub(crate) fn fire_webgl_context_event(vm: &Vm, canvas: Canvas, event_type: &str) -> bool {
    let Some(realm) = canvas.relevant_realm() else {
        return true;
    };
    // To fire a WebGL context event named e means that an event using the WebGLContextEvent interface, with its type attribute [DOM4] initialized to e, its cancelable attribute initialized to true, and its isTrusted attribute [DOM4] initialized to true, is to be dispatched at the given object.
    // FIXME: Consider setting a status message.
    let event_init = WebGLContextEventInit {
        parent: EventInit {
            bubbles: false,
            cancelable: true,
            composed: false,
        },
        status_message: Utf16String::from_utf8(""),
    };
    let event = WebGLContextEvent::create(vm, realm, &Utf16String::from_utf8(event_type), &event_init);
    canvas.event_target().dispatch_event(event)
}

pub(crate) fn lose_contexts_of_this_thread(vm: &Vm) {
    let contexts = live_contexts_of_this_thread(vm);
    for index in 0..contexts.len() {
        let context = contexts.get(index).expect("the index is in bounds");
        let state = context.state();
        if !state.mark_lost() {
            continue;
        }
        queue_a_task(vm, TaskSource::WebGL, context, |vm, context| {
            with_temporary_execution_context_and_callbacks(context.state().realm(), || {
                let state = context.state();
                let page_wants_context_restored = !fire_webgl_context_event(vm, state.canvas(), "webglcontextlost");
                state.set_context_restore_requested(page_wants_context_restored);
                // NB: A Compositor that came back before the page asked for the context is not announced again.
                restore_context_if_wanted(vm, context);
            });
        });
    }
}

fn restore_context_if_wanted(vm: &Vm, context: ContextRef) {
    let state = context.state();
    if !state.wants_restoring() {
        return;
    }
    let Some((remote_context, supported_opengl_extensions)) =
        create_remote_context(state.canvas(), state.is_webgl2(), &state.actual_context_parameters)
    else {
        return;
    };
    state.restore(remote_context, supported_opengl_extensions);
    state.canvas().did_create_backing_storage();
    queue_a_task(vm, TaskSource::WebGL, context, |vm, context| {
        with_temporary_execution_context_and_callbacks(context.state().realm(), || {
            fire_webgl_context_event(vm, context.state().canvas(), "webglcontextrestored");
        });
    });
}

pub(crate) fn restore_contexts_of_this_thread(vm: &Vm) {
    let contexts = live_contexts_of_this_thread(vm);
    for index in 0..contexts.len() {
        restore_context_if_wanted(vm, contexts.get(index).expect("the index is in bounds"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(frames: impl IntoIterator<Item = (u64, u64)>) -> Delay {
        frames
            .into_iter()
            .fold(Delay::NONE, |delay, (since_last_frame, frame_time)| {
                delay.after(
                    Duration::from_millis(since_last_frame),
                    Duration::from_millis(frame_time),
                )
            })
    }

    #[test]
    fn slow_frames_fall_too_far_behind() {
        assert!(after([(5, 500); 8]).is_too_long());
        assert!(after([(5, 80); 100]).is_too_long());
    }

    #[test]
    fn a_few_slow_frames_are_allowed() {
        assert!(!after([(5, 2000); 4]).is_too_long());
    }

    #[test]
    fn good_frames_never_fall_behind() {
        assert!(!after([(5, 30); 10000]).is_too_long());
    }

    #[test]
    fn a_page_that_draws_seldom_may_be_slow() {
        assert!(!after([(2000, 300); 1000]).is_too_long());
    }

    #[test]
    fn a_quick_frame_does_not_forgive_slow_ones() {
        assert!(after([(5, 500), (5, 20)].repeat(8)).is_too_long());
    }
}
