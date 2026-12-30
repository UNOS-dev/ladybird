/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#pragma once

#include <AK/Forward.h>
#include <AK/Utf16String.h>
#include <LibWeb/Export.h>
#include <LibWeb/Forward.h>

namespace Web::HTML {

// The script of the app that embeds the page. It is the source of a function that every document of the page runs before
// its own scripts, given three functions that only it can reach:
//     ask(text)         sends the text to the app, and waits for its answer, a string or null
//     tell(text)        sends the text to the app
//     listen(callback)  calls the callback with each text that the app sends to this document
// The browser process adds which document it was and the document's origin, and gives an answer to that document alone.
void run_app_script(DOM::Document&);
void forget_app_script(DOM::Document&);

WEB_API void deliver_to_app_script(DOM::Document&, Utf16String const& text);

// The JSON of what the script evaluates to, or "null" if it has none or the script throws.
WEB_API Utf16String evaluate_for_app(DOM::Document&, String const& source);

WEB_API void set_maximum_touch_points(i32);

}
