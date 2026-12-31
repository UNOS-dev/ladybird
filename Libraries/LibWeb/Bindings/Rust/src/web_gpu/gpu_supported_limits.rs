/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! GPUSupportedLimits, https://gpuweb.github.io/gpuweb/#gpusupportedlimits

use libjs_rust::api::{Trace, Vm};
use libwebgpu_rust::wgpu_types as wgt;

use crate::bindings::WebIdlResult;
use crate::bindings::interface::{Ref, Wrappable, allocate};
use crate::bindings::world::BrandedCallContext;

// https://gpuweb.github.io/gpuweb/#gpusupportedlimits
#[derive(Trace)]
pub(crate) struct GPUSupportedLimits {
    #[gc(untraced)]
    limits: wgt::Limits,
}

impl Wrappable for GPUSupportedLimits {}

impl GPUSupportedLimits {
    pub(super) fn create(vm: &Vm, limits: wgt::Limits) -> Ref<Self> {
        allocate(vm, |_| Self { limits })
    }
}

/// Has the attributes and what a device is asked for by their names.
macro_rules! limits {
    ($($attribute:ident $type:ident $limit:ident $name:literal;)*) => {
        impl GPUSupportedLimits {
            $(
                pub(crate) fn $attribute(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<$type> {
                    Ok(self.limits.$limit)
                }
            )*
        }

        /// The place of the limit of a name, and whether a smaller number of it is the better one.
        pub(super) fn with_limit<R>(
            limits: &mut wgt::Limits,
            name: &str,
            steps: impl FnOnce(&mut dyn Limit, bool) -> R,
        ) -> Option<R> {
            match name {
                $($name => Some(steps(&mut limits.$limit, $name.starts_with("min"))),)*
                _ => None,
            }
        }
    };
}

pub(super) trait Limit {
    fn get(&self) -> u64;
    /// The number is one that the limit can have.
    fn set(&mut self, value: u64);
}

impl Limit for u32 {
    fn get(&self) -> u64 {
        (*self).into()
    }

    fn set(&mut self, value: u64) {
        *self = value.try_into().unwrap_or(Self::MAX);
    }
}

impl Limit for u64 {
    fn get(&self) -> u64 {
        *self
    }

    fn set(&mut self, value: u64) {
        *self = value;
    }
}

// NB: wgpu has the same limit for every stage.
limits! {
    max_texture_dimension1d u32 max_texture_dimension_1d "maxTextureDimension1D";
    max_texture_dimension2d u32 max_texture_dimension_2d "maxTextureDimension2D";
    max_texture_dimension3d u32 max_texture_dimension_3d "maxTextureDimension3D";
    max_texture_array_layers u32 max_texture_array_layers "maxTextureArrayLayers";
    max_bind_groups u32 max_bind_groups "maxBindGroups";
    max_bind_groups_plus_vertex_buffers u32 max_bind_groups_plus_vertex_buffers "maxBindGroupsPlusVertexBuffers";
    max_bindings_per_bind_group u32 max_bindings_per_bind_group "maxBindingsPerBindGroup";
    max_dynamic_uniform_buffers_per_pipeline_layout u32 max_dynamic_uniform_buffers_per_pipeline_layout "maxDynamicUniformBuffersPerPipelineLayout";
    max_dynamic_storage_buffers_per_pipeline_layout u32 max_dynamic_storage_buffers_per_pipeline_layout "maxDynamicStorageBuffersPerPipelineLayout";
    max_sampled_textures_per_shader_stage u32 max_sampled_textures_per_shader_stage "maxSampledTexturesPerShaderStage";
    max_samplers_per_shader_stage u32 max_samplers_per_shader_stage "maxSamplersPerShaderStage";
    max_storage_buffers_per_shader_stage u32 max_storage_buffers_per_shader_stage "maxStorageBuffersPerShaderStage";
    max_storage_buffers_in_vertex_stage u32 max_storage_buffers_per_shader_stage "maxStorageBuffersInVertexStage";
    max_storage_buffers_in_fragment_stage u32 max_storage_buffers_per_shader_stage "maxStorageBuffersInFragmentStage";
    max_storage_textures_per_shader_stage u32 max_storage_textures_per_shader_stage "maxStorageTexturesPerShaderStage";
    max_storage_textures_in_vertex_stage u32 max_storage_textures_per_shader_stage "maxStorageTexturesInVertexStage";
    max_storage_textures_in_fragment_stage u32 max_storage_textures_per_shader_stage "maxStorageTexturesInFragmentStage";
    max_uniform_buffers_per_shader_stage u32 max_uniform_buffers_per_shader_stage "maxUniformBuffersPerShaderStage";
    max_uniform_buffer_binding_size u64 max_uniform_buffer_binding_size "maxUniformBufferBindingSize";
    max_storage_buffer_binding_size u64 max_storage_buffer_binding_size "maxStorageBufferBindingSize";
    min_uniform_buffer_offset_alignment u32 min_uniform_buffer_offset_alignment "minUniformBufferOffsetAlignment";
    min_storage_buffer_offset_alignment u32 min_storage_buffer_offset_alignment "minStorageBufferOffsetAlignment";
    max_vertex_buffers u32 max_vertex_buffers "maxVertexBuffers";
    max_buffer_size u64 max_buffer_size "maxBufferSize";
    max_vertex_attributes u32 max_vertex_attributes "maxVertexAttributes";
    max_vertex_buffer_array_stride u32 max_vertex_buffer_array_stride "maxVertexBufferArrayStride";
    max_inter_stage_shader_variables u32 max_inter_stage_shader_variables "maxInterStageShaderVariables";
    max_color_attachments u32 max_color_attachments "maxColorAttachments";
    max_color_attachment_bytes_per_sample u32 max_color_attachment_bytes_per_sample "maxColorAttachmentBytesPerSample";
    max_compute_workgroup_storage_size u32 max_compute_workgroup_storage_size "maxComputeWorkgroupStorageSize";
    max_compute_invocations_per_workgroup u32 max_compute_invocations_per_workgroup "maxComputeInvocationsPerWorkgroup";
    max_compute_workgroup_size_x u32 max_compute_workgroup_size_x "maxComputeWorkgroupSizeX";
    max_compute_workgroup_size_y u32 max_compute_workgroup_size_y "maxComputeWorkgroupSizeY";
    max_compute_workgroup_size_z u32 max_compute_workgroup_size_z "maxComputeWorkgroupSizeZ";
    max_compute_workgroups_per_dimension u32 max_compute_workgroups_per_dimension "maxComputeWorkgroupsPerDimension";
}
