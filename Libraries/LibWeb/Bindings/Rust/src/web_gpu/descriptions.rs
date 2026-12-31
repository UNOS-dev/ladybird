/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! What the dictionaries of WebGPU/GPUTypes.idl mean to wgpu, with what they name kept on the server until the message
//! with the names has been sent.

use std::any::Any;
use std::borrow::Cow;
use std::num::NonZeroU64;
use std::rc::Rc;

use libwebgpu_rust::messages::{TexelCopyBufferInfo, TexelCopyTextureInfo};
use libwebgpu_rust::wgpu_core::binding_model::{BindGroupEntry, BindingResource, BufferBinding};
use libwebgpu_rust::wgpu_core::command::{
    ComputePassDescriptor, LoadOp, PassChannel, PassTimestampWrites, RenderPassColorAttachment,
    RenderPassDepthStencilAttachment, RenderPassDescriptor, StoreOp,
};
use libwebgpu_rust::wgpu_core::id::TextureViewId;
use libwebgpu_rust::wgpu_core::pipeline::{
    ComputePipelineDescriptor, FragmentState, ProgrammableStageDescriptor, RenderPipelineDescriptor,
    VertexBufferLayout, VertexState,
};
use libwebgpu_rust::wgpu_types as wgt;

use super::gpu_types::{
    GPUBindGroupEntry, GPUBindGroupLayoutEntry, GPUBindingResource, GPUBlendComponent, GPUBufferBindingType, GPUColor,
    GPUColorTargetState, GPUComputePassDescriptor, GPUComputePipelineDescriptor, GPUCullMode, GPUDepthStencilState,
    GPUExtent3D, GPULoadOp, GPUOrigin2D, GPUOrigin3D, GPUPipelineLayoutOrGPUAutoLayoutMode, GPUProgrammableStage,
    GPURenderPassColorAttachment, GPURenderPassDepthStencilAttachment, GPURenderPassDescriptor,
    GPURenderPipelineDescriptor, GPUSamplerBindingType, GPUStencilFaceState, GPUStorageTextureAccess, GPUStoreOp,
    GPUTexelCopyBufferInfo, GPUTexelCopyBufferLayout, GPUTexelCopyTextureInfo, GPUTextureOrGPUTextureView,
    GPUTextureSampleType, GPUVertexBufferLayout,
};
use super::objects::{Device, label_of, text_of, type_error};
use crate::bindings::WebIdlResult;

/// What stays on the server while a message about it has not been sent.
pub(super) type Kept = Vec<Rc<dyn Any>>;

/// Flags whose unknown bits are those of none, which the server refuses as it does flags that go together badly.
macro_rules! flags {
    ($type:ty, $bits:expr) => {
        <$type>::from_bits($bits).unwrap_or(<$type>::empty())
    };
}
pub(super) use flags;

/// https://gpuweb.github.io/gpuweb/#abstract-opdef-validate-gpuextent3d-shape
pub(super) fn extent(extent: &GPUExtent3D) -> WebIdlResult<wgt::Extent3d> {
    match extent {
        GPUExtent3D::Sequence(numbers) => {
            if numbers.is_empty() || numbers.len() > 3 {
                return Err(type_error("An extent has 1 to 3 numbers"));
            }
            let number = |index: usize| numbers.get(index).copied().unwrap_or(1);
            Ok(wgt::Extent3d {
                width: number(0),
                height: number(1),
                depth_or_array_layers: number(2),
            })
        }
        GPUExtent3D::GPUExtent3DDict(extent) => Ok(wgt::Extent3d {
            width: extent.width,
            height: extent.height,
            depth_or_array_layers: extent.depth_or_array_layers,
        }),
    }
}

/// https://gpuweb.github.io/gpuweb/#abstract-opdef-validate-gpuorigin3d-shape
fn origin(origin: &GPUOrigin3D) -> WebIdlResult<wgt::Origin3d> {
    match origin {
        GPUOrigin3D::Sequence(numbers) => {
            if numbers.len() > 3 {
                return Err(type_error("An origin has at most 3 numbers"));
            }
            let number = |index: usize| numbers.get(index).copied().unwrap_or(0);
            Ok(wgt::Origin3d {
                x: number(0),
                y: number(1),
                z: number(2),
            })
        }
        GPUOrigin3D::GPUOrigin3DDict(origin) => Ok(wgt::Origin3d {
            x: origin.x,
            y: origin.y,
            z: origin.z,
        }),
    }
}

/// https://gpuweb.github.io/gpuweb/#abstract-opdef-validate-gpuorigin2d-shape
pub(super) fn origin_2d(origin: &GPUOrigin2D) -> WebIdlResult<(u32, u32)> {
    match origin {
        GPUOrigin2D::Sequence(numbers) => {
            if numbers.len() > 2 {
                return Err(type_error("An origin in an image has at most 2 numbers"));
            }
            let number = |index: usize| numbers.get(index).copied().unwrap_or(0);
            Ok((number(0), number(1)))
        }
        GPUOrigin2D::GPUOrigin2DDict(origin) => Ok((origin.x, origin.y)),
    }
}

/// https://gpuweb.github.io/gpuweb/#abstract-opdef-validate-gpucolor-shape
pub(super) fn color(color: &GPUColor) -> WebIdlResult<wgt::Color> {
    match color {
        GPUColor::Sequence(numbers) => match numbers[..] {
            [r, g, b, a] => Ok(wgt::Color { r, g, b, a }),
            _ => Err(type_error("A color has 4 numbers")),
        },
        GPUColor::GPUColorDict(color) => Ok(wgt::Color {
            r: color.r,
            g: color.g,
            b: color.b,
            a: color.a,
        }),
    }
}

pub(super) fn buffer_layout(layout: &GPUTexelCopyBufferLayout) -> wgt::TexelCopyBufferLayout {
    wgt::TexelCopyBufferLayout {
        offset: layout.offset,
        bytes_per_row: layout.bytes_per_row,
        rows_per_image: layout.rows_per_image,
    }
}

pub(super) fn buffer_info(info: &GPUTexelCopyBufferInfo, kept: &mut Kept) -> TexelCopyBufferInfo {
    kept.push(info.buffer.object().handle());
    TexelCopyBufferInfo {
        buffer: info.buffer.object().id(),
        layout: buffer_layout(&info.parent),
    }
}

pub(super) fn texture_info(info: &GPUTexelCopyTextureInfo, kept: &mut Kept) -> WebIdlResult<TexelCopyTextureInfo> {
    kept.push(info.texture.object().handle());
    Ok(TexelCopyTextureInfo {
        texture: info.texture.object().id(),
        mip_level: info.mip_level,
        origin: origin(&info.origin)?,
        aspect: info.aspect.into(),
    })
}

fn view(view: GPUTextureOrGPUTextureView, kept: &mut Kept) -> TextureViewId {
    let handle = match view {
        GPUTextureOrGPUTextureView::GPUTexture(texture) => texture.default_view(),
        GPUTextureOrGPUTextureView::GPUTextureView(view) => view.object().handle(),
    };
    let id = handle.id();
    kept.push(handle);
    id
}

fn store(operation: GPUStoreOp) -> StoreOp {
    match operation {
        GPUStoreOp::Store => StoreOp::Store,
        GPUStoreOp::Discard => StoreOp::Discard,
    }
}

fn load<V>(operation: GPULoadOp, value: V) -> LoadOp<V> {
    match operation {
        GPULoadOp::Load => LoadOp::Load,
        GPULoadOp::Clear => LoadOp::Clear(value),
    }
}

fn color_attachment(
    attachment: &GPURenderPassColorAttachment,
    kept: &mut Kept,
) -> WebIdlResult<RenderPassColorAttachment> {
    let clear_value = match &attachment.clear_value {
        Some(value) => color(value)?,
        None => wgt::Color::TRANSPARENT,
    };
    Ok(RenderPassColorAttachment {
        view: view(attachment.view, kept),
        depth_slice: attachment.depth_slice,
        resolve_target: attachment.resolve_target.map(|target| view(target, kept)),
        load_op: load(attachment.load_op, clear_value),
        store_op: store(attachment.store_op),
    })
}

fn depth_stencil_attachment(
    attachment: &GPURenderPassDepthStencilAttachment,
    kept: &mut Kept,
) -> RenderPassDepthStencilAttachment<TextureViewId> {
    RenderPassDepthStencilAttachment {
        view: view(attachment.view, kept),
        depth: PassChannel {
            load_op: attachment
                .depth_load_op
                .map(|operation| load(operation, attachment.depth_clear_value)),
            store_op: attachment.depth_store_op.map(store),
            read_only: attachment.depth_read_only,
        },
        stencil: PassChannel {
            load_op: attachment
                .stencil_load_op
                .map(|operation| load(operation, Some(attachment.stencil_clear_value))),
            store_op: attachment.stencil_store_op.map(store),
            read_only: attachment.stencil_read_only,
        },
    }
}

pub(super) fn render_pass(
    descriptor: &GPURenderPassDescriptor<'_>,
    kept: &mut Kept,
) -> WebIdlResult<RenderPassDescriptor<'static>> {
    let attachments = descriptor
        .color_attachments
        .values()
        .iter()
        .map(|attachment| {
            attachment
                .as_ref()
                .map(|attachment| color_attachment(attachment, kept))
                .transpose()
        })
        .collect::<WebIdlResult<Vec<_>>>()?;
    let timestamp_writes = descriptor.timestamp_writes.as_ref().map(|writes| {
        kept.push(writes.query_set.object().handle());
        PassTimestampWrites {
            query_set: writes.query_set.object().id(),
            beginning_of_pass_write_index: writes.beginning_of_pass_write_index,
            end_of_pass_write_index: writes.end_of_pass_write_index,
        }
    });
    Ok(RenderPassDescriptor {
        label: label_of(&descriptor.parent.label),
        color_attachments: Cow::Owned(attachments),
        depth_stencil_attachment: descriptor
            .depth_stencil_attachment
            .as_ref()
            .map(|attachment| depth_stencil_attachment(attachment, kept)),
        timestamp_writes,
        occlusion_query_set: descriptor.occlusion_query_set.map(|query_set| {
            kept.push(query_set.object().handle());
            query_set.object().id()
        }),
        multiview_mask: None,
    })
}

pub(super) fn compute_pass(descriptor: &GPUComputePassDescriptor, kept: &mut Kept) -> ComputePassDescriptor<'static> {
    ComputePassDescriptor {
        label: label_of(&descriptor.parent.label),
        timestamp_writes: descriptor.timestamp_writes.as_ref().map(|writes| {
            kept.push(writes.query_set.object().handle());
            PassTimestampWrites {
                query_set: writes.query_set.object().id(),
                beginning_of_pass_write_index: writes.beginning_of_pass_write_index,
                end_of_pass_write_index: writes.end_of_pass_write_index,
            }
        }),
    }
}

/// The entry, or what is wrong with it that wgpu has no words for.
pub(super) fn layout_entry(
    device: &Device,
    entry: &GPUBindGroupLayoutEntry,
) -> WebIdlResult<Result<wgt::BindGroupLayoutEntry, &'static str>> {
    let mut types = Vec::new();
    if let Some(buffer) = &entry.buffer {
        types.push(wgt::BindingType::Buffer {
            ty: match buffer.r#type {
                GPUBufferBindingType::Uniform => wgt::BufferBindingType::Uniform,
                GPUBufferBindingType::Storage => wgt::BufferBindingType::Storage { read_only: false },
                GPUBufferBindingType::ReadOnlyStorage => wgt::BufferBindingType::Storage { read_only: true },
            },
            has_dynamic_offset: buffer.has_dynamic_offset,
            min_binding_size: NonZeroU64::new(buffer.min_binding_size),
        });
    }
    if let Some(sampler) = &entry.sampler {
        types.push(wgt::BindingType::Sampler(match sampler.r#type {
            GPUSamplerBindingType::Filtering => wgt::SamplerBindingType::Filtering,
            GPUSamplerBindingType::NonFiltering => wgt::SamplerBindingType::NonFiltering,
            GPUSamplerBindingType::Comparison => wgt::SamplerBindingType::Comparison,
        }));
    }
    if let Some(texture) = &entry.texture {
        types.push(wgt::BindingType::Texture {
            sample_type: match texture.sample_type {
                GPUTextureSampleType::Float => wgt::TextureSampleType::Float { filterable: true },
                GPUTextureSampleType::UnfilterableFloat => wgt::TextureSampleType::Float { filterable: false },
                GPUTextureSampleType::Depth => wgt::TextureSampleType::Depth,
                GPUTextureSampleType::Sint => wgt::TextureSampleType::Sint,
                GPUTextureSampleType::Uint => wgt::TextureSampleType::Uint,
            },
            view_dimension: texture.view_dimension.into(),
            multisampled: texture.multisampled,
        });
    }
    if let Some(texture) = &entry.storage_texture {
        types.push(wgt::BindingType::StorageTexture {
            access: match texture.access {
                GPUStorageTextureAccess::WriteOnly => wgt::StorageTextureAccess::WriteOnly,
                GPUStorageTextureAccess::ReadOnly => wgt::StorageTextureAccess::ReadOnly,
                GPUStorageTextureAccess::ReadWrite => wgt::StorageTextureAccess::ReadWrite,
            },
            format: device.format(texture.format)?,
            view_dimension: texture.view_dimension.into(),
        });
    }
    if entry.external_texture.is_some() {
        // NB: The picture of an external texture is copied into a texture of one plane, which the server's shaders take
        //     for it.
        types.push(wgt::BindingType::Texture {
            sample_type: wgt::TextureSampleType::Float { filterable: true },
            view_dimension: wgt::TextureViewDimension::D2,
            multisampled: false,
        });
    }
    let (Some(ty), true) = (types.first(), types.len() == 1) else {
        return Ok(Err("An entry of a bind group layout must say one type of binding"));
    };
    let Some(visibility) = wgt::ShaderStages::from_bits(entry.visibility).filter(|&stages| {
        wgt::ShaderStages::VERTEX_FRAGMENT
            .union(wgt::ShaderStages::COMPUTE)
            .contains(stages)
    }) else {
        return Ok(Err(
            "An entry of a bind group layout is visible to a stage that is not known",
        ));
    };
    Ok(Ok(wgt::BindGroupLayoutEntry {
        binding: entry.binding,
        visibility,
        ty: *ty,
        count: None,
    }))
}

pub(super) fn group_entry(entry: &GPUBindGroupEntry, kept: &mut Kept) -> BindGroupEntry<'static> {
    let resource = match &entry.resource {
        GPUBindingResource::GPUSampler(sampler) => {
            kept.push(sampler.object().handle());
            BindingResource::Sampler(sampler.object().id())
        }
        GPUBindingResource::GPUTexture(texture) => {
            BindingResource::TextureView(view(GPUTextureOrGPUTextureView::GPUTexture(*texture), kept))
        }
        GPUBindingResource::GPUExternalTexture(texture) => {
            BindingResource::TextureView(view(GPUTextureOrGPUTextureView::GPUTexture(texture.texture()), kept))
        }
        GPUBindingResource::GPUTextureView(texture_view) => {
            BindingResource::TextureView(view(GPUTextureOrGPUTextureView::GPUTextureView(*texture_view), kept))
        }
        GPUBindingResource::GPUBuffer(buffer) => {
            kept.push(buffer.object().handle());
            BindingResource::Buffer(BufferBinding {
                buffer: buffer.object().id(),
                offset: 0,
                size: None,
            })
        }
        GPUBindingResource::GPUBufferBinding(binding) => {
            kept.push(binding.buffer.object().handle());
            BindingResource::Buffer(BufferBinding {
                buffer: binding.buffer.object().id(),
                offset: binding.offset,
                size: binding.size,
            })
        }
    };
    BindGroupEntry {
        binding: entry.binding,
        resource,
    }
}

fn stage(stage: &GPUProgrammableStage) -> ProgrammableStageDescriptor<'static> {
    ProgrammableStageDescriptor {
        module: stage.module.object().id(),
        entry_point: stage.entry_point.as_ref().map(|name| text_of(name).into()),
        constants: stage
            .constants
            .iter()
            .map(|(name, value)| (text_of(name), *value))
            .collect(),
        zero_initialize_workgroup_memory: true,
    }
}

fn pipeline_layout(
    layout: GPUPipelineLayoutOrGPUAutoLayoutMode,
) -> Option<libwebgpu_rust::wgpu_core::id::PipelineLayoutId> {
    match layout {
        GPUPipelineLayoutOrGPUAutoLayoutMode::GPUPipelineLayout(layout) => Some(layout.object().id()),
        GPUPipelineLayoutOrGPUAutoLayoutMode::GPUAutoLayoutMode(_) => None,
    }
}

// NB: The dictionaries of the pipelines keep what they name until the call has sent the message.
pub(super) fn compute_pipeline(descriptor: &GPUComputePipelineDescriptor) -> ComputePipelineDescriptor<'static> {
    ComputePipelineDescriptor {
        label: label_of(&descriptor.parent.parent.label),
        layout: pipeline_layout(descriptor.parent.layout),
        stage: stage(&descriptor.compute),
        cache: None,
    }
}

fn blend(component: &GPUBlendComponent) -> wgt::BlendComponent {
    wgt::BlendComponent {
        src_factor: component.src_factor.into(),
        dst_factor: component.dst_factor.into(),
        operation: component.operation.into(),
    }
}

fn target(device: &Device, target: &GPUColorTargetState) -> WebIdlResult<wgt::ColorTargetState> {
    Ok(wgt::ColorTargetState {
        format: device.format(target.format)?,
        blend: target.blend.as_ref().map(|state| wgt::BlendState {
            color: blend(&state.color),
            alpha: blend(&state.alpha),
        }),
        write_mask: wgt::ColorWrites::from_bits_retain(target.write_mask),
    })
}

fn stencil_face(face: &GPUStencilFaceState) -> wgt::StencilFaceState {
    wgt::StencilFaceState {
        compare: face.compare.into(),
        fail_op: face.fail_op.into(),
        depth_fail_op: face.depth_fail_op.into(),
        pass_op: face.pass_op.into(),
    }
}

fn depth_stencil(device: &Device, state: &GPUDepthStencilState) -> WebIdlResult<wgt::DepthStencilState> {
    Ok(wgt::DepthStencilState {
        format: device.format(state.format)?,
        depth_write_enabled: state.depth_write_enabled,
        depth_compare: state.depth_compare.map(Into::into),
        stencil: wgt::StencilState {
            front: stencil_face(&state.stencil_front),
            back: stencil_face(&state.stencil_back),
            read_mask: state.stencil_read_mask,
            write_mask: state.stencil_write_mask,
        },
        bias: wgt::DepthBiasState {
            constant: state.depth_bias,
            slope_scale: state.depth_bias_slope_scale,
            clamp: state.depth_bias_clamp,
        },
    })
}

fn vertex_buffer(layout: &GPUVertexBufferLayout) -> VertexBufferLayout<'static> {
    VertexBufferLayout {
        array_stride: layout.array_stride,
        step_mode: layout.step_mode.into(),
        attributes: layout
            .attributes
            .iter()
            .map(|attribute| wgt::VertexAttribute {
                format: attribute.format.into(),
                offset: attribute.offset,
                shader_location: attribute.shader_location,
            })
            .collect(),
    }
}

pub(super) fn render_pipeline(
    device: &Device,
    descriptor: &GPURenderPipelineDescriptor,
) -> WebIdlResult<RenderPipelineDescriptor<'static>> {
    let fragment = match &descriptor.fragment {
        Some(fragment) => Some(FragmentState {
            stage: stage(&fragment.parent),
            targets: fragment
                .targets
                .iter()
                .map(|state| state.as_ref().map(|state| target(device, state)).transpose())
                .collect::<WebIdlResult<Vec<_>>>()?
                .into(),
        }),
        None => None,
    };
    Ok(RenderPipelineDescriptor {
        label: label_of(&descriptor.parent.parent.label),
        layout: pipeline_layout(descriptor.parent.layout),
        vertex: VertexState {
            stage: stage(&descriptor.vertex.parent),
            buffers: descriptor
                .vertex
                .buffers
                .iter()
                .map(|layout| layout.as_ref().map(vertex_buffer))
                .collect(),
        },
        primitive: wgt::PrimitiveState {
            topology: descriptor.primitive.topology.into(),
            strip_index_format: descriptor.primitive.strip_index_format.map(Into::into),
            front_face: descriptor.primitive.front_face.into(),
            cull_mode: match descriptor.primitive.cull_mode {
                GPUCullMode::None => None,
                GPUCullMode::Front => Some(wgt::Face::Front),
                GPUCullMode::Back => Some(wgt::Face::Back),
            },
            unclipped_depth: descriptor.primitive.unclipped_depth,
            polygon_mode: wgt::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: descriptor
            .depth_stencil
            .as_ref()
            .map(|state| depth_stencil(device, state))
            .transpose()?,
        multisample: wgt::MultisampleState {
            count: descriptor.multisample.count,
            mask: descriptor.multisample.mask.into(),
            alpha_to_coverage_enabled: descriptor.multisample.alpha_to_coverage_enabled,
        },
        fragment,
        multiview_mask: None,
        cache: None,
    })
}
