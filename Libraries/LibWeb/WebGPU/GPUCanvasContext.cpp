/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include <LibGfx/DecodedImageFrame.h>
#include <LibWeb/HTML/HTMLCanvasElement.h>
#include <LibWeb/WebGPU/GPUCanvasContext.h>

namespace Web::WebGPU {

extern "C" {
// Defined in Bindings/Rust/src/html/exports.rs.
Gfx::DecodedImageFrame const* web_gpu_canvas_context_picture(void const* context);
void web_gpu_canvas_context_bring_up_to_date(void* context);
void web_gpu_canvas_context_update_the_rendering(void* context);
void web_gpu_canvas_context_canvas_size_changed(void* context);

void web_gpu_canvas_picture_changed(void* canvas_host);
}

Gfx::DecodedImageFrame const* GPUCanvasContext::picture() const
{
    return web_gpu_canvas_context_picture(this);
}

void GPUCanvasContext::bring_up_to_date()
{
    web_gpu_canvas_context_bring_up_to_date(this);
}

void GPUCanvasContext::update_the_rendering()
{
    web_gpu_canvas_context_update_the_rendering(this);
}

void GPUCanvasContext::canvas_size_changed()
{
    web_gpu_canvas_context_canvas_size_changed(this);
}

void web_gpu_canvas_picture_changed(void* canvas_host)
{
    static_cast<HTML::HTMLCanvasElement&>(*static_cast<HTML::CanvasHost*>(canvas_host)).did_change_canvas_picture();
}

}
