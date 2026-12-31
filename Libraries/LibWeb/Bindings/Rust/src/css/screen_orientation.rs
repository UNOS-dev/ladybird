/*
 * Copyright (c) 2024, Shannon Booth <shannon@serenityos.org>
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! ScreenOrientation, https://w3c.github.io/screen-orientation/#screenorientation-interface

use core::cell::Cell;
use core::ffi::c_void;
use core::ptr::NonNull;

use ak::Utf16String;
use libjs_rust::api::{Gc, Realm, Trace, Vm};

use crate::bindings::cpp_cell::{CppCell, LentCppCell, cpp_class};
use crate::bindings::event_target::{CppEventTarget, GetTheParent};
use crate::bindings::global_object::CppWindow;
use crate::bindings::interface::{Ref, Wrappable, allocate, with_temporary_execution_context};
use crate::bindings::world::{self, BrandedCallContext};
use crate::bindings::{Exception, WebIdlResult};
use crate::css::screen::screen_is_upright;
use crate::dom::event::Event;
use crate::html::navigator::device_has_touch_screen;
use crate::html::window_or_worker_global_scope::global_scope_objects;

/// The enumeration OrientationType of CSS/ScreenOrientation.idl.
#[derive(Clone, Copy, Eq, PartialEq)]
#[expect(dead_code, reason = "the type attribute only tells upright from wide")]
pub(crate) enum OrientationType {
    PortraitPrimary,
    PortraitSecondary,
    LandscapePrimary,
    LandscapeSecondary,
}

/// The enumeration OrientationLockType of CSS/ScreenOrientation.idl.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum OrientationLockType {
    Any,
    Natural,
    Landscape,
    Portrait,
    PortraitPrimary,
    PortraitSecondary,
    LandscapePrimary,
    LandscapeSecondary,
}

// https://w3c.github.io/screen-orientation/#screenorientation-interface
#[derive(Trace)]
pub(crate) struct ScreenOrientation {
    event_target: CppEventTarget,
    realm: Gc<Realm>,
    window: CppCell,
    /// Whether the screen was upright when script was last told.
    was_upright: Cell<bool>,
}

impl Wrappable for ScreenOrientation {
    fn relevant_realm(&self) -> Option<Gc<Realm>> {
        Some(self.realm)
    }

    fn cpp_parent(&self) -> Option<NonNull<c_void>> {
        self.event_target.as_cpp_parent()
    }
}

impl GetTheParent for ScreenOrientation {
    fn get_the_parent(&self) -> Option<CppEventTarget> {
        None
    }
}

impl ScreenOrientation {
    pub(crate) fn create(vm: &Vm, realm: Gc<Realm>, window: CppCell) -> Ref<Self> {
        let object = allocate(vm, |_| ScreenOrientation {
            event_target: CppEventTarget::new(),
            realm,
            was_upright: Cell::new(screen_is_upright(&window)),
            window,
        });
        object.event_target.set_owner(object);
        object
    }

    // https://w3c.github.io/screen-orientation/#lock-method
    pub(crate) fn lock<'w>(
        &self,
        _: &mut BrandedCallContext<'w>,
        _: OrientationLockType,
    ) -> WebIdlResult<world::Promise<'w>> {
        Err(Exception::Dom(
            "NotSupportedError",
            Utf16String::from_utf8("FIXME: ScreenOrientation::lock() is not implemented"),
        ))
    }

    // https://w3c.github.io/screen-orientation/#unlock-method
    pub(crate) fn unlock(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<()> {
        // FIXME: Implement this.
        Ok(())
    }

    // https://w3c.github.io/screen-orientation/#type-attribute
    pub(crate) fn r#type(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<OrientationType> {
        // FIXME: Tell the secondary orientations from the primary ones. The shape of the screen is all that we know of it.
        Ok(if screen_is_upright(&self.window) {
            OrientationType::PortraitPrimary
        } else {
            OrientationType::LandscapePrimary
        })
    }

    // https://w3c.github.io/screen-orientation/#angle-attribute
    pub(crate) fn angle(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<u16> {
        // NB: We take a screen for fingers to be a phone's, which is upright by nature, and any other to be wide.
        Ok(if device_has_touch_screen() != screen_is_upright(&self.window) {
            90
        } else {
            0
        })
    }
}

/// Fires the change event at the ScreenOrientation of the window, if the screen turned since script was last told.
/// https://w3c.github.io/screen-orientation/#dfn-screen-orientation-change-steps
// NB: The event loop runs this with each rendering update, which a hidden document has none of, so that one hears of the
//     turn once it is shown.
#[unsafe(no_mangle)]
pub extern "C" fn web_rust_window_run_screen_orientation_change_steps(window: &LentCppCell<cpp_class::Window>) {
    let vm = window.vm();
    let realm = CppWindow::from_lent(window).realm();
    let Some(orientation) = global_scope_objects(vm, realm)
        .screen
        .get()
        .and_then(|screen| screen.orientation_if_any())
    else {
        return;
    };
    let is_upright = screen_is_upright(&orientation.window);
    if orientation.was_upright.replace(is_upright) == is_upright {
        return;
    }
    with_temporary_execution_context(realm, || {
        orientation
            .event_target
            .dispatch_event(Event::create(realm, "change", false, false, false));
    });
}
