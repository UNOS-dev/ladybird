/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#pragma once

#include <AK/Utf16View.h>
#include <LibGC/Ptr.h>
#include <LibWeb/Forward.h>

namespace Web::ViewTransition {

// The element that stands for the view transition pseudo-element of `originating_element` with the selector given, while
// a transition shows it.
GC::Ptr<DOM::Element> element_of_pseudo_element(DOM::Element& originating_element, Utf16View serialization);

}
