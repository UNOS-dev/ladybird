/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUAdapter, https://gpuweb.github.io/gpuweb/#gpuadapter

use core::cell::Cell;

use ak::Utf16String;
use libjs_rust::api::{CellRoot, Gc, Realm, Trace, Vm};
use libwebgpu_rust::client::Handle;
use libwebgpu_rust::messages::{Adapter, Answer, Message};
use libwebgpu_rust::wgpu_core::id::{AdapterId, DeviceId, QueueId};
use libwebgpu_rust::wgpu_types as wgt;

use super::gpu_adapter_info::GPUAdapterInfo;
use super::gpu_device::GPUDevice;
use super::gpu_supported_features::GPUSupportedFeatures;
use super::gpu_supported_limits::{GPUSupportedLimits, with_limit};
use super::gpu_types::GPUDeviceDescriptor;
use super::objects::{dom_exception, feature_flag, label_of, request_for_promise, type_error};
use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::{BrandedCallContext, StoredPromise};

// https://gpuweb.github.io/gpuweb/#gpuadapter
#[derive(Trace)]
pub(crate) struct GPUAdapter {
    realm: Gc<Realm>,
    #[gc(untraced)]
    handle: Handle<AdapterId>,
    #[gc(untraced)]
    available_limits: wgt::Limits,
    /// Whether [[state]] is "consumed".
    #[gc(untraced)]
    is_consumed: Cell<bool>,
    features: Ref<GPUSupportedFeatures>,
    limits: Ref<GPUSupportedLimits>,
    info: Ref<GPUAdapterInfo>,
}

impl Wrappable for GPUAdapter {
    fn relevant_realm(&self) -> Option<Gc<Realm>> {
        Some(self.realm)
    }
}

impl GPUAdapter {
    pub(super) fn create(vm: &Vm, realm: Gc<Realm>, handle: Handle<AdapterId>, adapter: Adapter) -> Ref<Self> {
        let info = GPUAdapterInfo::create(vm, &adapter);
        let features = GPUSupportedFeatures::create(vm, adapter.features);
        let limits = GPUSupportedLimits::create(vm, adapter.limits.clone());
        allocate(vm, |_| Self {
            realm,
            handle,
            available_limits: adapter.limits,
            is_consumed: Cell::new(false),
            features,
            limits,
            info,
        })
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuadapter-features
    pub(crate) fn features(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Ref<GPUSupportedFeatures>> {
        Ok(self.features)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuadapter-limits
    pub(crate) fn limits(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Ref<GPUSupportedLimits>> {
        Ok(self.limits)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuadapter-info
    pub(crate) fn info(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Ref<GPUAdapterInfo>> {
        Ok(self.info)
    }

    /// The limits of a device that needs these.
    fn limits_with(&self, required: Vec<(Utf16String, Option<u64>)>) -> WebIdlResult<wgt::Limits> {
        let refused = |name: &str, why: &str| Err(dom_exception("OperationError", &format!("The limit {name} {why}")));
        let mut limits = wgt::Limits::default();
        let mut available_limits = self.available_limits.clone();
        for (name, value) in required {
            let name = String::from_utf16_lossy(&name.to_utf16());
            let Some(available) = with_limit(&mut available_limits, &name, |limit, _| limit.get()) else {
                // 1. key must be the name of a member of supported limits.
                if value.is_some() {
                    return refused(&name, "is not known");
                }
                continue;
            };
            let Some(value) = value else { continue };
            // NB: As for an alignment that a page asks for, 2 to the 32 is the first number that it can't be.
            let is_minimum = name.starts_with("min");
            if is_minimum && (!value.is_power_of_two() || value >= 1 << 32) {
                return refused(&name, "is not a power of 2");
            }
            // 2. value must be no better than the adapter's.
            if (is_minimum && value < available) || (!is_minimum && value > available) {
                return refused(&name, "is better than the adapter has");
            }
            with_limit(&mut limits, &name, |limit, is_minimum| {
                // The default is what a device has at least.
                let is_better = if is_minimum {
                    value < limit.get()
                } else {
                    value > limit.get()
                };
                if is_better {
                    limit.set(value);
                }
            });
        }
        Ok(limits)
    }

    // https://gpuweb.github.io/gpuweb/#dom-gpuadapter-requestdevice
    pub(crate) fn request_device(
        &self,
        _: &BrandedCallContext<'_>,
        promise: StoredPromise,
        descriptor: GPUDeviceDescriptor,
    ) -> WebIdlResult<()> {
        // The set of values in descriptor.requiredFeatures must be a subset of those in adapter.[[features]], or else a
        // TypeError.
        let mut features = wgt::Features::empty();
        for name in descriptor.required_features {
            match feature_flag(name) {
                Some(flag) if self.features.has(name) => features |= flag,
                _ => {
                    return Err(type_error(&format!(
                        "The adapter does not have the feature {}",
                        name.word()
                    )));
                }
            }
        }
        // All of the requirements of an adapter must be met, or else an OperationError.
        let limits = self.limits_with(descriptor.required_limits)?;
        if self.is_consumed.replace(true) {
            return Err(dom_exception(
                "OperationError",
                "The adapter has given a device already",
            ));
        }

        let client = self.handle.client().clone();
        let device = client.name::<DeviceId>();
        let queue = client.name::<QueueId>();
        let (adapter, device_id, queue_id) = (self.handle.id(), device.id(), queue.id());
        let label = descriptor.parent.label;
        let queue_label = descriptor.default_queue.parent.label;
        let label_for_server = label_of(&label);
        let limits_for_server = Box::new(limits.clone());
        let info = CellRoot::new(self.info);
        request_for_promise(
            &client,
            promise,
            |request| Message::RequestDevice {
                request,
                adapter,
                device: device_id,
                queue: queue_id,
                label: label_for_server,
                features,
                limits: limits_for_server,
            },
            move |vm, realm, promise, answer| {
                let (limits, why_lost) = match answer {
                    Some(Answer::Device(_, Ok(limits))) => (*limits, None),
                    // What asks for a device that can't be had gets one that is lost.
                    answer => {
                        device.was_never_made();
                        queue.was_never_made();
                        let why = match answer {
                            Some(Answer::Device(_, Err(message))) => message,
                            _ => "The graphics process has ended".to_string(),
                        };
                        (limits, Some(why))
                    }
                };
                let device = GPUDevice::create(
                    vm,
                    realm,
                    device,
                    queue,
                    label,
                    queue_label,
                    features,
                    limits,
                    info.cell(),
                );
                promise.resolve(vm, device);
                if let Some(why) = why_lost {
                    GPUDevice::lose(vm, device, false, &why);
                }
            },
        );
        Ok(())
    }
}
