/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! WebGPU, https://gpuweb.github.io/gpuweb/, between a page and the process that owns the graphics device. The page
//! names its objects itself and sends what should happen to them, and only hears back where the specification lets it
//! wait. wgpu checks and runs it all.

#[cfg(feature = "client")]
pub mod client;
#[cfg(feature = "client")]
#[allow(clippy::all, clippy::pedantic, unused_imports, non_camel_case_types)]
mod ipc_types {
    pub use libcore_rust::anonymous_buffer::AnonymousBuffer as Core_AnonymousBuffer;
    include!(concat!(env!("OUT_DIR"), "/WebGPUServerEndpoint.rs"));
    include!(concat!(env!("OUT_DIR"), "/WebGPUClientEndpoint.rs"));
}
#[cfg(feature = "server")]
mod external_textures;
pub mod messages;
pub mod names;
#[cfg(feature = "server")]
pub mod server;
pub mod wire;

// For whoever makes or reads the messages.
pub use {wgpu_core, wgpu_types};
