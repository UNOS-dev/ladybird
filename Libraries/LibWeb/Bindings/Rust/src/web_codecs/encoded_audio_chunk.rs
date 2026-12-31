/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! EncodedAudioChunk, https://w3c.github.io/webcodecs/#encodedaudiochunk

use libjs_rust::api::{ArrayBuffer, Gc, MarkedVec, Trace, Vm};

use super::encoded_chunk::EncodedChunk;
use super::sent::{self, Received, Sent};
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::structured_data::{Serializable, SerializationReader, SerializationWriter};
use crate::bindings::world::BrandedCallContext;
use crate::webidl::buffers::AllowSharedBufferSource;

// https://w3c.github.io/webcodecs/#enumdef-encodedaudiochunktype
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum EncodedAudioChunkType {
    Key,
    Delta,
}

// https://w3c.github.io/webcodecs/#dictdef-encodedaudiochunkinit
pub(crate) struct EncodedAudioChunkInit<'vm> {
    pub(crate) data: AllowSharedBufferSource,
    pub(crate) duration: Option<u64>,
    pub(crate) timestamp: i64,
    pub(crate) transfer: MarkedVec<'vm, Gc<ArrayBuffer>>,
    pub(crate) r#type: EncodedAudioChunkType,
}

// https://w3c.github.io/webcodecs/#encodedaudiochunk
#[derive(Trace)]
pub(crate) struct EncodedAudioChunk {
    // [[type]]
    #[gc(untraced)]
    r#type: EncodedAudioChunkType,
    #[gc(untraced)]
    chunk: EncodedChunk,
}

impl Wrappable for EncodedAudioChunk {
    const OWNS_EXTERNAL_MEMORY: bool = true;
    const COUNTS_EXTERNAL_MEMORY_WHEN_ALLOCATED: bool = true;

    fn external_memory_size(&self) -> usize {
        self.chunk.data.len()
    }
}

impl EncodedAudioChunk {
    pub(super) fn chunk(&self) -> &EncodedChunk {
        &self.chunk
    }

    pub(super) fn is_key(&self) -> bool {
        self.r#type == EncodedAudioChunkType::Key
    }

    // https://w3c.github.io/webcodecs/#encodedaudiochunk-constructors
    pub(crate) fn construct(cx: &BrandedCallContext<'_>, init: EncodedAudioChunkInit<'_>) -> WebIdlResult<Self> {
        Ok(Self {
            r#type: init.r#type,
            chunk: EncodedChunk::new(cx.vm(), init.data, init.timestamp, init.duration, &init.transfer)?,
        })
    }

    // https://w3c.github.io/webcodecs/#dom-encodedaudiochunk-type
    pub(crate) fn r#type(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<EncodedAudioChunkType> {
        Ok(self.r#type)
    }

    // https://w3c.github.io/webcodecs/#dom-encodedaudiochunk-timestamp
    pub(crate) fn timestamp(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<i64> {
        Ok(self.chunk.timestamp)
    }

    // https://w3c.github.io/webcodecs/#dom-encodedaudiochunk-duration
    pub(crate) fn duration(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<u64>> {
        Ok(self.chunk.duration)
    }

    // https://w3c.github.io/webcodecs/#dom-encodedaudiochunk-bytelength
    pub(crate) fn byte_length(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.chunk.byte_length())
    }

    // https://w3c.github.io/webcodecs/#dom-encodedaudiochunk-copyto
    pub(crate) fn copy_to(&self, _: &BrandedCallContext<'_>, destination: AllowSharedBufferSource) -> WebIdlResult<()> {
        self.chunk.copy_to(destination)
    }
}

impl sent::Send for EncodedAudioChunk {
    fn send(&self) -> Option<Sent> {
        Some(self.chunk.send(self.is_key()))
    }

    fn receive(vm: &Vm, received: Received) -> Option<Ref<Self>> {
        let (is_key, chunk) = EncodedChunk::receive(received)?;
        Some(allocate(vm, |_| Self {
            r#type: if is_key {
                EncodedAudioChunkType::Key
            } else {
                EncodedAudioChunkType::Delta
            },
            chunk,
        }))
    }
}

impl Serializable for EncodedAudioChunk {
    // https://w3c.github.io/webcodecs/#encodedaudiochunk-serialization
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
