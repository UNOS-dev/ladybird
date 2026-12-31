/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#pragma once

#include <LibGfx/Forward.h>
#include <LibWeb/Bindings/GPUCanvasContext.h>
#include <LibWeb/Bindings/RustInterface.h>
#include <LibWeb/Export.h>
#include <LibWeb/Forward.h>

namespace Web::WebGPU {

// https://gpuweb.github.io/gpuweb/#canvas-context
// The C++ side of a GPUCanvasContext, which is implemented in Rust (Libraries/LibWeb/Bindings/Rust/src/web_gpu): what
// the painting and readback of its canvas read.
class WEB_API GPUCanvasContext final : public Bindings::RustInterfaceCell {
    WEB_RUST_INTERFACE(GPUCanvasContext, gpu_canvas_context)

public:
    // What the canvas shows, which stays valid until that changes; null while the canvas is transparent.
    Gfx::DecodedImageFrame const* picture() const;

    // Waits until picture() has everything that the page has drawn so far.
    void bring_up_to_date();

    // Has the picture that the page drew come to the canvas, and gives the page a new texture for the next one.
    void update_the_rendering();

    void canvas_size_changed();
};

}
