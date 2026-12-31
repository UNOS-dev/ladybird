/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! The words that WebGPU has for wgpu's enumerations.

use serde::Deserialize;
use serde::de::IntoDeserializer;
use serde::de::value::{Error, StrDeserializer};

/// What a word of one of WebGPU's enumerations means to wgpu, or none for a word that it doesn't know.
pub fn named<'word, T: Deserialize<'word>>(word: &'word str) -> Option<T> {
    let word: StrDeserializer<'_, Error> = word.into_deserializer();
    T::deserialize(word).ok()
}

#[cfg(test)]
mod tests {
    use wgpu_types as wgt;

    use super::named;

    fn check<'word, T: serde::Deserialize<'word>>(words: &[&'word str]) {
        for word in words {
            assert!(named::<T>(word).is_some(), "{word}");
        }
    }

    #[test]
    fn wgpu_knows_the_words_of_webgpu() {
        check::<wgt::TextureFormat>(&[
            "r8unorm",
            "r8snorm",
            "r8uint",
            "r8sint",
            "r16unorm",
            "r16snorm",
            "r16uint",
            "r16sint",
            "r16float",
            "rg8unorm",
            "rg8snorm",
            "rg8uint",
            "rg8sint",
            "r32uint",
            "r32sint",
            "r32float",
            "rg16unorm",
            "rg16snorm",
            "rg16uint",
            "rg16sint",
            "rg16float",
            "rgba8unorm",
            "rgba8unorm-srgb",
            "rgba8snorm",
            "rgba8uint",
            "rgba8sint",
            "bgra8unorm",
            "bgra8unorm-srgb",
            "rgb9e5ufloat",
            "rgb10a2uint",
            "rgb10a2unorm",
            "rg11b10ufloat",
            "rg32uint",
            "rg32sint",
            "rg32float",
            "rgba16unorm",
            "rgba16snorm",
            "rgba16uint",
            "rgba16sint",
            "rgba16float",
            "rgba32uint",
            "rgba32sint",
            "rgba32float",
            "stencil8",
            "depth16unorm",
            "depth24plus",
            "depth24plus-stencil8",
            "depth32float",
            "depth32float-stencil8",
            "bc1-rgba-unorm",
            "bc1-rgba-unorm-srgb",
            "bc2-rgba-unorm",
            "bc2-rgba-unorm-srgb",
            "bc3-rgba-unorm",
            "bc3-rgba-unorm-srgb",
            "bc4-r-unorm",
            "bc4-r-snorm",
            "bc5-rg-unorm",
            "bc5-rg-snorm",
            "bc6h-rgb-ufloat",
            "bc6h-rgb-float",
            "bc7-rgba-unorm",
            "bc7-rgba-unorm-srgb",
            "etc2-rgb8unorm",
            "etc2-rgb8unorm-srgb",
            "etc2-rgb8a1unorm",
            "etc2-rgb8a1unorm-srgb",
            "etc2-rgba8unorm",
            "etc2-rgba8unorm-srgb",
            "eac-r11unorm",
            "eac-r11snorm",
            "eac-rg11unorm",
            "eac-rg11snorm",
            "astc-4x4-unorm",
            "astc-4x4-unorm-srgb",
            "astc-5x4-unorm",
            "astc-5x4-unorm-srgb",
            "astc-5x5-unorm",
            "astc-5x5-unorm-srgb",
            "astc-6x5-unorm",
            "astc-6x5-unorm-srgb",
            "astc-6x6-unorm",
            "astc-6x6-unorm-srgb",
            "astc-8x5-unorm",
            "astc-8x5-unorm-srgb",
            "astc-8x6-unorm",
            "astc-8x6-unorm-srgb",
            "astc-8x8-unorm",
            "astc-8x8-unorm-srgb",
            "astc-10x5-unorm",
            "astc-10x5-unorm-srgb",
            "astc-10x6-unorm",
            "astc-10x6-unorm-srgb",
            "astc-10x8-unorm",
            "astc-10x8-unorm-srgb",
            "astc-10x10-unorm",
            "astc-10x10-unorm-srgb",
            "astc-12x10-unorm",
            "astc-12x10-unorm-srgb",
            "astc-12x12-unorm",
            "astc-12x12-unorm-srgb",
        ]);
        check::<wgt::VertexFormat>(&[
            "uint8",
            "uint8x2",
            "uint8x4",
            "sint8",
            "sint8x2",
            "sint8x4",
            "unorm8",
            "unorm8x2",
            "unorm8x4",
            "snorm8",
            "snorm8x2",
            "snorm8x4",
            "uint16",
            "uint16x2",
            "uint16x4",
            "sint16",
            "sint16x2",
            "sint16x4",
            "unorm16",
            "unorm16x2",
            "unorm16x4",
            "snorm16",
            "snorm16x2",
            "snorm16x4",
            "float16",
            "float16x2",
            "float16x4",
            "float32",
            "float32x2",
            "float32x3",
            "float32x4",
            "uint32",
            "uint32x2",
            "uint32x3",
            "uint32x4",
            "sint32",
            "sint32x2",
            "sint32x3",
            "sint32x4",
            "unorm10-10-10-2",
            "unorm8x4-bgra",
        ]);
        check::<wgt::TextureDimension>(&["1d", "2d", "3d"]);
        check::<wgt::TextureViewDimension>(&["1d", "2d", "2d-array", "cube", "cube-array", "3d"]);
        check::<wgt::TextureAspect>(&["all", "stencil-only", "depth-only"]);
        check::<wgt::AddressMode>(&["clamp-to-edge", "repeat", "mirror-repeat"]);
        check::<wgt::FilterMode>(&["nearest", "linear"]);
        check::<wgt::MipmapFilterMode>(&["nearest", "linear"]);
        check::<wgt::CompareFunction>(&[
            "never",
            "less",
            "equal",
            "less-equal",
            "greater",
            "not-equal",
            "greater-equal",
            "always",
        ]);
        check::<wgt::PrimitiveTopology>(&[
            "point-list",
            "line-list",
            "line-strip",
            "triangle-list",
            "triangle-strip",
        ]);
        check::<wgt::FrontFace>(&["ccw", "cw"]);
        check::<wgt::BlendFactor>(&[
            "zero",
            "one",
            "src",
            "one-minus-src",
            "src-alpha",
            "one-minus-src-alpha",
            "dst",
            "one-minus-dst",
            "dst-alpha",
            "one-minus-dst-alpha",
            "src-alpha-saturated",
            "constant",
            "one-minus-constant",
            "src1",
            "one-minus-src1",
            "src1-alpha",
            "one-minus-src1-alpha",
        ]);
        check::<wgt::BlendOperation>(&["add", "subtract", "reverse-subtract", "min", "max"]);
        check::<wgt::StencilOperation>(&[
            "keep",
            "zero",
            "replace",
            "invert",
            "increment-clamp",
            "decrement-clamp",
            "increment-wrap",
            "decrement-wrap",
        ]);
        check::<wgt::IndexFormat>(&["uint16", "uint32"]);
        check::<wgt::VertexStepMode>(&["vertex", "instance"]);
    }

    #[test]
    fn other_words_mean_nothing() {
        assert!(named::<wgt::TextureFormat>("rgba9unorm").is_none());
        assert!(named::<wgt::FilterMode>("Linear").is_none());
    }
}
