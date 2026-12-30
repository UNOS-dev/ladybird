/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! The script of the app that embeds the page, and what the two send each other, see HTML/AppScript.h.

use core::cell::RefCell;
use core::ffi::c_void;
use core::mem::ManuallyDrop;
use std::collections::HashMap;

use ak::{Span, Utf16String};
use libjs_rust::api::{
    CellRoot, EmbedderCell, EmbedderClass, EmbedderValue, Gc, MarkedVec, NativeFunction, PrimitiveString, PropertyKey,
    Realm, Root, ThrowCompletionOr, Trace, Value, Vm, call,
};

use crate::bindings::cpp_cell::{LentCppCell, cpp_class};
use crate::bindings::environment_settings_object::{CppEnvironmentSettingsObject, current_settings_object};
use crate::bindings::interface::with_temporary_execution_context;
use crate::html::environments::{clean_up_after_running_script, prepare_to_run_script};
use crate::html::exception_reporting::{OmitError, report_an_exception};
use crate::html::navigator::set_maximum_touch_points;
use crate::html::running_scripts::{json_of_result, run_a_classic_script};
use crate::infra::json::utf16_string_of_utf8;
use crate::webdriver::bidi::{create_function_body_script, create_script};

unsafe extern "C" {
    /// Sends the text to the app for the document of the settings object, and waits for the answer. Returns whether
    /// there is one, and writes it as a string that the caller owns.
    fn web_app_script_ask(settings: *mut c_void, text: usize, answer: *mut usize) -> bool;
    fn web_app_script_tell(settings: *mut c_void, text: usize);
}

/// The callback that a document's app script listens with.
#[derive(Trace)]
struct Listener {
    callback: Value,
}

static LISTENER_CLASS: EmbedderClass<Listener> = EmbedderClass::new("AppScriptListener");

impl EmbedderValue for Listener {
    const CLASS: &'static EmbedderClass<Self> = &LISTENER_CLASS;
}

thread_local! {
    // NB: Keyed by the address of the settings object, whose listener goes as its document is unloaded. The roots are
    //     not dropped when the thread exits, after its heap.
    static LISTENERS: ManuallyDrop<RefCell<HashMap<usize, CellRoot<EmbedderCell<Listener>>>>> =
        ManuallyDrop::new(RefCell::new(HashMap::new()));
}

fn create_function(
    vm: &Vm,
    realm: Gc<Realm>,
    steps: impl Fn(&Vm, &()) -> ThrowCompletionOr<Value> + 'static,
) -> Value {
    let function = NativeFunction::create(
        vm,
        (),
        steps,
        1,
        const { &PropertyKey::from_constant_string("") },
        Some(realm),
        None,
        None,
    );
    Value::from_object(function)
}

fn ask(vm: &Vm, _: &()) -> ThrowCompletionOr<Value> {
    let text = vm.argument(0).to_utf16_string(vm)?;
    // NB: The current realm is that of the function, whoever calls it.
    let settings = current_settings_object(vm);
    let mut answer = 0;
    // SAFETY: The settings object is live, the text is lent for the call, and the answer outlives it.
    let answered = unsafe { web_app_script_ask(settings.as_ptr(), text.raw_identity(), &raw mut answer) };
    if !answered {
        return Ok(Value::NULL);
    }
    // SAFETY: LibWeb writes an owned string where there is an answer.
    let answer = unsafe { Utf16String::from_raw_owned(answer) };
    Ok(Value::from_string(PrimitiveString::create(vm, answer)))
}

fn tell(vm: &Vm, _: &()) -> ThrowCompletionOr<Value> {
    let text = vm.argument(0).to_utf16_string(vm)?;
    let settings = current_settings_object(vm);
    // SAFETY: The settings object is live, and the text is lent for the call.
    unsafe { web_app_script_tell(settings.as_ptr(), text.raw_identity()) };
    Ok(Value::UNDEFINED)
}

fn listen(vm: &Vm, _: &()) -> ThrowCompletionOr<Value> {
    let callback = vm.argument(0);
    let key = current_settings_object(vm).as_ptr() as usize;
    if callback.is_function() {
        let listener = CellRoot::new(LISTENER_CLASS.allocate(vm, |_| Listener { callback }));
        LISTENERS.with(|listeners| listeners.borrow_mut().insert(key, listener));
    } else {
        LISTENERS.with(|listeners| listeners.borrow_mut().remove(&key));
    }
    Ok(Value::UNDEFINED)
}

/// Calls the function with the arguments, as script of the settings object, and reports what it throws.
fn call_and_report(vm: &Vm, settings: &CppEnvironmentSettingsObject, function: Value, arguments: &[Value]) {
    prepare_to_run_script(vm, settings);
    let status = call(vm, function, Value::NULL, arguments);
    clean_up_after_running_script(vm, settings);
    if let Err(throw) = status {
        report_an_exception(vm, settings.global_object(), throw.value(), None, OmitError::No, None);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn web_app_script_run(
    settings: &LentCppCell<cpp_class::EnvironmentSettingsObject>,
    source: Span<'_, u8>,
) {
    let vm = settings.vm();
    let settings = CppEnvironmentSettingsObject::from_lent(settings);
    let realm = settings.realm();
    let script = create_function_body_script(vm, source.as_slice(), &settings);
    with_temporary_execution_context(realm, || {
        let Ok(function) = run_a_classic_script(vm, script.non_null(), false, None) else {
            return;
        };
        let function = Root::new(vm, function);
        if !function.value().is_function() {
            return;
        }
        let arguments = MarkedVec::new(vm);
        arguments.push(create_function(vm, realm, ask));
        arguments.push(create_function(vm, realm, tell));
        arguments.push(create_function(vm, realm, listen));
        call_and_report(vm, &settings, function.value(), &arguments.values());
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn web_app_script_forget(settings: &LentCppCell<cpp_class::EnvironmentSettingsObject>) {
    let key = CppEnvironmentSettingsObject::from_lent(settings).as_ptr() as usize;
    LISTENERS.with(|listeners| listeners.borrow_mut().remove(&key));
}

/// # Safety
/// The text must be a string that is lent for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn web_app_script_deliver(
    settings: &LentCppCell<cpp_class::EnvironmentSettingsObject>,
    text: usize,
) {
    let vm = settings.vm();
    let settings = CppEnvironmentSettingsObject::from_lent(settings);
    let key = settings.as_ptr() as usize;
    let callback = LISTENERS.with(|listeners| listeners.borrow().get(&key).map(|listener| listener.cell().callback));
    let Some(callback) = callback else {
        return;
    };
    let callback = Root::new(vm, callback);
    // SAFETY: The caller lends the string.
    let text = unsafe { Utf16String::from_raw_borrowed(text) };
    with_temporary_execution_context(settings.realm(), || {
        let text = Root::new(vm, Value::from_string(PrimitiveString::create(vm, text)));
        call_and_report(vm, &settings, callback.value(), &[text.value()]);
    });
}

/// The JSON of what the source evaluates to, as a string that the caller owns.
#[unsafe(no_mangle)]
pub extern "C" fn web_app_script_evaluate(
    settings: &LentCppCell<cpp_class::EnvironmentSettingsObject>,
    source: Span<'_, u8>,
) -> usize {
    let vm = settings.vm();
    let settings = CppEnvironmentSettingsObject::from_lent(settings);
    let script = create_script(vm, utf16_string_of_utf8(source), &settings);
    let json = match run_a_classic_script(vm, script.non_null(), false, None) {
        Ok(value) => {
            let value = Root::new(vm, value);
            json_of_result(vm, &settings, value.value())
        }
        Err(_) => Utf16String::from_utf8("null"),
    };
    json.into_raw()
}

#[unsafe(no_mangle)]
pub extern "C" fn web_app_script_set_maximum_touch_points(count: i32) {
    set_maximum_touch_points(count);
    libweb_rust::set_points_with_fingers(count > 0);
}
