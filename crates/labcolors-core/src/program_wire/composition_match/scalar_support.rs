//! For one varying material below full opacity, the opaque barrier and the
//! retained substrate are fixed. As alpha grows, coats can only enter the pass
//! and each retained opacity can only grow. At equal length the same coats
//! survive. This remains true for rounded products and underflow. Exactly 1
//! can hide a whole prefix, so check that value separately.
use super::{MaterialOpacityTrial, RasterOpacityDomains, SourceOverStack};
use crate::cleanliness::raster_reference::MAX_RASTER_OPACITY_TRIALS as LIMIT;
use std::{cmp::Ordering, collections::HashMap};

pub(super) fn position<S: Eq>(
    reference: &SourceOverStack<S>,
    pass: &SourceOverStack<S, u32>,
) -> Ordering {
    if reference.surface != pass.surface {
        return Ordering::Less;
    }
    pass.coats.len().cmp(&reference.coats.len()).then_with(|| {
        pass.coats
            .iter()
            .map(|coat| coat.opacity().to_bits())
            .cmp(reference.coats.iter().map(|coat| coat.opacity().to_bits()))
    })
}

struct Scalar {
    port: usize,
    by_opacity: Vec<usize>,
    opaque: Option<usize>,
}

/// Intersect each large single-port domain with its own registered reference
/// passes. A single layout projection advances every independent binary search.
/// The returned ranks are in the designer's original preference order.
pub(super) fn compatible<S: Eq, E>(
    domains: &RasterOpacityDomains,
    groups: &[usize],
    roots: &[Option<usize>],
    reference: &[SourceOverStack<S>],
    structure: &mut impl FnMut(MaterialOpacityTrial<'_>) -> Result<Vec<SourceOverStack<S, u32>>, E>,
) -> Result<HashMap<usize, Vec<usize>>, E> {
    let mut members = vec![0; groups.len()];
    for &group in groups {
        members[group] += 1;
    }
    let mut visible = vec![false; groups.len()];
    for &group in roots.iter().flatten() {
        visible[group] = true;
    }
    let mut scalar_of = vec![None; groups.len()];
    let mut scalars = Vec::new();
    for (port, input) in domains.inputs().iter().enumerate() {
        let count = RasterOpacityDomains::count(input);
        if !visible[port] || members[port] != 1 || count <= LIMIT {
            continue;
        }
        let mut by_opacity: Vec<_> = (0..count).collect();
        by_opacity.sort_unstable_by_key(|&rank| input.choice_at(rank).value().to_bits());
        let opaque = if by_opacity
            .last()
            .is_some_and(|&rank| input.choice_at(rank).value() == 1.0)
        {
            by_opacity.pop()
        } else {
            None
        };
        scalar_of[port] = Some(scalars.len());
        scalars.push(Scalar {
            port,
            by_opacity,
            opaque,
        });
    }
    if scalars.is_empty() {
        return Ok(HashMap::new());
    }
    let root_scalars: Vec<_> = roots
        .iter()
        .map(|group| group.and_then(|g| scalar_of[g]))
        .collect();
    let mut positions = |ranks: &[usize]| -> Result<Vec<Ordering>, E> {
        let passes = structure(domains.trial(ranks))?;
        let mut result = vec![Ordering::Equal; scalars.len()];
        for ((old, pass), index) in reference.iter().zip(passes.iter()).zip(&root_scalars) {
            if let Some(i) = *index {
                result[i] = result[i].then_with(|| position(old, pass));
            }
        }
        Ok(result)
    };
    let mut ranks = vec![0; groups.len()];
    let mut bound = |mut low: Vec<usize>, include_equal| -> Result<Vec<usize>, E> {
        let mut high: Vec<_> = scalars.iter().map(|s| s.by_opacity.len()).collect();
        while low != high {
            for (i, scalar) in scalars.iter().enumerate() {
                if low[i] < high[i] {
                    ranks[scalar.port] = scalar.by_opacity[low[i].midpoint(high[i])];
                }
            }
            for (i, order) in positions(&ranks)?.into_iter().enumerate() {
                if low[i] == high[i] {
                    continue;
                }
                let mid = low[i].midpoint(high[i]);
                if order.is_lt() || (include_equal && order.is_eq()) {
                    low[i] = mid + 1;
                } else {
                    high[i] = mid;
                }
            }
        }
        Ok(low)
    };
    let first = bound(vec![0; scalars.len()], false)?;
    let end = bound(first.clone(), true)?;
    let opaque_positions = if scalars.iter().any(|s| s.opaque.is_some()) {
        for scalar in &scalars {
            ranks[scalar.port] = scalar.opaque.unwrap_or(0);
        }
        positions(&ranks)?
    } else {
        Vec::new()
    };
    let mut supported = HashMap::with_capacity(scalars.len());
    for (i, scalar) in scalars.into_iter().enumerate() {
        let mut ranks = scalar.by_opacity[first[i]..end[i]].to_vec();
        ranks.extend(scalar.opaque.filter(|_| opaque_positions[i].is_eq()));
        ranks.sort_unstable();
        supported.insert(scalar.port, ranks);
    }
    Ok(supported)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Srgb8;
    use crate::appearance::OpacityInputId;
    use crate::composition::AdmittedOpacityV1 as Alpha;
    use crate::program_session::{OpacityAlternativesV1, OpacityInput};
    use crate::program_wire::CompositionCoat;

    fn draw<P: Copy>(paint: P, ground: u32, a: f64, use_full: bool) -> SourceOverStack<u32, P> {
        let mut stack = SourceOverStack::new(ground);
        for alpha in [
            0.25,
            if use_full { a * a } else { 0.0 },
            a * f64::from_bits(2),
        ] {
            stack.push(CompositionCoat::new(paint, alpha).expect("unit-interval product"));
        }
        stack
    }

    #[test]
    fn exact_scalar_intervals_agree_with_exhaustion_at_underflow_and_opaque_boundaries() {
        // Author order deliberately differs from physical order.
        let choices: Vec<_> = (0..256)
            .map(|i| f64::from((i * 137) % 256) / 255.0)
            .collect();
        let alternatives = choices[1..]
            .iter()
            .map(|&a| Alpha::new(a).expect("byte opacity"))
            .collect();
        let domains = RasterOpacityDomains::new(vec![OpacityInput::selected(
            OpacityInputId::new(1),
            choices[0],
            OpacityAlternativesV1::Values(alternatives),
        )]);
        for use_full in [false, true] {
            for same_ground in [false, true] {
                for &target in &[choices[0], 0.25, choices[31], choices[189], 0.75, 1.0] {
                    let reference =
                        draw(Srgb8::new([0; 3]), u32::from(same_ground), target, use_full);
                    let expected: Vec<_> = choices
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &a)| {
                            let pass = draw(Srgb8::new([0; 3]), 1, a, use_full);
                            (pass == reference).then_some(i)
                        })
                        .collect();
                    let found =
                        compatible(&domains, &[0], &[Some(0)], &[reference], &mut |trial| {
                            let (_, a) = trial.ports().next().expect("one declared material");
                            Ok::<_, ()>(vec![draw(7, 1, a, use_full)])
                        })
                        .expect("infallible reference renderer");
                    assert_eq!(
                        found[&0], expected,
                        "alpha={target}, full={use_full}, ground={same_ground}"
                    );
                }
            }
        }
    }
}
