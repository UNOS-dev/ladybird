/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! WGSLLanguageFeatures, https://gpuweb.github.io/gpuweb/#gpuwgsllanguagefeatures

use libjs_rust::api::{Gc, Set, Trace, Value, Vm};

use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::setlike::{Setlike, WorldEntries};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpuwgsllanguagefeatures
#[derive(Trace)]
pub(crate) struct WGSLLanguageFeatures {
    set_entries: WorldEntries<Set>,
}

impl Wrappable for WGSLLanguageFeatures {}

// FIXME: Say which of the features naga has, once its versions of them are those that the standard has.
impl WGSLLanguageFeatures {
    pub(super) fn create(vm: &Vm) -> Ref<Self> {
        allocate(vm, |_| Self {
            set_entries: WorldEntries::default(),
        })
    }
}

impl Setlike for WGSLLanguageFeatures {
    fn set_entries(&self, cx: &BrandedCallContext<'_>) -> Gc<Set> {
        self.set_entries.get_or_create(cx, || Set::create(cx.vm(), cx.realm()))
    }

    fn set_entries_size(&self) -> usize {
        0
    }

    fn set_entries_contain(&self, _: Value) -> bool {
        false
    }
}
