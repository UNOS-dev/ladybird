/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! https://gpuweb.github.io/gpuweb/
//!
//! The graphics device belongs to a process of its own, which these objects ask to do what script asks of them, see
//! LibWebGPU.

mod descriptions;
mod external_image;
pub(crate) mod gpu;
pub(crate) mod gpu_adapter;
pub(crate) mod gpu_adapter_info;
pub(crate) mod gpu_bind_group;
pub(crate) mod gpu_bind_group_layout;
pub(crate) mod gpu_buffer;
pub(crate) mod gpu_canvas_context;
pub(crate) mod gpu_command_buffer;
pub(crate) mod gpu_command_encoder;
pub(crate) mod gpu_compilation_info;
pub(crate) mod gpu_compilation_message;
pub(crate) mod gpu_compute_pass_encoder;
pub(crate) mod gpu_compute_pipeline;
pub(crate) mod gpu_device;
pub(crate) mod gpu_device_lost_info;
pub(crate) mod gpu_error;
pub(crate) mod gpu_external_texture;
pub(crate) mod gpu_internal_error;
pub(crate) mod gpu_out_of_memory_error;
pub(crate) mod gpu_pipeline_error;
pub(crate) mod gpu_pipeline_layout;
pub(crate) mod gpu_query_set;
pub(crate) mod gpu_queue;
pub(crate) mod gpu_render_bundle;
pub(crate) mod gpu_render_bundle_encoder;
pub(crate) mod gpu_render_pass_encoder;
pub(crate) mod gpu_render_pipeline;
pub(crate) mod gpu_sampler;
pub(crate) mod gpu_shader_module;
pub(crate) mod gpu_supported_features;
pub(crate) mod gpu_supported_limits;
pub(crate) mod gpu_texture;
pub(crate) mod gpu_texture_view;
#[allow(
    dead_code,
    reason = "the dictionaries have all that WebGPU knows, some of which is only advice"
)]
pub(crate) mod gpu_types;
pub(crate) mod gpu_uncaptured_error_event;
pub(crate) mod gpu_validation_error;
mod objects;
mod recording;
pub(crate) mod wgsl_language_features;
