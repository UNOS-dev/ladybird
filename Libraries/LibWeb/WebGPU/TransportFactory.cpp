/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include <AK/NeverDestroyed.h>
#include <LibIPC/TransportHandleFFI.h>
#include <LibWeb/WebGPU/TransportFactory.h>

namespace Web::WebGPU {

// A connection serves the thread that made it, so each agent has one of its own.
static thread_local NeverDestroyed<TransportFactory> s_transport_factory;

extern "C" void web_gpu_forget_client_of_this_thread();

void set_transport_factory(TransportFactory factory)
{
    *s_transport_factory = move(factory);
    if (!*s_transport_factory)
        web_gpu_forget_client_of_this_thread();
}

// Hands the transport to receive() before returning, or nothing if the Browser launched no process.
extern "C" void web_gpu_request_transport(void* receiver, void (*receive)(void* receiver, LadybirdIPCTransportHandle handle));
extern "C" void web_gpu_request_transport(void* receiver, void (*receive)(void* receiver, LadybirdIPCTransportHandle handle))
{
    if (!*s_transport_factory)
        return;
    auto handle = (*s_transport_factory)();
    if (handle.is_error())
        return;
    auto result = handle.value().hand_over_to_rust([&](LadybirdIPCTransportHandle ffi_handle) {
        receive(receiver, ffi_handle);
    });
    if (result.is_error())
        dbgln("WebGPU: Unable to hand the transport over: {}", result.error());
}

}
