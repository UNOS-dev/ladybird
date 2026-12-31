/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! The enumerations, dictionaries and unions of WebGPU/GPUTypes.idl, and what the enumerations mean to wgpu.

use ak::Utf16String;
use libjs_rust::api::{MarkedVec, Trace};
use libwebgpu_rust::names::named;
use libwebgpu_rust::wgpu_types as wgt;

use super::gpu_bind_group_layout::GPUBindGroupLayout;
use super::gpu_buffer::GPUBuffer;
use super::gpu_device::GPUDevice;
use super::gpu_error::AnyGPUError;
use super::gpu_external_texture::GPUExternalTexture;
use super::gpu_pipeline_layout::GPUPipelineLayout;
use super::gpu_query_set::GPUQuerySet;
use super::gpu_sampler::GPUSampler;
use super::gpu_shader_module::GPUShaderModule;
use super::gpu_texture::GPUTexture;
use super::gpu_texture_view::GPUTextureView;
use crate::bindings::conversions::{CppInterface, UsvString};
use crate::bindings::interface::Ref;
use crate::dom::event::EventInit;
use crate::html::predefined_color_space::PredefinedColorSpace;
use crate::web_codecs::video_frame::VideoFrame;
use crate::web_gl::web_gl_rendering_context_overloads::TexImageSource;

/// https://gpuweb.github.io/gpuweb/#enumdef-gpufeaturename
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUFeatureName {
    CoreFeaturesAndLimits,
    DepthClipControl,
    Depth32floatStencil8,
    TextureCompressionBc,
    TextureCompressionBcSliced3d,
    TextureCompressionEtc2,
    TextureCompressionAstc,
    TextureCompressionAstcSliced3d,
    TimestampQuery,
    IndirectFirstInstance,
    ShaderF16,
    Rg11b10ufloatRenderable,
    Bgra8unormStorage,
    Float32Filterable,
    Float32Blendable,
    ClipDistances,
    DualSourceBlending,
    Subgroups,
    TextureFormatsTier1,
    TextureFormatsTier2,
    PrimitiveIndex,
    TextureComponentSwizzle,
    SubgroupSizeControl,
    TextureCompressionUnaligned,
    AtomicVec2uMinMax,
}

impl GPUFeatureName {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::CoreFeaturesAndLimits => "core-features-and-limits",
            Self::DepthClipControl => "depth-clip-control",
            Self::Depth32floatStencil8 => "depth32float-stencil8",
            Self::TextureCompressionBc => "texture-compression-bc",
            Self::TextureCompressionBcSliced3d => "texture-compression-bc-sliced-3d",
            Self::TextureCompressionEtc2 => "texture-compression-etc2",
            Self::TextureCompressionAstc => "texture-compression-astc",
            Self::TextureCompressionAstcSliced3d => "texture-compression-astc-sliced-3d",
            Self::TimestampQuery => "timestamp-query",
            Self::IndirectFirstInstance => "indirect-first-instance",
            Self::ShaderF16 => "shader-f16",
            Self::Rg11b10ufloatRenderable => "rg11b10ufloat-renderable",
            Self::Bgra8unormStorage => "bgra8unorm-storage",
            Self::Float32Filterable => "float32-filterable",
            Self::Float32Blendable => "float32-blendable",
            Self::ClipDistances => "clip-distances",
            Self::DualSourceBlending => "dual-source-blending",
            Self::Subgroups => "subgroups",
            Self::TextureFormatsTier1 => "texture-formats-tier1",
            Self::TextureFormatsTier2 => "texture-formats-tier2",
            Self::PrimitiveIndex => "primitive-index",
            Self::TextureComponentSwizzle => "texture-component-swizzle",
            Self::SubgroupSizeControl => "subgroup-size-control",
            Self::TextureCompressionUnaligned => "texture-compression-unaligned",
            Self::AtomicVec2uMinMax => "atomic-vec2u-min-max",
        }
    }
}

impl GPUFeatureName {
    pub(super) const ALL: [Self; 25] = [
        Self::CoreFeaturesAndLimits,
        Self::DepthClipControl,
        Self::Depth32floatStencil8,
        Self::TextureCompressionBc,
        Self::TextureCompressionBcSliced3d,
        Self::TextureCompressionEtc2,
        Self::TextureCompressionAstc,
        Self::TextureCompressionAstcSliced3d,
        Self::TimestampQuery,
        Self::IndirectFirstInstance,
        Self::ShaderF16,
        Self::Rg11b10ufloatRenderable,
        Self::Bgra8unormStorage,
        Self::Float32Filterable,
        Self::Float32Blendable,
        Self::ClipDistances,
        Self::DualSourceBlending,
        Self::Subgroups,
        Self::TextureFormatsTier1,
        Self::TextureFormatsTier2,
        Self::PrimitiveIndex,
        Self::TextureComponentSwizzle,
        Self::SubgroupSizeControl,
        Self::TextureCompressionUnaligned,
        Self::AtomicVec2uMinMax,
    ];
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpupowerpreference
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUPowerPreference {
    LowPower,
    HighPerformance,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpubuffermapstate
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUBufferMapState {
    Unmapped,
    Pending,
    Mapped,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gputexturedimension
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUTextureDimension {
    _1d,
    _2d,
    _3d,
}

impl GPUTextureDimension {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::_1d => "1d",
            Self::_2d => "2d",
            Self::_3d => "3d",
        }
    }
}

impl From<GPUTextureDimension> for wgt::TextureDimension {
    fn from(value: GPUTextureDimension) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gputextureviewdimension
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUTextureViewDimension {
    _1d,
    _2d,
    _2dArray,
    Cube,
    CubeArray,
    _3d,
}

impl GPUTextureViewDimension {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::_1d => "1d",
            Self::_2d => "2d",
            Self::_2dArray => "2d-array",
            Self::Cube => "cube",
            Self::CubeArray => "cube-array",
            Self::_3d => "3d",
        }
    }
}

impl From<GPUTextureViewDimension> for wgt::TextureViewDimension {
    fn from(value: GPUTextureViewDimension) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gputextureaspect
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUTextureAspect {
    All,
    StencilOnly,
    DepthOnly,
}

impl GPUTextureAspect {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::StencilOnly => "stencil-only",
            Self::DepthOnly => "depth-only",
        }
    }
}

impl From<GPUTextureAspect> for wgt::TextureAspect {
    fn from(value: GPUTextureAspect) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gputextureformat
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUTextureFormat {
    R8unorm,
    R8snorm,
    R8uint,
    R8sint,
    R16unorm,
    R16snorm,
    R16uint,
    R16sint,
    R16float,
    Rg8unorm,
    Rg8snorm,
    Rg8uint,
    Rg8sint,
    R32uint,
    R32sint,
    R32float,
    Rg16unorm,
    Rg16snorm,
    Rg16uint,
    Rg16sint,
    Rg16float,
    Rgba8unorm,
    Rgba8unormSrgb,
    Rgba8snorm,
    Rgba8uint,
    Rgba8sint,
    Bgra8unorm,
    Bgra8unormSrgb,
    Rgb9e5ufloat,
    Rgb10a2uint,
    Rgb10a2unorm,
    Rg11b10ufloat,
    Rg32uint,
    Rg32sint,
    Rg32float,
    Rgba16unorm,
    Rgba16snorm,
    Rgba16uint,
    Rgba16sint,
    Rgba16float,
    Rgba32uint,
    Rgba32sint,
    Rgba32float,
    Stencil8,
    Depth16unorm,
    Depth24plus,
    Depth24plusStencil8,
    Depth32float,
    Depth32floatStencil8,
    Bc1RgbaUnorm,
    Bc1RgbaUnormSrgb,
    Bc2RgbaUnorm,
    Bc2RgbaUnormSrgb,
    Bc3RgbaUnorm,
    Bc3RgbaUnormSrgb,
    Bc4RUnorm,
    Bc4RSnorm,
    Bc5RgUnorm,
    Bc5RgSnorm,
    Bc6hRgbUfloat,
    Bc6hRgbFloat,
    Bc7RgbaUnorm,
    Bc7RgbaUnormSrgb,
    Etc2Rgb8unorm,
    Etc2Rgb8unormSrgb,
    Etc2Rgb8a1unorm,
    Etc2Rgb8a1unormSrgb,
    Etc2Rgba8unorm,
    Etc2Rgba8unormSrgb,
    EacR11unorm,
    EacR11snorm,
    EacRg11unorm,
    EacRg11snorm,
    Astc4x4Unorm,
    Astc4x4UnormSrgb,
    Astc5x4Unorm,
    Astc5x4UnormSrgb,
    Astc5x5Unorm,
    Astc5x5UnormSrgb,
    Astc6x5Unorm,
    Astc6x5UnormSrgb,
    Astc6x6Unorm,
    Astc6x6UnormSrgb,
    Astc8x5Unorm,
    Astc8x5UnormSrgb,
    Astc8x6Unorm,
    Astc8x6UnormSrgb,
    Astc8x8Unorm,
    Astc8x8UnormSrgb,
    Astc10x5Unorm,
    Astc10x5UnormSrgb,
    Astc10x6Unorm,
    Astc10x6UnormSrgb,
    Astc10x8Unorm,
    Astc10x8UnormSrgb,
    Astc10x10Unorm,
    Astc10x10UnormSrgb,
    Astc12x10Unorm,
    Astc12x10UnormSrgb,
    Astc12x12Unorm,
    Astc12x12UnormSrgb,
}

impl GPUTextureFormat {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::R8unorm => "r8unorm",
            Self::R8snorm => "r8snorm",
            Self::R8uint => "r8uint",
            Self::R8sint => "r8sint",
            Self::R16unorm => "r16unorm",
            Self::R16snorm => "r16snorm",
            Self::R16uint => "r16uint",
            Self::R16sint => "r16sint",
            Self::R16float => "r16float",
            Self::Rg8unorm => "rg8unorm",
            Self::Rg8snorm => "rg8snorm",
            Self::Rg8uint => "rg8uint",
            Self::Rg8sint => "rg8sint",
            Self::R32uint => "r32uint",
            Self::R32sint => "r32sint",
            Self::R32float => "r32float",
            Self::Rg16unorm => "rg16unorm",
            Self::Rg16snorm => "rg16snorm",
            Self::Rg16uint => "rg16uint",
            Self::Rg16sint => "rg16sint",
            Self::Rg16float => "rg16float",
            Self::Rgba8unorm => "rgba8unorm",
            Self::Rgba8unormSrgb => "rgba8unorm-srgb",
            Self::Rgba8snorm => "rgba8snorm",
            Self::Rgba8uint => "rgba8uint",
            Self::Rgba8sint => "rgba8sint",
            Self::Bgra8unorm => "bgra8unorm",
            Self::Bgra8unormSrgb => "bgra8unorm-srgb",
            Self::Rgb9e5ufloat => "rgb9e5ufloat",
            Self::Rgb10a2uint => "rgb10a2uint",
            Self::Rgb10a2unorm => "rgb10a2unorm",
            Self::Rg11b10ufloat => "rg11b10ufloat",
            Self::Rg32uint => "rg32uint",
            Self::Rg32sint => "rg32sint",
            Self::Rg32float => "rg32float",
            Self::Rgba16unorm => "rgba16unorm",
            Self::Rgba16snorm => "rgba16snorm",
            Self::Rgba16uint => "rgba16uint",
            Self::Rgba16sint => "rgba16sint",
            Self::Rgba16float => "rgba16float",
            Self::Rgba32uint => "rgba32uint",
            Self::Rgba32sint => "rgba32sint",
            Self::Rgba32float => "rgba32float",
            Self::Stencil8 => "stencil8",
            Self::Depth16unorm => "depth16unorm",
            Self::Depth24plus => "depth24plus",
            Self::Depth24plusStencil8 => "depth24plus-stencil8",
            Self::Depth32float => "depth32float",
            Self::Depth32floatStencil8 => "depth32float-stencil8",
            Self::Bc1RgbaUnorm => "bc1-rgba-unorm",
            Self::Bc1RgbaUnormSrgb => "bc1-rgba-unorm-srgb",
            Self::Bc2RgbaUnorm => "bc2-rgba-unorm",
            Self::Bc2RgbaUnormSrgb => "bc2-rgba-unorm-srgb",
            Self::Bc3RgbaUnorm => "bc3-rgba-unorm",
            Self::Bc3RgbaUnormSrgb => "bc3-rgba-unorm-srgb",
            Self::Bc4RUnorm => "bc4-r-unorm",
            Self::Bc4RSnorm => "bc4-r-snorm",
            Self::Bc5RgUnorm => "bc5-rg-unorm",
            Self::Bc5RgSnorm => "bc5-rg-snorm",
            Self::Bc6hRgbUfloat => "bc6h-rgb-ufloat",
            Self::Bc6hRgbFloat => "bc6h-rgb-float",
            Self::Bc7RgbaUnorm => "bc7-rgba-unorm",
            Self::Bc7RgbaUnormSrgb => "bc7-rgba-unorm-srgb",
            Self::Etc2Rgb8unorm => "etc2-rgb8unorm",
            Self::Etc2Rgb8unormSrgb => "etc2-rgb8unorm-srgb",
            Self::Etc2Rgb8a1unorm => "etc2-rgb8a1unorm",
            Self::Etc2Rgb8a1unormSrgb => "etc2-rgb8a1unorm-srgb",
            Self::Etc2Rgba8unorm => "etc2-rgba8unorm",
            Self::Etc2Rgba8unormSrgb => "etc2-rgba8unorm-srgb",
            Self::EacR11unorm => "eac-r11unorm",
            Self::EacR11snorm => "eac-r11snorm",
            Self::EacRg11unorm => "eac-rg11unorm",
            Self::EacRg11snorm => "eac-rg11snorm",
            Self::Astc4x4Unorm => "astc-4x4-unorm",
            Self::Astc4x4UnormSrgb => "astc-4x4-unorm-srgb",
            Self::Astc5x4Unorm => "astc-5x4-unorm",
            Self::Astc5x4UnormSrgb => "astc-5x4-unorm-srgb",
            Self::Astc5x5Unorm => "astc-5x5-unorm",
            Self::Astc5x5UnormSrgb => "astc-5x5-unorm-srgb",
            Self::Astc6x5Unorm => "astc-6x5-unorm",
            Self::Astc6x5UnormSrgb => "astc-6x5-unorm-srgb",
            Self::Astc6x6Unorm => "astc-6x6-unorm",
            Self::Astc6x6UnormSrgb => "astc-6x6-unorm-srgb",
            Self::Astc8x5Unorm => "astc-8x5-unorm",
            Self::Astc8x5UnormSrgb => "astc-8x5-unorm-srgb",
            Self::Astc8x6Unorm => "astc-8x6-unorm",
            Self::Astc8x6UnormSrgb => "astc-8x6-unorm-srgb",
            Self::Astc8x8Unorm => "astc-8x8-unorm",
            Self::Astc8x8UnormSrgb => "astc-8x8-unorm-srgb",
            Self::Astc10x5Unorm => "astc-10x5-unorm",
            Self::Astc10x5UnormSrgb => "astc-10x5-unorm-srgb",
            Self::Astc10x6Unorm => "astc-10x6-unorm",
            Self::Astc10x6UnormSrgb => "astc-10x6-unorm-srgb",
            Self::Astc10x8Unorm => "astc-10x8-unorm",
            Self::Astc10x8UnormSrgb => "astc-10x8-unorm-srgb",
            Self::Astc10x10Unorm => "astc-10x10-unorm",
            Self::Astc10x10UnormSrgb => "astc-10x10-unorm-srgb",
            Self::Astc12x10Unorm => "astc-12x10-unorm",
            Self::Astc12x10UnormSrgb => "astc-12x10-unorm-srgb",
            Self::Astc12x12Unorm => "astc-12x12-unorm",
            Self::Astc12x12UnormSrgb => "astc-12x12-unorm-srgb",
        }
    }
}

impl From<GPUTextureFormat> for wgt::TextureFormat {
    fn from(value: GPUTextureFormat) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpuaddressmode
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUAddressMode {
    ClampToEdge,
    Repeat,
    MirrorRepeat,
}

impl GPUAddressMode {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::ClampToEdge => "clamp-to-edge",
            Self::Repeat => "repeat",
            Self::MirrorRepeat => "mirror-repeat",
        }
    }
}

impl From<GPUAddressMode> for wgt::AddressMode {
    fn from(value: GPUAddressMode) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpufiltermode
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUFilterMode {
    Nearest,
    Linear,
}

impl GPUFilterMode {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Nearest => "nearest",
            Self::Linear => "linear",
        }
    }
}

impl From<GPUFilterMode> for wgt::FilterMode {
    fn from(value: GPUFilterMode) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpumipmapfiltermode
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUMipmapFilterMode {
    Nearest,
    Linear,
}

impl GPUMipmapFilterMode {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Nearest => "nearest",
            Self::Linear => "linear",
        }
    }
}

impl From<GPUMipmapFilterMode> for wgt::MipmapFilterMode {
    fn from(value: GPUMipmapFilterMode) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpucomparefunction
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUCompareFunction {
    Never,
    Less,
    Equal,
    LessEqual,
    Greater,
    NotEqual,
    GreaterEqual,
    Always,
}

impl GPUCompareFunction {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Less => "less",
            Self::Equal => "equal",
            Self::LessEqual => "less-equal",
            Self::Greater => "greater",
            Self::NotEqual => "not-equal",
            Self::GreaterEqual => "greater-equal",
            Self::Always => "always",
        }
    }
}

impl From<GPUCompareFunction> for wgt::CompareFunction {
    fn from(value: GPUCompareFunction) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpubufferbindingtype
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUBufferBindingType {
    Uniform,
    Storage,
    ReadOnlyStorage,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpusamplerbindingtype
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUSamplerBindingType {
    Filtering,
    NonFiltering,
    Comparison,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gputexturesampletype
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUTextureSampleType {
    Float,
    UnfilterableFloat,
    Depth,
    Sint,
    Uint,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpustoragetextureaccess
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUStorageTextureAccess {
    WriteOnly,
    ReadOnly,
    ReadWrite,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpucompilationmessagetype
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUCompilationMessageType {
    Error,
    Warning,
    Info,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpupipelineerrorreason
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUPipelineErrorReason {
    Validation,
    Internal,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpuautolayoutmode
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUAutoLayoutMode {
    Auto,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpuprimitivetopology
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUPrimitiveTopology {
    PointList,
    LineList,
    LineStrip,
    TriangleList,
    TriangleStrip,
}

impl GPUPrimitiveTopology {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::PointList => "point-list",
            Self::LineList => "line-list",
            Self::LineStrip => "line-strip",
            Self::TriangleList => "triangle-list",
            Self::TriangleStrip => "triangle-strip",
        }
    }
}

impl From<GPUPrimitiveTopology> for wgt::PrimitiveTopology {
    fn from(value: GPUPrimitiveTopology) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpufrontface
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUFrontFace {
    Ccw,
    Cw,
}

impl GPUFrontFace {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Ccw => "ccw",
            Self::Cw => "cw",
        }
    }
}

impl From<GPUFrontFace> for wgt::FrontFace {
    fn from(value: GPUFrontFace) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpucullmode
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUCullMode {
    None,
    Front,
    Back,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpublendfactor
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUBlendFactor {
    Zero,
    One,
    Src,
    OneMinusSrc,
    SrcAlpha,
    OneMinusSrcAlpha,
    Dst,
    OneMinusDst,
    DstAlpha,
    OneMinusDstAlpha,
    SrcAlphaSaturated,
    Constant,
    OneMinusConstant,
    Src1,
    OneMinusSrc1,
    Src1Alpha,
    OneMinusSrc1Alpha,
}

impl GPUBlendFactor {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::One => "one",
            Self::Src => "src",
            Self::OneMinusSrc => "one-minus-src",
            Self::SrcAlpha => "src-alpha",
            Self::OneMinusSrcAlpha => "one-minus-src-alpha",
            Self::Dst => "dst",
            Self::OneMinusDst => "one-minus-dst",
            Self::DstAlpha => "dst-alpha",
            Self::OneMinusDstAlpha => "one-minus-dst-alpha",
            Self::SrcAlphaSaturated => "src-alpha-saturated",
            Self::Constant => "constant",
            Self::OneMinusConstant => "one-minus-constant",
            Self::Src1 => "src1",
            Self::OneMinusSrc1 => "one-minus-src1",
            Self::Src1Alpha => "src1-alpha",
            Self::OneMinusSrc1Alpha => "one-minus-src1-alpha",
        }
    }
}

impl From<GPUBlendFactor> for wgt::BlendFactor {
    fn from(value: GPUBlendFactor) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpublendoperation
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUBlendOperation {
    Add,
    Subtract,
    ReverseSubtract,
    Min,
    Max,
}

impl GPUBlendOperation {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "subtract",
            Self::ReverseSubtract => "reverse-subtract",
            Self::Min => "min",
            Self::Max => "max",
        }
    }
}

impl From<GPUBlendOperation> for wgt::BlendOperation {
    fn from(value: GPUBlendOperation) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpustenciloperation
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUStencilOperation {
    Keep,
    Zero,
    Replace,
    Invert,
    IncrementClamp,
    DecrementClamp,
    IncrementWrap,
    DecrementWrap,
}

impl GPUStencilOperation {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Zero => "zero",
            Self::Replace => "replace",
            Self::Invert => "invert",
            Self::IncrementClamp => "increment-clamp",
            Self::DecrementClamp => "decrement-clamp",
            Self::IncrementWrap => "increment-wrap",
            Self::DecrementWrap => "decrement-wrap",
        }
    }
}

impl From<GPUStencilOperation> for wgt::StencilOperation {
    fn from(value: GPUStencilOperation) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpuindexformat
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUIndexFormat {
    Uint16,
    Uint32,
}

impl GPUIndexFormat {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Uint16 => "uint16",
            Self::Uint32 => "uint32",
        }
    }
}

impl From<GPUIndexFormat> for wgt::IndexFormat {
    fn from(value: GPUIndexFormat) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpuvertexformat
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUVertexFormat {
    Uint8,
    Uint8x2,
    Uint8x4,
    Sint8,
    Sint8x2,
    Sint8x4,
    Unorm8,
    Unorm8x2,
    Unorm8x4,
    Snorm8,
    Snorm8x2,
    Snorm8x4,
    Uint16,
    Uint16x2,
    Uint16x4,
    Sint16,
    Sint16x2,
    Sint16x4,
    Unorm16,
    Unorm16x2,
    Unorm16x4,
    Snorm16,
    Snorm16x2,
    Snorm16x4,
    Float16,
    Float16x2,
    Float16x4,
    Float32,
    Float32x2,
    Float32x3,
    Float32x4,
    Uint32,
    Uint32x2,
    Uint32x3,
    Uint32x4,
    Sint32,
    Sint32x2,
    Sint32x3,
    Sint32x4,
    Unorm1010102,
    Unorm8x4Bgra,
}

impl GPUVertexFormat {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Uint8 => "uint8",
            Self::Uint8x2 => "uint8x2",
            Self::Uint8x4 => "uint8x4",
            Self::Sint8 => "sint8",
            Self::Sint8x2 => "sint8x2",
            Self::Sint8x4 => "sint8x4",
            Self::Unorm8 => "unorm8",
            Self::Unorm8x2 => "unorm8x2",
            Self::Unorm8x4 => "unorm8x4",
            Self::Snorm8 => "snorm8",
            Self::Snorm8x2 => "snorm8x2",
            Self::Snorm8x4 => "snorm8x4",
            Self::Uint16 => "uint16",
            Self::Uint16x2 => "uint16x2",
            Self::Uint16x4 => "uint16x4",
            Self::Sint16 => "sint16",
            Self::Sint16x2 => "sint16x2",
            Self::Sint16x4 => "sint16x4",
            Self::Unorm16 => "unorm16",
            Self::Unorm16x2 => "unorm16x2",
            Self::Unorm16x4 => "unorm16x4",
            Self::Snorm16 => "snorm16",
            Self::Snorm16x2 => "snorm16x2",
            Self::Snorm16x4 => "snorm16x4",
            Self::Float16 => "float16",
            Self::Float16x2 => "float16x2",
            Self::Float16x4 => "float16x4",
            Self::Float32 => "float32",
            Self::Float32x2 => "float32x2",
            Self::Float32x3 => "float32x3",
            Self::Float32x4 => "float32x4",
            Self::Uint32 => "uint32",
            Self::Uint32x2 => "uint32x2",
            Self::Uint32x3 => "uint32x3",
            Self::Uint32x4 => "uint32x4",
            Self::Sint32 => "sint32",
            Self::Sint32x2 => "sint32x2",
            Self::Sint32x3 => "sint32x3",
            Self::Sint32x4 => "sint32x4",
            Self::Unorm1010102 => "unorm10-10-10-2",
            Self::Unorm8x4Bgra => "unorm8x4-bgra",
        }
    }
}

impl From<GPUVertexFormat> for wgt::VertexFormat {
    fn from(value: GPUVertexFormat) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpuvertexstepmode
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUVertexStepMode {
    Vertex,
    Instance,
}

impl GPUVertexStepMode {
    pub(super) fn word(self) -> &'static str {
        match self {
            Self::Vertex => "vertex",
            Self::Instance => "instance",
        }
    }
}

impl From<GPUVertexStepMode> for wgt::VertexStepMode {
    fn from(value: GPUVertexStepMode) -> Self {
        named(value.word()).expect("wgpu knows the words of WebGPU")
    }
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpuloadop
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPULoadOp {
    Load,
    Clear,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpustoreop
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUStoreOp {
    Store,
    Discard,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpuquerytype
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUQueryType {
    Occlusion,
    Timestamp,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpucanvasalphamode
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUCanvasAlphaMode {
    Opaque,
    Premultiplied,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpudevicelostreason
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUDeviceLostReason {
    Unknown,
    Destroyed,
}

/// https://gpuweb.github.io/gpuweb/#enumdef-gpuerrorfilter
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GPUErrorFilter {
    Validation,
    OutOfMemory,
    Internal,
}

/// https://html.spec.whatwg.org/multipage/canvas.html#canvastonemappingmode
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CanvasToneMappingMode {
    Standard,
    Extended,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuobjectdescriptorbase
pub(crate) struct GPUObjectDescriptorBase {
    pub(crate) label: UsvString,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpurequestadapteroptions
pub(crate) struct GPURequestAdapterOptions {
    pub(crate) feature_level: Utf16String,
    pub(crate) force_fallback_adapter: bool,
    pub(crate) power_preference: Option<GPUPowerPreference>,
    pub(crate) xr_compatible: bool,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpudevicedescriptor
pub(crate) struct GPUDeviceDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) default_queue: GPUQueueDescriptor,
    pub(crate) required_features: Vec<GPUFeatureName>,
    pub(crate) required_limits: Vec<(Utf16String, Option<u64>)>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpubufferdescriptor
pub(crate) struct GPUBufferDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) mapped_at_creation: bool,
    pub(crate) size: u64,
    pub(crate) usage: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gputexturedescriptor
pub(crate) struct GPUTextureDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) dimension: GPUTextureDimension,
    pub(crate) format: GPUTextureFormat,
    pub(crate) mip_level_count: u32,
    pub(crate) sample_count: u32,
    pub(crate) size: GPUExtent3D,
    pub(crate) texture_binding_view_dimension: Option<GPUTextureViewDimension>,
    pub(crate) usage: u32,
    pub(crate) view_formats: Vec<GPUTextureFormat>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gputextureviewdescriptor
pub(crate) struct GPUTextureViewDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) array_layer_count: Option<u32>,
    pub(crate) aspect: GPUTextureAspect,
    pub(crate) base_array_layer: u32,
    pub(crate) base_mip_level: u32,
    pub(crate) dimension: Option<GPUTextureViewDimension>,
    pub(crate) format: Option<GPUTextureFormat>,
    pub(crate) mip_level_count: Option<u32>,
    pub(crate) swizzle: Utf16String,
    pub(crate) usage: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpusamplerdescriptor
pub(crate) struct GPUSamplerDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) address_mode_u: GPUAddressMode,
    pub(crate) address_mode_v: GPUAddressMode,
    pub(crate) address_mode_w: GPUAddressMode,
    pub(crate) compare: Option<GPUCompareFunction>,
    pub(crate) lod_max_clamp: f32,
    pub(crate) lod_min_clamp: f32,
    pub(crate) mag_filter: GPUFilterMode,
    pub(crate) max_anisotropy: u16,
    pub(crate) min_filter: GPUFilterMode,
    pub(crate) mipmap_filter: GPUMipmapFilterMode,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpubindgrouplayoutdescriptor
pub(crate) struct GPUBindGroupLayoutDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) entries: Vec<GPUBindGroupLayoutEntry>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpubindgrouplayoutentry
pub(crate) struct GPUBindGroupLayoutEntry {
    pub(crate) binding: u32,
    pub(crate) buffer: Option<GPUBufferBindingLayout>,
    pub(crate) external_texture: Option<GPUExternalTextureBindingLayout>,
    pub(crate) sampler: Option<GPUSamplerBindingLayout>,
    pub(crate) storage_texture: Option<GPUStorageTextureBindingLayout>,
    pub(crate) texture: Option<GPUTextureBindingLayout>,
    pub(crate) visibility: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpubufferbindinglayout
pub(crate) struct GPUBufferBindingLayout {
    pub(crate) has_dynamic_offset: bool,
    pub(crate) min_binding_size: u64,
    pub(crate) r#type: GPUBufferBindingType,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpusamplerbindinglayout
pub(crate) struct GPUSamplerBindingLayout {
    pub(crate) r#type: GPUSamplerBindingType,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gputexturebindinglayout
pub(crate) struct GPUTextureBindingLayout {
    pub(crate) multisampled: bool,
    pub(crate) sample_type: GPUTextureSampleType,
    pub(crate) view_dimension: GPUTextureViewDimension,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpustoragetexturebindinglayout
pub(crate) struct GPUStorageTextureBindingLayout {
    pub(crate) access: GPUStorageTextureAccess,
    pub(crate) format: GPUTextureFormat,
    pub(crate) view_dimension: GPUTextureViewDimension,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpubindgroupdescriptor
pub(crate) struct GPUBindGroupDescriptor<'vm> {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) entries: MarkedVec<'vm, GPUBindGroupEntry>,
    pub(crate) layout: Ref<GPUBindGroupLayout>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuexternaltexturebindinglayout
pub(crate) struct GPUExternalTextureBindingLayout {}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuexternaltexturedescriptor
pub(crate) struct GPUExternalTextureDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) color_space: PredefinedColorSpace,
    pub(crate) source: HTMLVideoElementOrVideoFrame,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpubindgroupentry
#[derive(Clone, Trace)]
pub(crate) struct GPUBindGroupEntry {
    #[gc(untraced)]
    pub(crate) binding: u32,
    pub(crate) resource: GPUBindingResource,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpubufferbinding
#[derive(Clone, Trace)]
pub(crate) struct GPUBufferBinding {
    pub(crate) buffer: Ref<GPUBuffer>,
    #[gc(untraced)]
    pub(crate) offset: u64,
    #[gc(untraced)]
    pub(crate) size: Option<u64>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpupipelinelayoutdescriptor
pub(crate) struct GPUPipelineLayoutDescriptor<'vm> {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) bind_group_layouts: MarkedVec<'vm, Option<Ref<GPUBindGroupLayout>>>,
    pub(crate) immediate_size: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpushadermoduledescriptor
pub(crate) struct GPUShaderModuleDescriptor<'vm> {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) code: UsvString,
    pub(crate) compilation_hints: MarkedVec<'vm, GPUShaderModuleCompilationHint>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpushadermodulecompilationhint
#[derive(Clone, Trace)]
pub(crate) struct GPUShaderModuleCompilationHint {
    #[gc(untraced)]
    pub(crate) entry_point: UsvString,
    pub(crate) layout: Option<GPUPipelineLayoutOrGPUAutoLayoutMode>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpupipelineerrorinit
pub(crate) struct GPUPipelineErrorInit {
    pub(crate) reason: GPUPipelineErrorReason,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpupipelinedescriptorbase
pub(crate) struct GPUPipelineDescriptorBase {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) layout: GPUPipelineLayoutOrGPUAutoLayoutMode,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuprogrammablestage
pub(crate) struct GPUProgrammableStage {
    pub(crate) constants: Vec<(UsvString, f64)>,
    pub(crate) entry_point: Option<UsvString>,
    pub(crate) module: Ref<GPUShaderModule>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucomputepipelinedescriptor
pub(crate) struct GPUComputePipelineDescriptor {
    pub(crate) parent: GPUPipelineDescriptorBase,
    pub(crate) compute: GPUProgrammableStage,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpurenderpipelinedescriptor
pub(crate) struct GPURenderPipelineDescriptor {
    pub(crate) parent: GPUPipelineDescriptorBase,
    pub(crate) depth_stencil: Option<GPUDepthStencilState>,
    pub(crate) fragment: Option<GPUFragmentState>,
    pub(crate) multisample: GPUMultisampleState,
    pub(crate) primitive: GPUPrimitiveState,
    pub(crate) vertex: GPUVertexState,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuprimitivestate
pub(crate) struct GPUPrimitiveState {
    pub(crate) cull_mode: GPUCullMode,
    pub(crate) front_face: GPUFrontFace,
    pub(crate) strip_index_format: Option<GPUIndexFormat>,
    pub(crate) topology: GPUPrimitiveTopology,
    pub(crate) unclipped_depth: bool,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpumultisamplestate
pub(crate) struct GPUMultisampleState {
    pub(crate) alpha_to_coverage_enabled: bool,
    pub(crate) count: u32,
    pub(crate) mask: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpufragmentstate
pub(crate) struct GPUFragmentState {
    pub(crate) parent: GPUProgrammableStage,
    pub(crate) targets: Vec<Option<GPUColorTargetState>>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucolortargetstate
pub(crate) struct GPUColorTargetState {
    pub(crate) blend: Option<GPUBlendState>,
    pub(crate) format: GPUTextureFormat,
    pub(crate) write_mask: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpublendstate
pub(crate) struct GPUBlendState {
    pub(crate) alpha: GPUBlendComponent,
    pub(crate) color: GPUBlendComponent,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpublendcomponent
pub(crate) struct GPUBlendComponent {
    pub(crate) dst_factor: GPUBlendFactor,
    pub(crate) operation: GPUBlendOperation,
    pub(crate) src_factor: GPUBlendFactor,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpudepthstencilstate
pub(crate) struct GPUDepthStencilState {
    pub(crate) depth_bias: i32,
    pub(crate) depth_bias_clamp: f32,
    pub(crate) depth_bias_slope_scale: f32,
    pub(crate) depth_compare: Option<GPUCompareFunction>,
    pub(crate) depth_write_enabled: Option<bool>,
    pub(crate) format: GPUTextureFormat,
    pub(crate) stencil_back: GPUStencilFaceState,
    pub(crate) stencil_front: GPUStencilFaceState,
    pub(crate) stencil_read_mask: u32,
    pub(crate) stencil_write_mask: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpustencilfacestate
pub(crate) struct GPUStencilFaceState {
    pub(crate) compare: GPUCompareFunction,
    pub(crate) depth_fail_op: GPUStencilOperation,
    pub(crate) fail_op: GPUStencilOperation,
    pub(crate) pass_op: GPUStencilOperation,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuvertexstate
pub(crate) struct GPUVertexState {
    pub(crate) parent: GPUProgrammableStage,
    pub(crate) buffers: Vec<Option<GPUVertexBufferLayout>>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuvertexbufferlayout
pub(crate) struct GPUVertexBufferLayout {
    pub(crate) array_stride: u64,
    pub(crate) attributes: Vec<GPUVertexAttribute>,
    pub(crate) step_mode: GPUVertexStepMode,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuvertexattribute
pub(crate) struct GPUVertexAttribute {
    pub(crate) format: GPUVertexFormat,
    pub(crate) offset: u64,
    pub(crate) shader_location: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gputexelcopybufferlayout
pub(crate) struct GPUTexelCopyBufferLayout {
    pub(crate) bytes_per_row: Option<u32>,
    pub(crate) offset: u64,
    pub(crate) rows_per_image: Option<u32>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gputexelcopybufferinfo
pub(crate) struct GPUTexelCopyBufferInfo {
    pub(crate) parent: GPUTexelCopyBufferLayout,
    pub(crate) buffer: Ref<GPUBuffer>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gputexelcopytextureinfo
pub(crate) struct GPUTexelCopyTextureInfo {
    pub(crate) aspect: GPUTextureAspect,
    pub(crate) mip_level: u32,
    pub(crate) origin: GPUOrigin3D,
    pub(crate) texture: Ref<GPUTexture>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucopyexternalimagedestinfo
pub(crate) struct GPUCopyExternalImageDestInfo {
    pub(crate) parent: GPUTexelCopyTextureInfo,
    pub(crate) color_space: PredefinedColorSpace,
    pub(crate) premultiplied_alpha: bool,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucopyexternalimagesourceinfo
pub(crate) struct GPUCopyExternalImageSourceInfo {
    pub(crate) flip_y: bool,
    pub(crate) origin: GPUOrigin2D,
    pub(crate) source: TexImageSource,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucommandbufferdescriptor
pub(crate) struct GPUCommandBufferDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucommandencoderdescriptor
pub(crate) struct GPUCommandEncoderDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucomputepasstimestampwrites
pub(crate) struct GPUComputePassTimestampWrites {
    pub(crate) beginning_of_pass_write_index: Option<u32>,
    pub(crate) end_of_pass_write_index: Option<u32>,
    pub(crate) query_set: Ref<GPUQuerySet>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucomputepassdescriptor
pub(crate) struct GPUComputePassDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) timestamp_writes: Option<GPUComputePassTimestampWrites>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpurenderpasstimestampwrites
pub(crate) struct GPURenderPassTimestampWrites {
    pub(crate) beginning_of_pass_write_index: Option<u32>,
    pub(crate) end_of_pass_write_index: Option<u32>,
    pub(crate) query_set: Ref<GPUQuerySet>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpurenderpassdescriptor
pub(crate) struct GPURenderPassDescriptor<'vm> {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) color_attachments: MarkedVec<'vm, Option<GPURenderPassColorAttachment>>,
    pub(crate) depth_stencil_attachment: Option<GPURenderPassDepthStencilAttachment>,
    pub(crate) max_draw_count: u64,
    pub(crate) occlusion_query_set: Option<Ref<GPUQuerySet>>,
    pub(crate) timestamp_writes: Option<GPURenderPassTimestampWrites>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpurenderpasscolorattachment
#[derive(Clone, Trace)]
pub(crate) struct GPURenderPassColorAttachment {
    #[gc(untraced)]
    pub(crate) clear_value: Option<GPUColor>,
    #[gc(untraced)]
    pub(crate) depth_slice: Option<u32>,
    #[gc(untraced)]
    pub(crate) load_op: GPULoadOp,
    pub(crate) resolve_target: Option<GPUTextureOrGPUTextureView>,
    #[gc(untraced)]
    pub(crate) store_op: GPUStoreOp,
    pub(crate) view: GPUTextureOrGPUTextureView,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpurenderpassdepthstencilattachment
pub(crate) struct GPURenderPassDepthStencilAttachment {
    pub(crate) depth_clear_value: Option<f32>,
    pub(crate) depth_load_op: Option<GPULoadOp>,
    pub(crate) depth_read_only: bool,
    pub(crate) depth_store_op: Option<GPUStoreOp>,
    pub(crate) stencil_clear_value: u32,
    pub(crate) stencil_load_op: Option<GPULoadOp>,
    pub(crate) stencil_read_only: bool,
    pub(crate) stencil_store_op: Option<GPUStoreOp>,
    pub(crate) view: GPUTextureOrGPUTextureView,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpurenderpasslayout
pub(crate) struct GPURenderPassLayout {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) color_formats: Vec<Option<GPUTextureFormat>>,
    pub(crate) depth_stencil_format: Option<GPUTextureFormat>,
    pub(crate) sample_count: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpurenderbundledescriptor
pub(crate) struct GPURenderBundleDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpurenderbundleencoderdescriptor
pub(crate) struct GPURenderBundleEncoderDescriptor {
    pub(crate) parent: GPURenderPassLayout,
    pub(crate) depth_read_only: bool,
    pub(crate) stencil_read_only: bool,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuqueuedescriptor
pub(crate) struct GPUQueueDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuquerysetdescriptor
pub(crate) struct GPUQuerySetDescriptor {
    pub(crate) parent: GPUObjectDescriptorBase,
    pub(crate) count: u32,
    pub(crate) r#type: GPUQueryType,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucanvasconfiguration
pub(crate) struct GPUCanvasConfiguration {
    pub(crate) alpha_mode: GPUCanvasAlphaMode,
    pub(crate) color_space: PredefinedColorSpace,
    pub(crate) device: Ref<GPUDevice>,
    pub(crate) format: GPUTextureFormat,
    pub(crate) tone_mapping: CanvasToneMapping,
    pub(crate) usage: u32,
    pub(crate) view_formats: Vec<GPUTextureFormat>,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuuncapturederroreventinit
pub(crate) struct GPUUncapturedErrorEventInit {
    pub(crate) parent: EventInit,
    pub(crate) error: AnyGPUError,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpucolordict
#[derive(Clone, Copy)]
pub(crate) struct GPUColorDict {
    pub(crate) a: f64,
    pub(crate) b: f64,
    pub(crate) g: f64,
    pub(crate) r: f64,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuorigin2ddict
pub(crate) struct GPUOrigin2DDict {
    pub(crate) x: u32,
    pub(crate) y: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuorigin3ddict
pub(crate) struct GPUOrigin3DDict {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) z: u32,
}

/// https://gpuweb.github.io/gpuweb/#dictdef-gpuextent3ddict
pub(crate) struct GPUExtent3DDict {
    pub(crate) depth_or_array_layers: u32,
    pub(crate) height: u32,
    pub(crate) width: u32,
}

/// https://html.spec.whatwg.org/multipage/canvas.html#canvastonemapping
#[derive(Clone)]
pub(crate) struct CanvasToneMapping {
    pub(crate) mode: CanvasToneMappingMode,
}

/// https://gpuweb.github.io/gpuweb/#typedefdef-gpubindingresource
#[derive(Clone, Trace)]
pub(crate) enum GPUBindingResource {
    GPUSampler(Ref<GPUSampler>),
    GPUTexture(Ref<GPUTexture>),
    GPUTextureView(Ref<GPUTextureView>),
    GPUBuffer(Ref<GPUBuffer>),
    GPUBufferBinding(GPUBufferBinding),
    GPUExternalTexture(Ref<GPUExternalTexture>),
}

/// https://gpuweb.github.io/gpuweb/#typedefdef-gpucolor
#[derive(Clone)]
pub(crate) enum GPUColor {
    Sequence(Vec<f64>),
    GPUColorDict(GPUColorDict),
}

/// https://gpuweb.github.io/gpuweb/#typedefdef-gpuorigin2d
pub(crate) enum GPUOrigin2D {
    Sequence(Vec<u32>),
    GPUOrigin2DDict(GPUOrigin2DDict),
}

/// https://gpuweb.github.io/gpuweb/#typedefdef-gpuorigin3d
pub(crate) enum GPUOrigin3D {
    Sequence(Vec<u32>),
    GPUOrigin3DDict(GPUOrigin3DDict),
}

/// https://gpuweb.github.io/gpuweb/#typedefdef-gpuextent3d
pub(crate) enum GPUExtent3D {
    Sequence(Vec<u32>),
    GPUExtent3DDict(GPUExtent3DDict),
}

/// (GPUPipelineLayout or GPUAutoLayoutMode)
#[derive(Clone, Copy, Trace)]
pub(crate) enum GPUPipelineLayoutOrGPUAutoLayoutMode {
    GPUPipelineLayout(Ref<GPUPipelineLayout>),
    GPUAutoLayoutMode(#[gc(untraced)] GPUAutoLayoutMode),
}

/// (HTMLVideoElement or VideoFrame)
pub(crate) enum HTMLVideoElementOrVideoFrame {
    HTMLVideoElement(CppInterface),
    VideoFrame(Ref<VideoFrame>),
}

/// (GPUTexture or GPUTextureView)
#[derive(Clone, Copy, Trace)]
pub(crate) enum GPUTextureOrGPUTextureView {
    GPUTexture(Ref<GPUTexture>),
    GPUTextureView(Ref<GPUTextureView>),
}
