/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUSupportedFeatures, https://gpuweb.github.io/gpuweb/#gpusupportedfeatures

use super::gpu_types::GPUFeatureName;
use super::objects::feature_flag;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::setlike::{Setlike, WorldEntries};
use crate::bindings::world::BrandedCallContext;
use libjs_rust::api::{Gc, PrimitiveString, Set, Trace, Value, Vm};
use libwebgpu_rust::wgpu_types as wgt;

// https://gpuweb.github.io/gpuweb/#gpusupportedfeatures
#[derive(Trace)]
pub(crate) struct GPUSupportedFeatures {
    #[gc(untraced)]
    features: Vec<GPUFeatureName>,
    set_entries: WorldEntries<Set>,
}

impl Wrappable for GPUSupportedFeatures {}

impl GPUSupportedFeatures {
    /// Those of the features that WebGPU has a name for.
    pub(super) fn create(vm: &Vm, features: wgt::Features) -> Ref<Self> {
        allocate(vm, |_| Self {
            features: GPUFeatureName::ALL
                .into_iter()
                .filter(|&name| feature_flag(name).is_some_and(|flag| features.contains(flag)))
                .collect(),
            set_entries: WorldEntries::default(),
        })
    }

    pub(super) fn has(&self, name: GPUFeatureName) -> bool {
        self.features.contains(&name)
    }
}

impl Setlike for GPUSupportedFeatures {
    fn set_entries(&self, cx: &BrandedCallContext<'_>) -> Gc<Set> {
        self.set_entries.get_or_create(cx, || {
            let set = Set::create(cx.vm(), cx.realm());
            for feature in &self.features {
                let word = PrimitiveString::create_from_utf8(cx.vm(), feature.word());
                set.set_add(cx.vm(), Value::from_string(word));
            }
            set
        })
    }

    fn set_entries_size(&self) -> usize {
        self.features.len()
    }

    fn set_entries_contain(&self, value: Value) -> bool {
        let value = value.as_string();
        let value = value.utf16_string_in_place().to_utf16();
        self.features
            .iter()
            .any(|feature| feature.word().encode_utf16().eq(value.iter().copied()))
    }
}
