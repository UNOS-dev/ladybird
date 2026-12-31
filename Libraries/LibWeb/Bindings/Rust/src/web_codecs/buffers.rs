/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! What the constructors and the copyTo() methods of WebCodecs do with the buffers that script gives them.

use ak::Utf16String;
use libjs_rust::api::{ArrayBuffer, Gc, MarkedVec, Vm, detach_array_buffer};

use crate::bindings::conversions::BufferSource;
use crate::bindings::{Exception, WebIdlResult};
use crate::webidl::buffers::AllowSharedBufferSource;

pub(super) fn type_error(message: &str) -> Exception {
    Exception::TypeError(Utf16String::from_utf8(message))
}

pub(super) fn dom_exception(name: &'static str, message: &str) -> Exception {
    Exception::Dom(name, Utf16String::from_utf8(message))
}

pub(super) fn is_detached(source: AllowSharedBufferSource) -> bool {
    BufferSource::from(source).extent().buffer.is_detached()
}

pub(super) fn byte_length_of(source: AllowSharedBufferSource) -> usize {
    let extent = BufferSource::from(source).extent();
    if extent.buffer.is_detached() {
        0
    } else {
        extent.byte_length
    }
}

/// https://webidl.spec.whatwg.org/#dfn-get-buffer-source-copy
pub(super) fn copy_of(source: AllowSharedBufferSource) -> Vec<u8> {
    let source = BufferSource::from(source);
    // SAFETY: Copying the bytes neither runs script nor allocates a cell.
    unsafe { source.with_bytes(<[u8]>::to_vec) }
}

/// Lends the bytes of the destination to the function, which may be all that the destination has or fewer.
///
/// # Safety
///
/// The function must not run script or allocate a cell, either of which could detach, resize or free the buffer.
pub(super) unsafe fn with_bytes_to_write<R>(
    destination: AllowSharedBufferSource,
    function: impl FnOnce(&mut [u8]) -> R,
) -> R {
    let extent = BufferSource::from(destination).extent();
    if extent.buffer.is_detached() || extent.byte_length == 0 {
        return function(&mut []);
    }
    let bytes = extent
        .buffer
        .with_data_block(|data_block| data_block.data_at(extent.byte_offset));
    // NB: Another thread can access the bytes of a shared buffer at any time, so they are only written through a raw
    //     copy of what the function wrote.
    if extent.buffer.is_shared_array_buffer() {
        let mut copy = vec![0; extent.byte_length];
        // SAFETY: The buffer source views the bytes, and the copy is as long as they are.
        unsafe { core::ptr::copy_nonoverlapping(bytes, copy.as_mut_ptr(), copy.len()) };
        let result = function(&mut copy);
        // SAFETY: As above, as the function did not run script or allocate a cell.
        unsafe { core::ptr::copy_nonoverlapping(copy.as_ptr(), bytes, copy.len()) };
        return result;
    }
    // SAFETY: The buffer source views the bytes, which nothing frees or moves during the call, and which nothing else
    //         accesses, as the buffer is not shared.
    function(unsafe { ak::slice_from_raw_parts_mut(bytes, extent.byte_length) })
}

/// Throws what the steps of a constructor throw for a transfer list that names a buffer twice or a detached one.
pub(super) fn check_transfer(transfer: &MarkedVec<'_, Gc<ArrayBuffer>>) -> WebIdlResult<()> {
    // NB: The transfer list keeps the buffers alive.
    let buffers = transfer.to_vec();
    for (index, buffer) in buffers.iter().enumerate() {
        if buffers[..index].iter().any(|other| other.as_ptr() == buffer.as_ptr()) {
            return Err(dom_exception(
                "DataCloneError",
                "The transfer list names a buffer more than once",
            ));
        }
        if buffer.is_detached() {
            return Err(dom_exception(
                "DataCloneError",
                "The transfer list has a detached buffer",
            ));
        }
    }
    Ok(())
}

/// Detaches the buffers of the transfer list, whose bytes the steps have already copied.
pub(super) fn detach_transferred(vm: &Vm, transfer: &MarkedVec<'_, Gc<ArrayBuffer>>) -> WebIdlResult<()> {
    for buffer in transfer.to_vec() {
        detach_array_buffer(vm, buffer, None)?;
    }
    Ok(())
}

/// The codec string of a configuration in UTF-8, as the parsers of LibMedia read it.
pub(super) fn codec_string(codec: &Utf16String) -> String {
    String::from_utf16_lossy(&codec.to_utf16())
}
