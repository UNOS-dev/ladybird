/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include <LibGfx/Bitmap.h>
#include <LibGfx/ColorSpace.h>
#include <LibGfx/DecodedImageFrame.h>
#include <LibGfx/YUVData.h>

namespace Web::WebCodecs {

namespace {

// The planes of a VideoFrame, as Bindings/Rust/src/web_codecs/media_resource.rs lends them.
struct PlanesToConvert {
    u8 const* y;
    size_t y_size;
    u8 const* u;
    size_t u_size;
    u8 const* v;
    size_t v_size;
    u8 const* alpha;
    size_t alpha_size;
    i32 width;
    i32 height;
    u8 bit_depth;
    bool subsampling_x;
    bool subsampling_y;
    bool alpha_is_premultiplied;
    u8 color_primaries;
    u8 transfer_characteristics;
    u8 matrix_coefficients;
    u8 video_full_range_flag;
};

}

static ErrorOr<Gfx::DecodedImageFrame> create_image(PlanesToConvert const& planes)
{
    auto cicp = Media::CodingIndependentCodePoints {
        static_cast<Media::ColorPrimaries>(planes.color_primaries),
        static_cast<Media::TransferCharacteristics>(planes.transfer_characteristics),
        static_cast<Media::MatrixCoefficients>(planes.matrix_coefficients),
        static_cast<Media::VideoFullRangeFlag>(planes.video_full_range_flag),
    };
    // NB: The conversion only reads the planes.
    auto bytes_of = [](u8 const* data, size_t size) { return Bytes { const_cast<u8*>(data), size }; };
    Optional<Gfx::YUVData::AlphaPlane> alpha_plane;
    if (planes.alpha) {
        alpha_plane = Gfx::YUVData::AlphaPlane {
            bytes_of(planes.alpha, planes.alpha_size),
            planes.alpha_is_premultiplied ? Gfx::AlphaType::Premultiplied : Gfx::AlphaType::Unpremultiplied,
        };
    }
    auto yuv_data = TRY(Gfx::YUVData::create(
        { planes.width, planes.height },
        planes.bit_depth,
        Media::Subsampling { planes.subsampling_x, planes.subsampling_y },
        cicp,
        bytes_of(planes.y, planes.y_size),
        bytes_of(planes.u, planes.u_size),
        bytes_of(planes.v, planes.v_size),
        alpha_plane));
    auto bitmap = TRY(yuv_data.to_bitmap());
    // FIXME: Map the tones of a picture of high dynamic range, as is done for those of a video element.
    return Gfx::DecodedImageFrame::create(*bitmap, TRY(Gfx::ColorSpace::from_cicp(cicp)));
}

}

extern "C" {

Gfx::DecodedImageFrame* web_video_frame_create_image(Web::WebCodecs::PlanesToConvert const* planes);

Gfx::DecodedImageFrame* web_video_frame_create_image(Web::WebCodecs::PlanesToConvert const* planes)
{
    auto image = Web::WebCodecs::create_image(*planes);
    if (image.is_error())
        return nullptr;
    return new Gfx::DecodedImageFrame { image.release_value() };
}
}
