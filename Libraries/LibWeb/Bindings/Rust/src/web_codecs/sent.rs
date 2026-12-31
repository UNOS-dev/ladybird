/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! The objects of WebCodecs as bytes, which both a serialization and a transfer send to another realm.
//!
//! The realm can be of another process, so what is read is checked as the constructors check what script gives them.
// FIXME: Hand the bytes of a transferred frame over in shared memory instead of copying them.

use ak::Utf16String;
use libjs_rust::api::Vm;

use super::buffers::dom_exception;
use crate::bindings::interface::Ref;
use crate::bindings::structured_data::{
    Serializable, SerializationReader, SerializationWriter, TransferDataReader, TransferDataWriter,
};
use crate::bindings::{Exception, WebIdlResult};

#[derive(Default)]
pub(super) struct Sent(Vec<u8>);

impl Sent {
    pub(super) fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    pub(super) fn bool(&mut self, value: bool) {
        self.u8(u8::from(value));
    }

    pub(super) fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_ne_bytes());
    }

    pub(super) fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_ne_bytes());
    }

    pub(super) fn i64(&mut self, value: i64) {
        self.0.extend_from_slice(&value.to_ne_bytes());
    }

    pub(super) fn optional_u64(&mut self, value: Option<u64>) {
        self.bool(value.is_some());
        self.u64(value.unwrap_or(0));
    }

    /// The place of the value in the list, or a place after its end for no value.
    pub(super) fn one_of<T: Copy + PartialEq>(&mut self, all: &[T], value: Option<T>) {
        let index = all.iter().position(|other| Some(*other) == value).unwrap_or(all.len());
        self.u8(u8::try_from(index).expect("the lists are short"));
    }

    /// The bytes, which come last.
    pub(super) fn rest(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }
}

pub(super) struct Received<'a>(&'a [u8]);

impl<'a> Received<'a> {
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (array, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*array)
    }

    pub(super) fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|[byte]| byte)
    }

    pub(super) fn bool(&mut self) -> Option<bool> {
        self.u8().map(|byte| byte != 0)
    }

    pub(super) fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_ne_bytes)
    }

    pub(super) fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_ne_bytes)
    }

    pub(super) fn i64(&mut self) -> Option<i64> {
        self.array().map(i64::from_ne_bytes)
    }

    pub(super) fn optional_u64(&mut self) -> Option<Option<u64>> {
        let is_some = self.bool()?;
        let value = self.u64()?;
        Some(is_some.then_some(value))
    }

    pub(super) fn one_of<T: Copy>(&mut self, all: &[T]) -> Option<Option<T>> {
        let index = usize::from(self.u8()?);
        if index == all.len() {
            return Some(None);
        }
        all.get(index).map(|value| Some(*value))
    }

    pub(super) fn rest(self) -> &'a [u8] {
        self.0
    }
}

/// An object of WebCodecs that can be sent.
pub(super) trait Send: Serializable {
    /// Nothing if the object is closed, or if there is no memory for its bytes.
    fn send(&self) -> Option<Sent>;

    /// Nothing if the bytes are not those of an object.
    fn receive(vm: &Vm, received: Received) -> Option<Ref<Self>>;
}

fn data_clone_error() -> Exception {
    dom_exception("DataCloneError", "The object is closed or its data can't be copied")
}

pub(super) fn serialize<T: Send>(
    object: &T,
    serialized: &mut SerializationWriter,
    for_storage: bool,
) -> WebIdlResult<()> {
    // https://w3c.github.io/webcodecs/#videoframe-transfer-serialization
    // 1. If value.[[Detached]] is true, throw a DataCloneError DOMException.
    // 2. If forStorage is true, throw a DataCloneError.
    if for_storage {
        return Err(Exception::Dom(
            "DataCloneError",
            Utf16String::from_ascii(b"The object is not storable"),
        ));
    }
    serialized.write_bytes(&object.send().ok_or_else(data_clone_error)?.0);
    Ok(())
}

pub(super) fn deserialize<T: Send>(vm: &Vm, serialized: &mut SerializationReader) -> WebIdlResult<Ref<T>> {
    T::receive(vm, Received(serialized.read_borrowed_bytes()?)).ok_or_else(data_clone_error)
}

pub(super) fn transfer<T: Send>(object: &T, data_holder: &mut TransferDataWriter) -> WebIdlResult<()> {
    data_holder.write(&*object.send().ok_or_else(data_clone_error)?.0);
    Ok(())
}

pub(super) fn receive_transferred<T: Send>(vm: &Vm, data_holder: &mut TransferDataReader) -> WebIdlResult<Ref<T>> {
    T::receive(vm, Received(data_holder.read_bytes()?)).ok_or_else(data_clone_error)
}
