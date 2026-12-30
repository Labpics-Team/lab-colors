use super::*;

pub(super) fn tone_position(source: Srgb8, domain: AssignmentDomainV1) -> u8 {
    let lightness = lab(source)[0].clamp(0.0, 1.0);
    match domain {
        AssignmentDomainV1::Gray { .. } => {
            color_at_lightness(Srgb8::new([0; 3]), lightness).bytes()[0]
        }
        AssignmentDomainV1::Palette(colors) => {
            let index = colors.binary_search(&source).unwrap_or_else(|next| next);
            (index.min(colors.len() - 1) * 255 / (colors.len() - 1).max(1)) as u8
        }
        AssignmentDomainV1::Cube { .. } => (255.0 * lightness).round() as u8,
    }
}

pub(super) fn tone_source(anchor: Srgb8, domain: AssignmentDomainV1, step: u8) -> Srgb8 {
    match domain {
        AssignmentDomainV1::Gray { .. } => Srgb8::new([step; 3]),
        AssignmentDomainV1::Palette(colors) => colors[usize::from(step) * (colors.len() - 1) / 255],
        AssignmentDomainV1::Cube { .. } => color_at_lightness(anchor, f64::from(step) / 255.0),
    }
}

pub(super) fn steps_at_distance(pivot: u8, distance: u8) -> impl Iterator<Item = u8> {
    [
        pivot.checked_sub(distance),
        pivot.checked_add(distance).filter(|_| distance != 0),
    ]
    .into_iter()
    .flatten()
}

/// The origin can be off the pigment's identity ray after inverse compositing.
/// Gray domains walk actual source bytes. Chromatic domains sample a finite
/// gamut-mapped ray; exhausting it says nothing about other RGB sources.
pub(super) fn source_on_tonal_ray(
    origin: Srgb8,
    anchor: Srgb8,
    domain: AssignmentDomainV1,
    mut accept: impl FnMut(Srgb8) -> Option<bool>,
) -> Option<Srgb8> {
    if accept(origin)? {
        return Some(origin);
    }
    if let AssignmentDomainV1::Palette(colors) = domain {
        for &source in colors {
            if source != origin && accept(source)? {
                return Some(source);
            }
        }
        return None;
    }
    let pivot = tone_position(origin, domain);
    for distance in 0..=u8::MAX {
        for step in steps_at_distance(pivot, distance) {
            let source = tone_source(anchor, domain, step);
            if accept(source)? {
                return Some(source);
            }
        }
    }
    None
}
