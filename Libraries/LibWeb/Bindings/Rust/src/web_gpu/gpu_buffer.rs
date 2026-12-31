/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUBuffer, https://gpuweb.github.io/gpuweb/#gpubuffer

use core::cell::{Cell, RefCell};

use libjs_rust::api::{
    ArrayBuffer, ArrayBufferShared, Gc, GcRefCell, PrimitiveString, Trace, Value, Vm, detach_array_buffer,
};
use libwebgpu_rust::messages::{Answer, Bytes, Message};
use libwebgpu_rust::wgpu_core::id::BufferId;

use super::gpu_types::GPUBufferMapState;
use super::objects::{DeviceObject, dom_exception, labelled};
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::{BrandedCallContext, PromiseRoot, StoredPromise};

// https://gpuweb.github.io/gpuweb/#namespacedef-gpumapmode
const READ: u32 = 1;
const WRITE: u32 = 2;

/// https://gpuweb.github.io/gpuweb/#active-buffer-mapping
struct Mapping {
    start: u64,
    end: u64,
    /// Whether what script writes reaches the buffer.
    is_for_writing: bool,
    /// What the buffer has there, from the start on, or none for a new buffer, which has zeros.
    content: Option<Vec<u8>>,
}

#[derive(Trace)]
struct MappedRange {
    #[gc(untraced)]
    offset: u64,
    #[gc(untraced)]
    size: u64,
    array_buffer: Gc<ArrayBuffer>,
}

// https://gpuweb.github.io/gpuweb/#gpubuffer
#[derive(Trace)]
pub(crate) struct GPUBuffer {
    #[gc(untraced)]
    object: DeviceObject<BufferId>,
    #[gc(untraced)]
    size: u64,
    #[gc(untraced)]
    usage: u32,
    // [[pending_map]]
    #[gc(untraced)]
    pending_map: RefCell<Option<PromiseRoot>>,
    /// Tells the mapping that is pending from those before it that were given up.
    #[gc(untraced)]
    map_count: Cell<u64>,
    // [[mapping]]
    #[gc(untraced)]
    mapping: RefCell<Option<Mapping>>,
    mapped_ranges: GcRefCell<Vec<MappedRange>>,
}

impl Wrappable for GPUBuffer {}

labelled!(GPUBuffer);

fn detach_key(vm: &Vm) -> Value {
    Value::from_string(PrimitiveString::create_from_utf8(vm, "WebGPUBufferMapping"))
}

impl GPUBuffer {
    pub(super) fn create(
        vm: &Vm,
        object: DeviceObject<BufferId>,
        size: u64,
        usage: u32,
        mapped_at_creation: bool,
    ) -> Ref<Self> {
        let mapping = mapped_at_creation.then_some(Mapping {
            start: 0,
            end: size,
            is_for_writing: true,
            content: None,
        });
        allocate(vm, |_| Self {
            object,
            size,
            usage,
            pending_map: RefCell::new(None),
            map_count: Cell::new(0),
            mapping: RefCell::new(mapping),
            mapped_ranges: GcRefCell::new(Vec::new()),
        })
    }

    pub(super) fn object(&self) -> &DeviceObject<BufferId> {
        &self.object
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpubuffer-size
    pub(crate) fn size(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u64> {
        Ok(self.size)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpubuffer-usage
    pub(crate) fn usage(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u32> {
        Ok(self.usage)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpubuffer-mapstate
    pub(crate) fn map_state(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<GPUBufferMapState> {
        Ok(if self.mapping.borrow().is_some() {
            GPUBufferMapState::Mapped
        } else if self.pending_map.borrow().is_some() {
            GPUBufferMapState::Pending
        } else {
            GPUBufferMapState::Unmapped
        })
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpubuffer-mapasync
    pub(crate) fn map_async(
        this: &Ref<Self>,
        cx: &BrandedCallContext<'_>,
        promise: StoredPromise,
        mode: u32,
        offset: u64,
        size: Option<u64>,
    ) -> WebIdlResult<()> {
        let refused = |message: &str| {
            this.object.device().validation_error(message);
            Err(dom_exception("OperationError", message))
        };
        if this.map_state(cx)? != GPUBufferMapState::Unmapped {
            return refused("The buffer is mapped already, or will be");
        }
        if mode != READ && mode != WRITE {
            return refused("A buffer is mapped for reading or for writing");
        }
        let size = size.unwrap_or(this.size.saturating_sub(offset));
        this.pending_map.replace(Some(PromiseRoot::new(promise)));
        let map = this.map_count.get() + 1;
        this.map_count.set(map);
        let device = this.object.device();
        // NB: The root of the promise does not keep the buffer alive, which script can only reach through itself.
        let buffer = libjs_rust::api::CellRoot::new(*this);
        device.request_for_promise(
            promise,
            |request| Message::MapBuffer {
                request,
                device: device.id(),
                buffer: this.object.id(),
                write: mode == WRITE,
                offset,
                size,
            },
            move |vm, _, promise, answer| {
                let buffer = buffer.cell();
                // Whoever gave the mapping up has rejected the promise.
                if buffer.map_count.get() != map || buffer.pending_map.take().is_none() {
                    return;
                }
                match answer {
                    Some(Answer::Mapped(_, Ok(Bytes { bytes, .. }))) => {
                        buffer.mapping.replace(Some(Mapping {
                            start: offset,
                            end: offset + size,
                            is_for_writing: mode == WRITE,
                            content: Some(bytes),
                        }));
                        promise.resolve(vm, ());
                    }
                    Some(Answer::Mapped(_, Err(message))) => {
                        promise.reject_with_exception(vm, dom_exception("OperationError", &message));
                    }
                    _ => promise.reject_with_exception(vm, dom_exception("AbortError", "The device is lost")),
                }
            },
        );
        Ok(())
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpubuffer-getmappedrange
    pub(crate) fn get_mapped_range(
        &self,
        cx: &BrandedCallContext<'_>,
        offset: u64,
        size: Option<u64>,
    ) -> WebIdlResult<Gc<ArrayBuffer>> {
        let refused = |message: &str| Err(dom_exception("OperationError", message));
        let size = size.unwrap_or(self.size.saturating_sub(offset));
        let mapping = self.mapping.borrow();
        let Some(mapping) = &*mapping else {
            return refused("The buffer is not mapped");
        };
        if offset % 8 != 0 {
            return refused("The offset of a mapped range must be a multiple of 8");
        }
        if size % 4 != 0 {
            return refused("The size of a mapped range must be a multiple of 4");
        }
        let end = offset.checked_add(size);
        if offset < mapping.start || end.is_none_or(|end| end > mapping.end) {
            return refused("The range is not in what is mapped");
        }
        let overlaps = |range: &MappedRange| {
            size > 0 && range.size > 0 && offset < range.offset + range.size && range.offset < offset + size
        };
        if self.mapped_ranges.borrow().iter().any(overlaps) {
            return refused("The range overlaps another one");
        }

        let (vm, realm) = (cx.vm(), cx.realm());
        let array_buffer = match &mapping.content {
            Some(content) => {
                let start = (offset - mapping.start) as usize;
                let Some(bytes) = content.get(start..start + size as usize) else {
                    return refused("The device is lost");
                };
                ArrayBuffer::create_from_bytes(vm, realm, bytes, ArrayBufferShared::No)
            }
            None => ArrayBuffer::create(vm, realm, size as usize, ArrayBufferShared::No)?,
        };
        array_buffer.set_detach_key(detach_key(vm));
        self.mapped_ranges.borrow_mut(vm).push(MappedRange {
            offset,
            size,
            array_buffer,
        });
        Ok(array_buffer)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpubuffer-unmap
    pub(crate) fn unmap(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        self.end_mapping(cx.vm());
        Ok(())
    }

    fn end_mapping(&self, vm: &Vm) {
        // 1. If this.[[pending_map]] is not null, reject it with an AbortError.
        let pending = self.pending_map.take();
        // 2. If this.[[mapping]] is null, return.
        let mapping = self.mapping.take();
        if pending.is_none() && mapping.is_none() {
            return;
        }
        // 3. For each ArrayBuffer of the mapping, detach it.
        let mut written = Vec::new();
        loop {
            let Some(range) = self.mapped_ranges.borrow_mut(vm).pop() else {
                break;
            };
            if mapping.as_ref().is_some_and(|mapping| mapping.is_for_writing) {
                let mut bytes = vec![0; range.size as usize];
                range.array_buffer.copy_to(0, &mut bytes);
                written.push(Bytes {
                    offset: range.offset,
                    bytes,
                });
            }
            let detached = detach_array_buffer(vm, range.array_buffer, Some(detach_key(vm)));
            debug_assert!(detached.is_ok());
        }
        // 4. What was written is in the buffer for what comes after on the queue.
        let device = self.object.device();
        device.send(&Message::UnmapBuffer {
            device: device.id(),
            buffer: self.object.id(),
            written,
        });
        if let Some(pending) = pending {
            pending
                .promise()
                .reject_with_exception(vm, dom_exception("AbortError", "The buffer was unmapped"));
        }
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpubuffer-destroy
    pub(crate) fn destroy(&self, cx: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        self.end_mapping(cx.vm());
        self.object.device().send(&Message::DestroyBuffer(self.object.id()));
        Ok(())
    }
}
