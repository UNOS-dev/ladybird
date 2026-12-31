import_rust_crate(MANIFEST_PATH Rust/Cargo.toml CRATE_NAME webgpu_service FEATURES allocator)
target_link_libraries(webgpu_service INTERFACE LibCore LibIPC)

add_executable(WebGPU main.cpp)

if (LINUX)
    target_sources(WebGPU PRIVATE SandboxLinux.cpp)
elseif (APPLE)
    target_sources(WebGPU PRIVATE SandboxMacOS.cpp)
endif()

target_include_directories(WebGPU PRIVATE ${LADYBIRD_SOURCE_DIR}/Services/)
target_link_libraries(WebGPU PRIVATE LibCore LibMain LibSandbox webgpu_service)

if (WIN32)
    target_link_libraries(WebGPU PRIVATE bcrypt advapi32 dbghelp d3dcompiler)
    ladybird_windows_bin(WebGPU CONSOLE)
endif()

set_target_properties(WebGPU PROPERTIES OUTPUT_NAME ladybird-webgpu)
ladybird_sign_helper_process(WebGPU)
