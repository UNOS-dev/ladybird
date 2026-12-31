/*
 * Copyright (c) 2026-present, the Ladybird developers.
 *
 * SPDX-License-Identifier: BSD-2-Clause
 */

//! VideoColorSpace, https://w3c.github.io/webcodecs/#videocolorspace

use libjs_rust::api::Trace;
use libmedia_rust::color::coding_independent_code_points::{
    CodingIndependentCodePoints, ColorPrimaries, MatrixCoefficients, TransferCharacteristics, VideoFullRangeFlag,
};

use super::sent::{Received, Sent};
use crate::bindings::WebIdlResult;
use crate::bindings::interface::Wrappable;
use crate::bindings::world::BrandedCallContext;

// https://w3c.github.io/webcodecs/#enumdef-videocolorprimaries
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum VideoColorPrimaries {
    Bt709,
    Bt470bg,
    Smpte170m,
    Bt2020,
    Smpte432,
}

// https://w3c.github.io/webcodecs/#enumdef-videotransfercharacteristics
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum VideoTransferCharacteristics {
    Bt709,
    Smpte170m,
    Iec6196621,
    Linear,
    Pq,
    Hlg,
}

// https://w3c.github.io/webcodecs/#enumdef-videomatrixcoefficients
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum VideoMatrixCoefficients {
    Rgb,
    Bt709,
    Bt470bg,
    Smpte170m,
    Bt2020Ncl,
}

// https://w3c.github.io/webcodecs/#dictdef-videocolorspaceinit
#[derive(Clone, Copy, Default)]
pub(crate) struct VideoColorSpaceInit {
    pub(crate) full_range: Option<bool>,
    pub(crate) matrix: Option<VideoMatrixCoefficients>,
    pub(crate) primaries: Option<VideoColorPrimaries>,
    pub(crate) transfer: Option<VideoTransferCharacteristics>,
}

const ALL_PRIMARIES: [VideoColorPrimaries; 5] = [
    VideoColorPrimaries::Bt709,
    VideoColorPrimaries::Bt470bg,
    VideoColorPrimaries::Smpte170m,
    VideoColorPrimaries::Bt2020,
    VideoColorPrimaries::Smpte432,
];
const ALL_TRANSFERS: [VideoTransferCharacteristics; 6] = [
    VideoTransferCharacteristics::Bt709,
    VideoTransferCharacteristics::Smpte170m,
    VideoTransferCharacteristics::Iec6196621,
    VideoTransferCharacteristics::Linear,
    VideoTransferCharacteristics::Pq,
    VideoTransferCharacteristics::Hlg,
];
const ALL_MATRICES: [VideoMatrixCoefficients; 5] = [
    VideoMatrixCoefficients::Rgb,
    VideoMatrixCoefficients::Bt709,
    VideoMatrixCoefficients::Bt470bg,
    VideoMatrixCoefficients::Smpte170m,
    VideoMatrixCoefficients::Bt2020Ncl,
];

impl VideoColorSpaceInit {
    pub(super) fn send(&self, sent: &mut Sent) {
        sent.one_of(&ALL_PRIMARIES, self.primaries);
        sent.one_of(&ALL_TRANSFERS, self.transfer);
        sent.one_of(&ALL_MATRICES, self.matrix);
        sent.one_of(&[false, true], self.full_range);
    }

    pub(super) fn receive(received: &mut Received) -> Option<Self> {
        Some(Self {
            primaries: received.one_of(&ALL_PRIMARIES)?,
            transfer: received.one_of(&ALL_TRANSFERS)?,
            matrix: received.one_of(&ALL_MATRICES)?,
            full_range: received.one_of(&[false, true])?,
        })
    }

    // https://w3c.github.io/webcodecs/#srgb-color-space
    pub(super) const SRGB: Self = Self {
        primaries: Some(VideoColorPrimaries::Bt709),
        transfer: Some(VideoTransferCharacteristics::Iec6196621),
        matrix: Some(VideoMatrixCoefficients::Rgb),
        full_range: Some(true),
    };

    // https://w3c.github.io/webcodecs/#rec709-color-space
    pub(super) const REC709: Self = Self {
        primaries: Some(VideoColorPrimaries::Bt709),
        transfer: Some(VideoTransferCharacteristics::Bt709),
        matrix: Some(VideoMatrixCoefficients::Bt709),
        full_range: Some(false),
    };

    /// The color space that the code points name, as far as WebCodecs has a name for them.
    pub(super) fn of_code_points(cicp: CodingIndependentCodePoints) -> Self {
        Self {
            primaries: match cicp.color_primaries() {
                ColorPrimaries::BT709 => Some(VideoColorPrimaries::Bt709),
                ColorPrimaries::BT470BG => Some(VideoColorPrimaries::Bt470bg),
                ColorPrimaries::BT601 => Some(VideoColorPrimaries::Smpte170m),
                ColorPrimaries::BT2020 => Some(VideoColorPrimaries::Bt2020),
                ColorPrimaries::SMPTE432 => Some(VideoColorPrimaries::Smpte432),
                _ => None,
            },
            transfer: match cicp.transfer_characteristics() {
                TransferCharacteristics::BT709 => Some(VideoTransferCharacteristics::Bt709),
                TransferCharacteristics::BT601 => Some(VideoTransferCharacteristics::Smpte170m),
                TransferCharacteristics::SRGB => Some(VideoTransferCharacteristics::Iec6196621),
                TransferCharacteristics::Linear => Some(VideoTransferCharacteristics::Linear),
                TransferCharacteristics::SMPTE2084 => Some(VideoTransferCharacteristics::Pq),
                TransferCharacteristics::HLG => Some(VideoTransferCharacteristics::Hlg),
                _ => None,
            },
            matrix: match cicp.matrix_coefficients() {
                MatrixCoefficients::Identity => Some(VideoMatrixCoefficients::Rgb),
                MatrixCoefficients::BT709 => Some(VideoMatrixCoefficients::Bt709),
                MatrixCoefficients::BT470BG => Some(VideoMatrixCoefficients::Bt470bg),
                MatrixCoefficients::BT601 => Some(VideoMatrixCoefficients::Smpte170m),
                MatrixCoefficients::BT2020NonConstantLuminance => Some(VideoMatrixCoefficients::Bt2020Ncl),
                _ => None,
            },
            full_range: match cicp.video_full_range_flag() {
                VideoFullRangeFlag::Studio => Some(false),
                VideoFullRangeFlag::Full => Some(true),
                _ => None,
            },
        }
    }

    /// The code points to convert samples of the color space by, where what it does not say is as in BT.709.
    pub(super) fn code_points(&self) -> CodingIndependentCodePoints {
        CodingIndependentCodePoints::new(
            match self.primaries {
                None | Some(VideoColorPrimaries::Bt709) => ColorPrimaries::BT709,
                Some(VideoColorPrimaries::Bt470bg) => ColorPrimaries::BT470BG,
                Some(VideoColorPrimaries::Smpte170m) => ColorPrimaries::BT601,
                Some(VideoColorPrimaries::Bt2020) => ColorPrimaries::BT2020,
                Some(VideoColorPrimaries::Smpte432) => ColorPrimaries::SMPTE432,
            },
            match self.transfer {
                None | Some(VideoTransferCharacteristics::Bt709) => TransferCharacteristics::BT709,
                Some(VideoTransferCharacteristics::Smpte170m) => TransferCharacteristics::BT601,
                Some(VideoTransferCharacteristics::Iec6196621) => TransferCharacteristics::SRGB,
                Some(VideoTransferCharacteristics::Linear) => TransferCharacteristics::Linear,
                Some(VideoTransferCharacteristics::Pq) => TransferCharacteristics::SMPTE2084,
                Some(VideoTransferCharacteristics::Hlg) => TransferCharacteristics::HLG,
            },
            match self.matrix {
                None | Some(VideoMatrixCoefficients::Bt709) => MatrixCoefficients::BT709,
                Some(VideoMatrixCoefficients::Rgb) => MatrixCoefficients::Identity,
                Some(VideoMatrixCoefficients::Bt470bg) => MatrixCoefficients::BT470BG,
                Some(VideoMatrixCoefficients::Smpte170m) => MatrixCoefficients::BT601,
                Some(VideoMatrixCoefficients::Bt2020Ncl) => MatrixCoefficients::BT2020NonConstantLuminance,
            },
            if self.full_range == Some(true) {
                VideoFullRangeFlag::Full
            } else {
                VideoFullRangeFlag::Studio
            },
        )
    }
}

// https://w3c.github.io/webcodecs/#videocolorspace
#[derive(Trace)]
pub(crate) struct VideoColorSpace {
    #[gc(untraced)]
    values: VideoColorSpaceInit,
}

impl Wrappable for VideoColorSpace {}

impl VideoColorSpace {
    pub(super) fn new(values: VideoColorSpaceInit) -> Self {
        Self { values }
    }

    // https://w3c.github.io/webcodecs/#dom-videocolorspace-videocolorspace
    pub(crate) fn construct(_: &BrandedCallContext<'_>, init: VideoColorSpaceInit) -> WebIdlResult<Self> {
        Ok(Self::new(init))
    }

    // https://w3c.github.io/webcodecs/#dom-videocolorspace-primaries
    pub(crate) fn primaries(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<VideoColorPrimaries>> {
        Ok(self.values.primaries)
    }

    // https://w3c.github.io/webcodecs/#dom-videocolorspace-transfer
    pub(crate) fn transfer(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<VideoTransferCharacteristics>> {
        Ok(self.values.transfer)
    }

    // https://w3c.github.io/webcodecs/#dom-videocolorspace-matrix
    pub(crate) fn matrix(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<VideoMatrixCoefficients>> {
        Ok(self.values.matrix)
    }

    // https://w3c.github.io/webcodecs/#dom-videocolorspace-fullrange
    pub(crate) fn full_range(&self, _: &BrandedCallContext<'_>) -> WebIdlResult<Option<bool>> {
        Ok(self.values.full_range)
    }
}
