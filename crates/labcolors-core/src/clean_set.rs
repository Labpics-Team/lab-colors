//! Точная package-pinned конвенция над финальными encoded-sRGB8 байтами.
//!
//! Выпуск v2 связывает условную дискретную номинальную модель и полный
//! воспроизводимый вывод. Predicate включается только явным constraint Program;
//! человеческий допуск или право автоматической публикации из него не следуют.

use crate::Srgb8;

const CODEC_HEADER_BYTES: usize = 8;
const CODEC_OFFSET_COUNT: usize = 257;
const CODEC_OFFSET_BYTES: usize = CODEC_OFFSET_COUNT * 2;
const CODEC_BODY_OFFSET: usize = CODEC_HEADER_BYTES + CODEC_OFFSET_BYTES;
const CODEC_RECORD_BYTES: usize = 3;

const CODEC: &[u8] =
    include_bytes!("../contracts/clean-set-srgb8-v2/point-clean-set-srgb8-column-rle-v1.bin");

const _: () = {
    let [b'L', b'P', b'C', b'C', 1, 1, 0, 0, ..] = CODEC else {
        panic!("expected the LPCC column-RLE codec");
    };
    let records = u16::from_be_bytes([CODEC[CODEC_BODY_OFFSET - 2], CODEC[CODEC_BODY_OFFSET - 1]]);
    assert!(CODEC.len() == CODEC_BODY_OFFSET + records as usize * CODEC_RECORD_BYTES);
};

pub(crate) const EXACT_NOMINAL_SRGB8_CLEAN_SET_RELEASE_SHA256_V2: [u8; 32] = [
    0xa8, 0x14, 0x3b, 0x9e, 0xec, 0x6e, 0xc7, 0x15, 0xee, 0x4a, 0xbd, 0xb0, 0x60, 0x5c, 0xa5, 0x7d,
    0x10, 0x9b, 0x27, 0x1d, 0x05, 0x52, 0xe8, 0x0f, 0xb8, 0x1a, 0xe5, 0xcd, 0x44, 0x48, 0x16, 0x74,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RejectedBlueIntervalV1 {
    None,
    Closed { lo: u8, hi: u8 },
}

impl RejectedBlueIntervalV1 {
    #[cfg(test)]
    pub(crate) const fn contains_closed(self, blue: u8) -> bool {
        match self {
            Self::None => false,
            Self::Closed { lo, hi } => lo <= blue && blue <= hi,
        }
    }

    #[cfg(test)]
    pub(crate) const fn raw_pair_v1(self) -> [u8; 2] {
        match self {
            Self::None => [u8::MAX, 0],
            Self::Closed { lo, hi } => [lo, hi],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExactNominalSrgb8CleanSetDecisionV1 {
    Accepted,
    Rejected(ClosedRejectedBlueIntervalV1),
}

/// Непустой closed interval отделён от table-sentinel типом: evidence
/// `Rejected(None)` невозможно собрать даже внутри соседнего модуля.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClosedRejectedBlueIntervalV1 {
    lo: u8,
    hi: u8,
}

impl ClosedRejectedBlueIntervalV1 {
    const fn from_canonical_table(lo: u8, hi: u8) -> Self {
        Self { lo, hi }
    }

    pub(crate) const fn endpoints(self) -> [u8; 2] {
        [self.lo, self.hi]
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ExactNominalSrgb8CleanSetV2;

impl ExactNominalSrgb8CleanSetV2 {
    /// The rejected chromatic body is the preimage of the convex scaled
    /// object-colour solid under a linear map of decoded RGB (NOMINAL-SPEC.md).
    /// Monotone channel decoding maps the box into the hull of its eight
    /// corners. All eight being inside excludes the whole box, except for the
    /// separately accepted neutral axis, which can cross its interior.
    pub(crate) fn intersects_box(self, lower: [u8; 3], upper: [u8; 3]) -> bool {
        if lower[0].max(lower[1]).max(lower[2]) <= upper[0].min(upper[1]).min(upper[2]) {
            return true;
        }
        for red in [lower[0], upper[0]] {
            for green in [lower[1], upper[1]] {
                match self.rejected_blue_interval(red, green) {
                    RejectedBlueIntervalV1::Closed { lo, hi }
                        if lo <= lower[2] && upper[2] <= hi => {}
                    _ => return true,
                }
            }
        }
        false
    }

    pub(crate) fn classify(self, color: Srgb8) -> ExactNominalSrgb8CleanSetDecisionV1 {
        // Нейтральная ось входит в declared set отдельным exact union: таблица
        // описывает только chromatic complement и не вправе её исключить.
        if color.is_achromatic() {
            return ExactNominalSrgb8CleanSetDecisionV1::Accepted;
        }

        let [red, green, blue] = color.bytes();
        let interval = self.rejected_blue_interval(red, green);
        match interval {
            RejectedBlueIntervalV1::Closed { lo, hi } if lo <= blue && blue <= hi => {
                ExactNominalSrgb8CleanSetDecisionV1::Rejected(
                    ClosedRejectedBlueIntervalV1::from_canonical_table(lo, hi),
                )
            }
            RejectedBlueIntervalV1::None | RejectedBlueIntervalV1::Closed { .. } => {
                ExactNominalSrgb8CleanSetDecisionV1::Accepted
            }
        }
    }

    pub(crate) fn rejected_blue_interval(self, red: u8, green: u8) -> RejectedBlueIntervalV1 {
        let column = usize::from(green);
        let mut lower = usize::from(codec_offset(column));
        let mut upper = usize::from(codec_offset(column + 1));

        // Каждый content-bound column непуст и начинается с red=0. Ищем
        // последний run start, не превосходящий вход: максимум семь probes.
        while lower + 1 < upper {
            let middle = lower + (upper - lower) / 2;
            if codec_record(middle)[0] <= red {
                lower = middle;
            } else {
                upper = middle;
            }
        }

        let [_red_start, lo, hi] = codec_record(lower);
        match [lo, hi] {
            [u8::MAX, 0] => RejectedBlueIntervalV1::None,
            [lo, hi] => RejectedBlueIntervalV1::Closed { lo, hi },
        }
    }
}

#[cfg(test)]
pub(crate) const fn exact_nominal_srgb8_clean_set_codec_v1() -> &'static [u8] {
    CODEC
}

fn codec_offset(index: usize) -> u16 {
    let byte = CODEC_HEADER_BYTES + index * 2;
    u16::from_be_bytes([CODEC[byte], CODEC[byte + 1]])
}

fn codec_record(index: usize) -> [u8; CODEC_RECORD_BYTES] {
    let byte = CODEC_BODY_OFFSET + index * CODEC_RECORD_BYTES;
    [CODEC[byte], CODEC[byte + 1], CODEC[byte + 2]]
}
