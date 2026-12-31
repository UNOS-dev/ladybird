/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! What a page asks of the process with the graphics device, and what it hears.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use wgpu_core::binding_model::{BindGroupDescriptor, BindGroupLayoutDescriptor, PipelineLayoutDescriptor};
use wgpu_core::command::{ComputePassDescriptor, RenderBundleEncoderDescriptor, RenderPassDescriptor};
use wgpu_core::id::{
    AdapterId, BindGroupId, BindGroupLayoutId, BufferId, CommandBufferId, CommandEncoderId, ComputePipelineId,
    DeviceId, PipelineLayoutId, QuerySetId, QueueId, RenderBundleId, RenderPipelineId, SamplerId, ShaderModuleId,
    TextureId, TextureViewId,
};
use wgpu_core::pipeline::{ComputePipelineDescriptor, RenderPipelineDescriptor};
use wgpu_core::resource::{
    BufferDescriptor, QuerySetDescriptor, SamplerDescriptor, TextureDescriptor, TextureViewDescriptor,
};
use wgpu_types as wgt;

use crate::wire;

/// A number that the page picks for what it waits for, and gets back with the answer.
pub type Request = u64;
pub type Label = Option<Cow<'static, str>>;
pub type TexelCopyBufferInfo = wgt::TexelCopyBufferInfo<BufferId>;
pub type TexelCopyTextureInfo = wgt::TexelCopyTextureInfo<TextureId>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    Validation,
    OutOfMemory,
    Internal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pipeline {
    Compute(ComputePipelineId),
    Render(RenderPipelineId),
}

/// The formats that the texture of a canvas can have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CanvasFormat {
    Bgra8Unorm,
    Rgba8Unorm,
    Rgba16Float,
}

impl CanvasFormat {
    pub fn from_raw(raw: u8) -> Option<Self> {
        [Self::Bgra8Unorm, Self::Rgba8Unorm, Self::Rgba16Float]
            .into_iter()
            .find(|format| *format as u8 == raw)
    }

    pub fn bytes_per_pixel(self) -> u32 {
        match self {
            Self::Bgra8Unorm | Self::Rgba8Unorm => 4,
            Self::Rgba16Float => 8,
        }
    }
}

/// Everything of a page's that can go away before the page does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Object {
    Adapter(AdapterId),
    Device(DeviceId),
    Queue(QueueId),
    Buffer(BufferId),
    Texture(TextureId),
    TextureView(TextureViewId),
    Sampler(SamplerId),
    BindGroupLayout(BindGroupLayoutId),
    PipelineLayout(PipelineLayoutId),
    BindGroup(BindGroupId),
    ShaderModule(ShaderModuleId),
    ComputePipeline(ComputePipelineId),
    RenderPipeline(RenderPipelineId),
    CommandBuffer(CommandBufferId),
    RenderBundle(RenderBundleId),
    QuerySet(QuerySetId),
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Message {
    RequestAdapter {
        request: Request,
        adapter: AdapterId,
        power_preference: wgt::PowerPreference,
        force_fallback: bool,
    },
    RequestDevice {
        request: Request,
        adapter: AdapterId,
        device: DeviceId,
        queue: QueueId,
        label: Label,
        features: wgt::Features,
        limits: Box<wgt::Limits>,
    },
    DestroyDevice(DeviceId),
    PushErrorScope(DeviceId, ErrorKind),
    PopErrorScope(Request, DeviceId),

    CreateBuffer(DeviceId, BufferId, BufferDescriptor<'static>),
    DestroyBuffer(BufferId),
    MapBuffer {
        request: Request,
        device: DeviceId,
        buffer: BufferId,
        write: bool,
        offset: u64,
        size: u64,
    },
    /// What the page wrote while the buffer was mapped, by where it begins.
    UnmapBuffer {
        device: DeviceId,
        buffer: BufferId,
        written: Vec<Bytes>,
    },
    CreateTexture(DeviceId, TextureId, TextureDescriptor<'static>),
    DestroyTexture(TextureId),
    CreateTextureView(DeviceId, TextureId, TextureViewId, TextureViewDescriptor<'static>),
    CreateSampler(DeviceId, SamplerId, SamplerDescriptor<'static>),
    CreateQuerySet(DeviceId, QuerySetId, QuerySetDescriptor<'static>),
    DestroyQuerySet(QuerySetId),

    CreateBindGroupLayout(DeviceId, BindGroupLayoutId, BindGroupLayoutDescriptor<'static>),
    /// A layout that nothing can be made with, for a description that wgpu has no words for, and why.
    CreateInvalidBindGroupLayout(DeviceId, BindGroupLayoutId, String),
    CreatePipelineLayout(DeviceId, PipelineLayoutId, PipelineLayoutDescriptor<'static>),
    CreateBindGroup(DeviceId, BindGroupId, BindGroupDescriptor<'static>),
    /// The answer says what the compiler said.
    CreateShaderModule {
        request: Request,
        device: DeviceId,
        module: ShaderModuleId,
        label: Label,
        code: String,
    },
    /// With a request, an error is its answer and nobody else hears of it.
    CreateComputePipeline(
        Option<Request>,
        DeviceId,
        ComputePipelineId,
        ComputePipelineDescriptor<'static>,
    ),
    CreateRenderPipeline(
        Option<Request>,
        DeviceId,
        RenderPipelineId,
        Box<RenderPipelineDescriptor<'static>>,
    ),
    GetBindGroupLayout(DeviceId, Pipeline, u32, BindGroupLayoutId),

    /// All that was recorded in an encoder, once it is finished.
    Finish {
        device: DeviceId,
        encoder: CommandEncoderId,
        buffer: CommandBufferId,
        label: Label,
        commands: Vec<Command>,
        /// What the page did wrong with the encoder itself, such as an unfinished pass.
        error: Option<String>,
    },
    CreateRenderBundle {
        device: DeviceId,
        bundle: RenderBundleId,
        encoder: RenderBundleEncoderDescriptor<'static>,
        label: Label,
        commands: Vec<PassCommand>,
        error: Option<String>,
    },
    Submit(DeviceId, QueueId, Vec<CommandBufferId>),
    WriteBuffer(DeviceId, QueueId, BufferId, Bytes),
    WriteTexture {
        device: DeviceId,
        queue: QueueId,
        destination: TexelCopyTextureInfo,
        #[serde(with = "wire::bytes")]
        data: Vec<u8>,
        layout: wgt::TexelCopyBufferLayout,
        size: wgt::Extent3d,
    },
    WhenSubmittedWorkIsDone(Request, QueueId),
    /// An error that the page's side found, for the scopes of the device.
    Error(DeviceId, ErrorKind, String),
    Drop(Object),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bytes {
    pub offset: u64,
    #[serde(with = "wire::bytes")]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Command {
    CopyBufferToBuffer {
        source: BufferId,
        source_offset: u64,
        destination: BufferId,
        destination_offset: u64,
        size: Option<u64>,
    },
    CopyBufferToTexture(TexelCopyBufferInfo, TexelCopyTextureInfo, wgt::Extent3d),
    CopyTextureToBuffer(TexelCopyTextureInfo, TexelCopyBufferInfo, wgt::Extent3d),
    CopyTextureToTexture(TexelCopyTextureInfo, TexelCopyTextureInfo, wgt::Extent3d),
    ClearBuffer(BufferId, u64, Option<u64>),
    ResolveQuerySet {
        query_set: QuerySetId,
        first: u32,
        count: u32,
        destination: BufferId,
        offset: u64,
    },
    PushDebugGroup(String),
    PopDebugGroup,
    InsertDebugMarker(String),
    ComputePass(ComputePassDescriptor<'static>, Vec<PassCommand>),
    RenderPass(Box<RenderPassDescriptor<'static>>, Vec<PassCommand>),
}

#[derive(Debug, Serialize, Deserialize)]
pub enum PassCommand {
    SetBindGroup(u32, Option<BindGroupId>, Vec<u32>),
    PushDebugGroup(String),
    PopDebugGroup,
    InsertDebugMarker(String),

    SetComputePipeline(ComputePipelineId),
    Dispatch([u32; 3]),
    DispatchIndirect(BufferId, u64),

    SetRenderPipeline(RenderPipelineId),
    SetIndexBuffer(BufferId, wgt::IndexFormat, u64, Option<u64>),
    SetVertexBuffer(u32, Option<BufferId>, u64, Option<u64>),
    /// How many vertices and instances, and the first of each.
    Draw([u32; 4]),
    /// How many indices and instances, the first index, what is added to each, and the first instance.
    DrawIndexed(u32, u32, u32, i32, u32),
    DrawIndirect(BufferId, u64),
    DrawIndexedIndirect(BufferId, u64),
    SetViewport([f32; 6]),
    SetScissorRect([u32; 4]),
    SetBlendConstant(wgt::Color),
    SetStencilReference(u32),
    BeginOcclusionQuery(u32),
    EndOcclusionQuery,
    ExecuteBundles(Vec<RenderBundleId>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompilerMessage {
    pub text: String,
    /// In UTF-16 code units, as script counts, from 1, or all 0 where the message is about no place in the code.
    pub line: u64,
    pub column: u64,
    pub offset: u64,
    pub length: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Adapter {
    pub vendor: String,
    pub architecture: String,
    pub description: String,
    pub is_fallback: bool,
    pub features: wgt::Features,
    pub limits: wgt::Limits,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Answer {
    Adapter(Request, Option<Box<Adapter>>),
    /// What stopped it, or the limits that the device has.
    Device(Request, Result<Box<wgt::Limits>, String>),
    /// The error that the scope caught, or what stopped it from ending.
    ErrorScope(Request, Result<Option<(ErrorKind, String)>, String>),
    /// The content of the range.
    #[allow(clippy::type_complexity)]
    Mapped(Request, Result<Bytes, String>),
    CompilerSaid(Request, Vec<CompilerMessage>),
    Pipeline(Request, Result<(), (ErrorKind, String)>),
    WorkIsDone(Request),
    UncapturedError(DeviceId, ErrorKind, String),
    DeviceLost {
        device: DeviceId,
        destroyed: bool,
        message: String,
    },
    /// The page's process sent something that no page of this browser sends, or wgpu failed. Nothing works from here on.
    Ended(String),
}
