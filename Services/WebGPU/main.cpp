/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include <LibCore/ArgsParser.h>
#include <LibCore/CrashHandler.h>
#include <LibCore/Environment.h>
#include <LibCore/InheritedHandles.h>
#include <LibCore/Process.h>
#include <LibCore/System.h>
#include <LibMain/Main.h>
#include <WebGPU/Sandbox.h>

// Serves the page's process that the Browser hands the other end of the connection to, until it is gone.
extern "C" int web_gpu_run(ReadonlyBytes mach_server_name);

ErrorOr<int> ladybird_main(Main::Arguments arguments)
{
#if !defined(AK_OS_WINDOWS)
    MUST(Core::System::signal(SIGPIPE, SIG_IGN));
#endif

    int crash_report_fd = -1;
    StringView mach_server_name;
    bool wait_for_debugger = false;
    bool disable_sandbox = false;

    Core::ArgsParser args_parser;
    args_parser.add_option(crash_report_fd, "Descriptor for anonymous crash diagnostics", "crash-report-fd", 0, "fd");
    args_parser.add_option(mach_server_name, "Mach server name", "mach-server-name", 0, "mach_server_name");
    args_parser.add_option(wait_for_debugger, "Wait for debugger", "wait-for-debugger");
    args_parser.add_option(disable_sandbox, "Disable process sandboxing", "disable-sandbox");
    args_parser.parse(arguments);

#if defined(AK_OS_WINDOWS)
    if (auto crash_report = Core::take_inherited_handle("crash-report"sv); !crash_report.is_error()) {
        if (auto result = Core::CrashHandler::initialize(crash_report.value()); result.is_error())
            warnln("Could not install crash report handler: {}", result.error());
        (void)crash_report.release_value().release();
    }
#else
    if (crash_report_fd >= 0) {
        if (auto result = Core::CrashHandler::initialize(crash_report_fd); result.is_error())
            warnln("Could not install crash report handler: {}", result.error());
    }
#endif

#if !defined(AK_OS_WINDOWS)
    // A system whose only Vulkan driver draws in software may keep it from the rest of the browser, which draws better
    // without Vulkan then, and name it for this process alone.
    if (auto driver_files = Core::Environment::get("LADYBIRD_WEBGPU_DRIVER_FILES"sv); driver_files.has_value()) {
        TRY(Core::Environment::set("VK_DRIVER_FILES"sv, *driver_files, Core::Environment::Overwrite::Yes));
        TRY(Core::Environment::unset("VK_LOADER_DRIVERS_SELECT"sv));
    }
#endif

    if (wait_for_debugger)
        Core::Process::wait_for_debugger_and_break();

#if defined(AK_OS_LINUX)
    if (!disable_sandbox)
        TRY(WebGPU::restrict_filesystem());
#endif

    if (!disable_sandbox)
        TRY(WebGPU::apply_sandbox(mach_server_name));

    return web_gpu_run(mach_server_name.bytes());
}
