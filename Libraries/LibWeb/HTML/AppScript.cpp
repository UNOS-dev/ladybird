/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include <LibURL/URL.h>
#include <LibWeb/DOM/Document.h>
#include <LibWeb/HTML/AppScript.h>
#include <LibWeb/HTML/EventLoop/EventLoop.h>
#include <LibWeb/HTML/Navigable.h>
#include <LibWeb/HTML/Scripting/Environments.h>
#include <LibWeb/HTML/Window.h>
#include <LibWeb/Page/Page.h>

namespace Web::HTML {

// NB: Defined in Bindings/Rust/src/html/app_script.rs, which calls the two functions below.
extern "C" {
void web_app_script_run(EnvironmentSettingsObject&, ReadonlyBytes source);
void web_app_script_forget(EnvironmentSettingsObject&);
void web_app_script_deliver(EnvironmentSettingsObject&, FlatPtr text);
FlatPtr web_app_script_evaluate(EnvironmentSettingsObject&, ReadonlyBytes source);
void web_app_script_set_maximum_touch_points(i32);

bool web_app_script_ask(EnvironmentSettingsObject&, FlatPtr text, FlatPtr* answer);
void web_app_script_tell(EnvironmentSettingsObject&, FlatPtr text);
}

static GC::Ptr<DOM::Document> calling_document(EnvironmentSettingsObject& settings)
{
    auto* window = as_if<Window>(settings.global_object_impl());
    if (!window || !window->associated_document().navigable() || !window->associated_document().optional_id().has_value())
        return nullptr;
    return window->associated_document();
}

bool web_app_script_ask(EnvironmentSettingsObject& settings, FlatPtr text, FlatPtr* answer)
{
    *answer = 0;
    auto document = calling_document(settings);
    // NB: A document that unloads must not keep the navigation waiting for the app.
    if (!document || main_thread_event_loop().termination_nesting_level() > 0)
        return false;
    auto result = document->page().ask_app(document->id(), Utf16String::from_raw(text));
    if (!result.has_value())
        return false;
    *answer = result.release_value().to_raw_leaked();
    return true;
}

void web_app_script_tell(EnvironmentSettingsObject& settings, FlatPtr text)
{
    if (auto document = calling_document(settings))
        document->page().client().page_did_call_app(0, document->id(), Utf16String::from_raw(text));
}

void run_app_script(DOM::Document& document)
{
    if (auto const& source = document.page().app_script(); source.has_value() && document.navigable())
        web_app_script_run(document.relevant_settings_object(), source->bytes());
}

void forget_app_script(DOM::Document& document)
{
    if (document.page().app_script().has_value())
        web_app_script_forget(document.relevant_settings_object());
}

void deliver_to_app_script(DOM::Document& document, Utf16String const& text)
{
    web_app_script_deliver(document.relevant_settings_object(), text.raw_identity());
}

Utf16String evaluate_for_app(DOM::Document& document, String const& source)
{
    return Utf16String::adopt_raw(web_app_script_evaluate(document.relevant_settings_object(), source.bytes()));
}

void set_maximum_touch_points(i32 count)
{
    web_app_script_set_maximum_touch_points(count);
}

}
