/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#pragma once

#include <AK/Error.h>
#include <AK/Function.h>
#include <LibIPC/TransportHandle.h>
#include <LibWeb/Export.h>

namespace Web::WebGPU {

// Asks the Browser for a new process that owns the graphics devices of this agent.
using TransportFactory = Function<ErrorOr<IPC::TransportHandle>()>;

// For the agent of this thread. An agent that goes away sets none, which ends its process.
WEB_API void set_transport_factory(TransportFactory);

}
