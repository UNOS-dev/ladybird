/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! EncodedVideoChunk, https://w3c.github.io/webcodecs/#encodedvideochunk

use libjs_rust::api::{ArrayBuffer, Gc, MarkedVec, Trace, Vm};

use super::encoded_chunk::EncodedChunk;
use super::sent::{self, Received, Sent};
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::structured_data::{Serializable, SerializationReader, SerializationWriter};
use crate::bindings::world::BrandedCallContext;
use crate::webidl::buffers::AllowSharedBufferSource;

// https://w3c.github.io/webcodecs/#enumdef-encodedvideochunktype
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EncodedVideoChunkType {
    Key,
    Delta,
}

// https://w3c.github.io/webcodecs/#dictdef-encodedvideochunkinit
pub(crate) struct EncodedVideoChunkInit<'vm> {
    pub(crate) data: AllowSharedBufferSource,
    pub(crate) duration: Option<u64>,
    pub(crate) timestamp: i64,
    pub(crate) transfer: MarkedVec<'vm, Gc<ArrayBuffer>>,
    pub(crate) r#type: EncodedVideoChunkType,
}

// https://w3c.github.io/webcodecs/#encodedvideochunk
#[derive(Trace)]
pub(crate) struct EncodedVideoChunk {
    // [[type]]
    #[gc(untraced)]
    r#type: EncodedVideoChunkType,
    #[gc(untraced)]
    chunk: EncodedChunk,
}

impl Wrappable for EncodedVideoChunk {
    const OWNS_EXTERNAL_MEMORY: bool = true;
    const COUNTS_EXTERNAL_MEMORY_WHEN_ALLOCATED: bool = true;

    fn external_memory_size(&self) -> usize {
        self.chunk.data.len()
    }
}

impl EncodedVideoChunk {
    pub(super) fn chunk(&self) -> &EncodedChunk {
        &self.chunk
    }

    pub(super) fn is_key(&self) -> bool {
        self.r#type == EncodedVideoChunkType::Key
    }

    // https://w3c.github.io/webcodecs/#encodedvideochunk-constructors
    pub(crate) fn construct(cx: &BrandedCallContext<'_>, init: EncodedVideoChunkInit<'_>) -> WebIdlResult<Self> {
        Ok(Self {
            r#type: init.r#type,
            chunk: EncodedChunk::new(cx.vm(), init.data, init.timestamp, init.duration, &init.transfer)?,
        })
    }

    // https://w3c.github.io/webcodecs/#dom-encodedvideochunk-type
    pub(crate) fn r#type(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<EncodedVideoChunkType> {
        Ok(self.r#type)
    }

    // https://w3c.github.io/webcodecs/#dom-encodedvideochunk-timestamp
    pub(crate) fn timestamp(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<i64> {
        Ok(self.chunk.timestamp)
    }

    // https://w3c.github.io/webcodecs/#dom-encodedvideochunk-duration
    pub(crate) fn duration(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<u64>> {
        Ok(self.chunk.duration)
    }

    // https://w3c.github.io/webcodecs/#dom-encodedvideochunk-bytelength
    pub(crate) fn byte_length(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.chunk.byte_length())
    }

    // https://w3c.github.io/webcodecs/#dom-encodedvideochunk-copyto
    pub(crate) fn copy_to(&self, _: &BrandedCallContext<'_>, destination: AllowSharedBufferSource) -> WebIdlResult<()> {
        self.chunk.copy_to(destination)
    }
}

impl sent::Send for EncodedVideoChunk {
    fn send(&self) -> Option<Sent> {
        Some(self.chunk.send(self.is_key()))
    }

    fn receive(vm: &Vm, received: Received) -> Option<Ref<Self>> {
        let (is_key, chunk) = EncodedChunk::receive(received)?;
        Some(allocate(vm, |_| Self {
            r#type: if is_key {
                EncodedVideoChunkType::Key
            } else {
                EncodedVideoChunkType::Delta
            },
            chunk,
        }))
    }
}

impl Serializable for EncodedVideoChunk {
    // https://w3c.github.io/webcodecs/#encodedvideochunk-serialization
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
