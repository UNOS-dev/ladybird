/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

use std::env;
use std::error::Error;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    if env::var_os("CARGO_FEATURE_CLIENT").is_none() {
        println!("cargo:rerun-if-changed=build.rs");
        return Ok(());
    }
    let service = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("../../../Services/WebGPU");
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    ladybird_build_support::generate_ipc_rust_modules(["WebGPUServer", "WebGPUClient"].map(|endpoint| {
        (
            service.join(format!("{endpoint}.ipc")),
            out_dir.join(format!("{endpoint}Endpoint.rs")),
        )
    }))
}
