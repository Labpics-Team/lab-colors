/// Конечная нормированная позиция на цветовой кривой.
///
/// Задаёт долю декартовой интерполяции между двумя физическими цветами LCS.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct CurvePosition(f64);

/// Причина, по которой скаляр нельзя преобразовать в [`CurvePosition`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurvePositionError {
    NonFinite,
    OutsideUnitInterval,
}

impl CurvePosition {
    pub const START: Self = Self(0.0);
    pub const MIDPOINT: Self = Self(0.5);
    pub const END: Self = Self(1.0);

    pub fn new(value: f64) -> Result<Self, CurvePositionError> {
        if !value.is_finite() {
            return Err(CurvePositionError::NonFinite);
        }
        if !(0.0..=1.0).contains(&value) {
            return Err(CurvePositionError::OutsideUnitInterval);
        }
        // Каноническая запись отождествляет `-0.0` и `0.0`, не включая
        // несущественный знаковый бит IEEE в идентичность значения.
        Ok(Self(if value == 0.0 { 0.0 } else { value }))
    }

    pub const fn get(self) -> f64 {
        self.0
    }
}

impl TryFrom<f64> for CurvePosition {
    type Error = CurvePositionError;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl std::fmt::Display for CurvePositionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NonFinite => f.write_str("curve position must be finite"),
            Self::OutsideUnitInterval => {
                f.write_str("curve position must be within the closed interval [0, 1]")
            }
        }
    }
}

impl std::error::Error for CurvePositionError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_position_rejects_nonfinite_and_out_of_domain_values() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                CurvePosition::try_from(value),
                Err(CurvePositionError::NonFinite)
            );
        }
        for value in [
            -f64::from_bits(1),
            f64::from_bits(1.0_f64.to_bits() + 1),
            -f64::MAX,
            f64::MAX,
        ] {
            assert_eq!(
                CurvePosition::try_from(value),
                Err(CurvePositionError::OutsideUnitInterval)
            );
        }
        assert_eq!(CurvePosition::try_from(-0.0).unwrap().get().to_bits(), 0);
        assert_eq!(CurvePosition::try_from(1.0).unwrap().get(), 1.0);
    }
}
