//! Order a byte threshold in one set of gradient stops against a threshold in
//! another. The segment endpoints are the original binary64 values in [0, 1].
use super::SegmentCoordinate;
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy)]
pub(crate) struct GradientPosition {
    start: f64,
    end: f64,
    local: SegmentCoordinate,
}

impl GradientPosition {
    pub(crate) fn new(start: f64, end: f64, local: SegmentCoordinate) -> Self {
        debug_assert!(0.0 <= start && start < end && end <= 1.0);
        Self { start, end, local }
    }

    pub(crate) fn compare(self, other: Self) -> Ordering {
        if self.start == other.start && self.end == other.end {
            return self.local.cmp(&other.local);
        }
        if let (Some(left), Some(right)) = (self.stop(), other.stop()) {
            // Admitted stops are finite and canonicalize signed zero. They
            // already have exact binary64 positions, even on different grids.
            return left.total_cmp(&right);
        }
        let d = u32::from(self.local.denominator());
        let p = u32::from(self.local.numerator());
        let e = u32::from(other.local.denominator());
        let q = u32::from(other.local.numerator());
        // Common positive denominator d*e. The physical line is interpolated
        // between original stops, including positions below the first f64.
        let left = weighted(self.start, (d - p) * e, self.end, p * e);
        let right = weighted(other.start, (e - q) * d, other.end, q * d);
        left.iter().rev().cmp(right.iter().rev())
    }

    fn stop(self) -> Option<f64> {
        if self.local == SegmentCoordinate::ZERO {
            Some(self.start)
        } else if self.local == SegmentCoordinate::ONE {
            Some(self.end)
        } else {
            None
        }
    }
}

// In units of 2^-1074, an endpoint is at most 2^1074. The two
// nonnegative weights sum to at most u16::MAX², so 18 limbs suffice.
fn weighted(a: f64, wa: u32, b: f64, wb: u32) -> [u64; 18] {
    let mut limbs = [0; 18];
    for (value, weight) in [(a, wa), (b, wb)] {
        if value == 0.0 || weight == 0 {
            continue;
        }
        let bits = value.to_bits();
        let exponent = (bits >> 52) as usize;
        let fraction = bits & ((1_u64 << 52) - 1);
        let (significand, shift) = if exponent == 0 {
            (fraction, 0)
        } else {
            ((1_u64 << 52) | fraction, exponent - 1)
        };
        let product = u128::from(significand) * u128::from(weight);
        let (word, offset) = (shift / 64, shift % 64);
        let mut carry = 0;
        for (i, part) in [product as u64, (product >> 64) as u64]
            .into_iter()
            .enumerate()
        {
            let sum = (u128::from(part) << offset) + u128::from(limbs[word + i]) + carry;
            limbs[word + i] = sum as u64;
            carry = sum >> 64;
        }
        let mut i = word + 2;
        while carry != 0 {
            let sum = u128::from(limbs[i]) + carry;
            limbs[i] = sum as u64;
            carry = sum >> 64;
            i += 1;
        }
    }
    limbs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_subnormal_positions_and_equal_events_in_distinct_segments() {
        let min = f64::from_bits(1);
        let half = SegmentCoordinate::ratio(1, 2);
        let third = SegmentCoordinate::ratio(1, 3);
        let subnormal_half = GradientPosition::new(0.0, min, half);
        let global_zero = GradientPosition::new(0.0, 1.0, SegmentCoordinate::ZERO);
        assert_eq!(subnormal_half.compare(global_zero), Ordering::Greater);
        assert_eq!(
            subnormal_half.compare(GradientPosition::new(0.0, min, third)),
            Ordering::Greater
        );
        assert_eq!(
            GradientPosition::new(0.0, 0.75, third).compare(GradientPosition::new(0.0, 0.5, half)),
            Ordering::Equal
        );
        let below_one = f64::from_bits(1.0_f64.to_bits() - 1);
        assert_eq!(
            GradientPosition::new(min, 1.0, half).compare(GradientPosition::new(0.0, 1.0, half)),
            Ordering::Greater
        );
        assert_eq!(
            GradientPosition::new(below_one, 1.0, half).compare(GradientPosition::new(
                0.0,
                1.0,
                SegmentCoordinate::ONE
            )),
            Ordering::Less
        );
    }
}
