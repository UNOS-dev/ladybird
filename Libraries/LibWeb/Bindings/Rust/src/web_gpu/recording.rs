/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! What is recorded in an encoder until it is sent as one message.

use core::cell::{Cell, RefCell};
use std::any::Any;
use std::rc::Rc;

use libjs_rust::api::{Gc, TypedArrayBase};

use super::descriptions::Kept;
use super::objects::{Device, range_error};
use crate::bindings::WebIdlResult;
use crate::bindings::conversions::BufferSource;

/// https://gpuweb.github.io/gpuweb/#encoder-state
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EncoderState {
    Open,
    Locked,
    Ended,
}

pub(super) struct Recording<C> {
    state: Cell<EncoderState>,
    commands: RefCell<Vec<C>>,
    kept: RefCell<Kept>,
    /// Why what is recorded can't be used, once it can't be.
    error: RefCell<Option<String>>,
}

impl<C> Recording<C> {
    pub(super) fn new() -> Self {
        Self {
            state: Cell::new(EncoderState::Open),
            commands: RefCell::new(Vec::new()),
            kept: RefCell::new(Vec::new()),
            error: RefCell::new(None),
        }
    }

    pub(super) fn state(&self) -> EncoderState {
        self.state.get()
    }

    pub(super) fn set_state(&self, state: EncoderState) {
        self.state.set(state);
    }

    /// https://gpuweb.github.io/gpuweb/#abstract-opdef-validate-the-encoder-state
    pub(super) fn validate_state(&self, device: &Device) -> bool {
        match self.state.get() {
            EncoderState::Open => true,
            EncoderState::Locked => {
                self.invalidate("The encoder was used while a pass of it had not ended");
                false
            }
            EncoderState::Ended => {
                device.validation_error("The encoder has ended");
                false
            }
        }
    }

    pub(super) fn invalidate(&self, why: &str) {
        self.error.borrow_mut().get_or_insert_with(|| why.to_string());
    }

    pub(super) fn push(&self, device: &Device, command: impl FnOnce(&mut Kept) -> C) {
        if self.validate_state(device) {
            let command = command(&mut self.kept.borrow_mut());
            self.commands.borrow_mut().push(command);
        }
    }

    /// For the pass of an encoder, whose own state says nothing about it.
    pub(super) fn push_unchecked(&self, command: C, kept: Kept) {
        self.commands.borrow_mut().push(command);
        self.kept.borrow_mut().extend(kept);
    }

    pub(super) fn keep(&self, handle: Rc<dyn Any>) {
        self.kept.borrow_mut().push(handle);
    }

    pub(super) fn take(&self) -> (Vec<C>, Kept, Option<String>) {
        (self.commands.take(), self.kept.take(), self.error.take())
    }
}

/// The numbers of a part of a Uint32Array.
/// https://gpuweb.github.io/gpuweb/#dom-gpubindingcommandsmixin-setbindgroup-index-bindgroup-dynamicoffsetsdata-dynamicoffsetsdatastart-dynamicoffsetsdatalength
pub(super) fn offsets_of_array(array: Gc<TypedArrayBase>, start: u64, length: u32) -> WebIdlResult<Vec<u32>> {
    // SAFETY: Nothing runs script or allocates a cell while the bytes are read.
    let offsets = unsafe {
        BufferSource::TypedArray(array).with_bytes(|bytes| {
            let start = usize::try_from(start).ok()?.checked_mul(4)?;
            let end = start.checked_add((length as usize).checked_mul(4)?)?;
            let part = bytes.get(start..end)?;
            Some(
                part.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|bytes| u32::from_ne_bytes(*bytes))
                    .collect(),
            )
        })
    };
    // 1. If dynamicOffsetsDataStart + dynamicOffsetsDataLength is greater than dynamicOffsetsData.length, throw a
    //    RangeError.
    offsets.ok_or_else(|| range_error("The dynamic offsets are not in the array"))
}

/// https://gpuweb.github.io/gpuweb/#gpudebugcommandsmixin and https://gpuweb.github.io/gpuweb/#gpubindingcommandsmixin
macro_rules! debug_commands {
    ($interface:ident, $command:ident) => {
        impl $interface {
            // https://gpuweb.github.io/gpuweb/#dom-gpudebugcommandsmixin-pushdebuggroup
            pub(crate) fn push_debug_group(
                &self,
                _: &BrandedCallContext<'_>,
                group_label: UsvString,
            ) -> WebIdlResult<()> {
                self.recording
                    .push(&self.device, |_| $command::PushDebugGroup(text_of(&group_label)));
                Ok(())
            }

            // https://gpuweb.github.io/gpuweb/#dom-gpudebugcommandsmixin-popdebuggroup
            pub(crate) fn pop_debug_group(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
                self.recording.push(&self.device, |_| $command::PopDebugGroup);
                Ok(())
            }

            // https://gpuweb.github.io/gpuweb/#dom-gpudebugcommandsmixin-insertdebugmarker
            pub(crate) fn insert_debug_marker(
                &self,
                _: &BrandedCallContext<'_>,
                marker_label: UsvString,
            ) -> WebIdlResult<()> {
                self.recording.push(&self.device, |_| {
                    $command::InsertDebugMarker(text_of(&marker_label))
                });
                Ok(())
            }

            pub(crate) fn label(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<UsvString> {
                Ok(self.label.borrow().clone())
            }

            pub(crate) fn set_label(&self, _: &BrandedCallContext<'_>, value: UsvString) -> WebIdlResult<()> {
                self.label.replace(value);
                Ok(())
            }
        }
    };
}
pub(super) use debug_commands;

macro_rules! binding_commands {
    ($interface:ident) => {
        impl $interface {
            // https://gpuweb.github.io/gpuweb/#dom-gpubindingcommandsmixin-setbindgroup
            pub(crate) fn set_bind_group(
                &self,
                _: &BrandedCallContext<'_>,
                index: u32,
                bind_group: Option<Ref<GPUBindGroup>>,
                dynamic_offsets: Vec<u32>,
            ) -> WebIdlResult<()> {
                self.recording.push(&self.device, |kept| {
                    let id = bind_group.map(|bind_group| {
                        kept.push(bind_group.object().handle());
                        bind_group.object().id()
                    });
                    PassCommand::SetBindGroup(index, id, dynamic_offsets)
                });
                Ok(())
            }

            pub(crate) fn set_bind_group_with_offsets_of_array(
                &self,
                cx: &BrandedCallContext<'_>,
                index: u32,
                bind_group: Option<Ref<GPUBindGroup>>,
                dynamic_offsets_data: Gc<TypedArrayBase>,
                dynamic_offsets_data_start: u64,
                dynamic_offsets_data_length: u32,
            ) -> WebIdlResult<()> {
                let offsets = offsets_of_array(
                    dynamic_offsets_data,
                    dynamic_offsets_data_start,
                    dynamic_offsets_data_length,
                )?;
                self.set_bind_group(cx, index, bind_group, offsets)
            }
        }
    };
}
pub(super) use binding_commands;

/// https://gpuweb.github.io/gpuweb/#gpurendercommandsmixin
macro_rules! render_commands {
    ($interface:ident) => {
        impl $interface {
            // https://gpuweb.github.io/gpuweb/#dom-gpurendercommandsmixin-setpipeline
            pub(crate) fn set_pipeline(
                &self,
                _: &BrandedCallContext<'_>,
                pipeline: Ref<GPURenderPipeline>,
            ) -> WebIdlResult<()> {
                self.recording.push(&self.device, |kept| {
                    kept.push(pipeline.object().handle());
                    PassCommand::SetRenderPipeline(pipeline.object().id())
                });
                Ok(())
            }

            // https://gpuweb.github.io/gpuweb/#dom-gpurendercommandsmixin-setindexbuffer
            pub(crate) fn set_index_buffer(
                &self,
                _: &BrandedCallContext<'_>,
                buffer: Ref<GPUBuffer>,
                index_format: GPUIndexFormat,
                offset: u64,
                size: Option<u64>,
            ) -> WebIdlResult<()> {
                self.recording.push(&self.device, |kept| {
                    kept.push(buffer.object().handle());
                    PassCommand::SetIndexBuffer(buffer.object().id(), index_format.into(), offset, size)
                });
                Ok(())
            }

            // https://gpuweb.github.io/gpuweb/#dom-gpurendercommandsmixin-setvertexbuffer
            pub(crate) fn set_vertex_buffer(
                &self,
                _: &BrandedCallContext<'_>,
                slot: u32,
                buffer: Option<Ref<GPUBuffer>>,
                offset: u64,
                size: Option<u64>,
            ) -> WebIdlResult<()> {
                self.recording.push(&self.device, |kept| {
                    let id = buffer.map(|buffer| {
                        kept.push(buffer.object().handle());
                        buffer.object().id()
                    });
                    PassCommand::SetVertexBuffer(slot, id, offset, size)
                });
                Ok(())
            }

            // https://gpuweb.github.io/gpuweb/#dom-gpurendercommandsmixin-draw
            pub(crate) fn draw(
                &self,
                _: &BrandedCallContext<'_>,
                vertex_count: u32,
                instance_count: u32,
                first_vertex: u32,
                first_instance: u32,
            ) -> WebIdlResult<()> {
                self.recording.push(&self.device, |_| {
                    PassCommand::Draw([vertex_count, instance_count, first_vertex, first_instance])
                });
                Ok(())
            }

            // https://gpuweb.github.io/gpuweb/#dom-gpurendercommandsmixin-drawindexed
            pub(crate) fn draw_indexed(
                &self,
                _: &BrandedCallContext<'_>,
                index_count: u32,
                instance_count: u32,
                first_index: u32,
                base_vertex: i32,
                first_instance: u32,
            ) -> WebIdlResult<()> {
                self.recording.push(&self.device, |_| {
                    PassCommand::DrawIndexed(
                        index_count,
                        instance_count,
                        first_index,
                        base_vertex,
                        first_instance,
                    )
                });
                Ok(())
            }

            // https://gpuweb.github.io/gpuweb/#dom-gpurendercommandsmixin-drawindirect
            pub(crate) fn draw_indirect(
                &self,
                _: &BrandedCallContext<'_>,
                indirect_buffer: Ref<GPUBuffer>,
                indirect_offset: u64,
            ) -> WebIdlResult<()> {
                self.recording.push(&self.device, |kept| {
                    kept.push(indirect_buffer.object().handle());
                    PassCommand::DrawIndirect(indirect_buffer.object().id(), indirect_offset)
                });
                Ok(())
            }

            // https://gpuweb.github.io/gpuweb/#dom-gpurendercommandsmixin-drawindexedindirect
            pub(crate) fn draw_indexed_indirect(
                &self,
                _: &BrandedCallContext<'_>,
                indirect_buffer: Ref<GPUBuffer>,
                indirect_offset: u64,
            ) -> WebIdlResult<()> {
                self.recording.push(&self.device, |kept| {
                    kept.push(indirect_buffer.object().handle());
                    PassCommand::DrawIndexedIndirect(indirect_buffer.object().id(), indirect_offset)
                });
                Ok(())
            }
        }
    };
}
pub(super) use render_commands;
