/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! What an EncodedVideoChunk and an EncodedAudioChunk have in common: all but their type.

use std::rc::Rc;

use libjs_rust::api::{ArrayBuffer, Gc, MarkedVec, Vm};

use super::buffers::{check_transfer, copy_of, detach_transferred, type_error, with_bytes_to_write};
use super::sent::{Received, Sent};
use crate::bindings::WebIdlResult;
use crate::webidl::buffers::AllowSharedBufferSource;

#[derive(Clone)]
pub(super) struct EncodedChunk {
    // [[internal data]]
    pub(super) data: Rc<[u8]>,
    // [[timestamp]]
    pub(super) timestamp: i64,
    // [[duration]]
    pub(super) duration: Option<u64>,
}

impl EncodedChunk {
    // https://w3c.github.io/webcodecs/#encodedvideochunk-constructors
    // https://w3c.github.io/webcodecs/#encodedaudiochunk-constructors
    pub(super) fn new(
        vm: &Vm,
        data: AllowSharedBufferSource,
        timestamp: i64,
        duration: Option<u64>,
        transfer: &MarkedVec<'_, Gc<ArrayBuffer>>,
    ) -> WebIdlResult<Self> {
        // 1. If init.transfer contains more than one reference to the same ArrayBuffer, then throw a DataCloneError
        //    DOMException.
        // 2. For each transferable in init.transfer: If [[Detached]] internal slot is true, then throw a DataCloneError
        //    DOMException.
        check_transfer(transfer)?;

        // 3. Let chunk be a new EncodedVideoChunk object, initialized as follows:
        //    [...] Assign a copy of init.data to [[internal data]].
        let chunk = Self {
            data: copy_of(data).into(),
            timestamp,
            duration,
        };

        // 4. For each transferable in init.transfer: Perform DetachArrayBuffer on transferable
        detach_transferred(vm, transfer)?;

        // 5. Return chunk.
        Ok(chunk)
    }

    pub(super) fn send(&self, is_key: bool) -> Sent {
        let mut sent = Sent::default();
        sent.bool(is_key);
        sent.i64(self.timestamp);
        sent.optional_u64(self.duration);
        sent.rest(&self.data);
        sent
    }

    /// The chunk, with whether it is a key chunk.
    pub(super) fn receive(mut received: Received) -> Option<(bool, Self)> {
        let is_key = received.bool()?;
        let timestamp = received.i64()?;
        let duration = received.optional_u64()?;
        let chunk = Self {
            data: received.rest().into(),
            timestamp,
            duration,
        };
        Some((is_key, chunk))
    }

    // https://w3c.github.io/webcodecs/#dom-encodedvideochunk-bytelength
    pub(super) fn byte_length(&self) -> u32 {
        u32::try_from(self.data.len()).unwrap_or(u32::MAX)
    }

    // https://w3c.github.io/webcodecs/#dom-encodedvideochunk-copyto
    pub(super) fn copy_to(&self, destination: AllowSharedBufferSource) -> WebIdlResult<()> {
        // 1. If the [[byte length]] of this EncodedVideoChunk is greater than in destination, throw a TypeError.
        // 2. Copy the [[internal data]] into destination.
        // SAFETY: Copying the bytes neither runs script nor allocates a cell.
        let has_copied = unsafe {
            with_bytes_to_write(destination, |bytes| {
                bytes
                    .get_mut(..self.data.len())
                    .map(|bytes| bytes.copy_from_slice(&self.data))
                    .is_some()
            })
        };
        if !has_copied {
            return Err(type_error("The destination is smaller than the chunk"));
        }
        Ok(())
    }
}
