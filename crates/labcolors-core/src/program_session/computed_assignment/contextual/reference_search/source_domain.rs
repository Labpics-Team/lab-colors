//! A quantized hue ray can miss an admissible chromatic pigment even when
//! a nearby RGB is inside the authored identity. Visit actual source codes
//! by increasing total byte movement. This only orders probes. The caller
//! supplies their remaining work and the normal program ranks complete frames.
use super::{AssignmentDomainV1, Srgb8};

#[derive(Clone, Copy)]
struct Axis {
    origin: u16,
    lower: u16,
    upper: u16,
}

impl Axis {
    fn reach(self) -> u16 {
        (self.origin - self.lower).max(self.upper - self.origin)
    }

    fn at(self, steps: u16) -> impl Iterator<Item = u8> {
        [
            self.origin.checked_sub(steps).filter(|&v| v >= self.lower),
            (steps != 0 && self.origin + steps <= self.upper).then_some(self.origin + steps),
        ]
        .into_iter()
        .flatten()
        .map(|value| value as u8)
    }
}

pub(super) fn nearby(
    domain: AssignmentDomainV1,
    origin: Srgb8,
    mut accept: impl FnMut(Srgb8) -> Option<bool>,
) -> Option<Srgb8> {
    let AssignmentDomainV1::Cube { lower, upper } = domain else {
        return None;
    };
    let [r, g, b] = std::array::from_fn(|i| Axis {
        origin: u16::from(origin.bytes()[i].clamp(lower[i], upper[i])),
        lower: u16::from(lower[i]),
        upper: u16::from(upper[i]),
    });
    // Each distance tuple below has at least one real RGB in the box.
    // The traversal allocates nothing and stops as soon as accept runs out of work.
    for total in 0..=r.reach() + g.reach() + b.reach() {
        for dr in total.saturating_sub(g.reach() + b.reach())..=total.min(r.reach()) {
            let rest = total - dr;
            for dg in rest.saturating_sub(b.reach())..=rest.min(g.reach()) {
                for red in r.at(dr) {
                    for green in g.at(dg) {
                        for blue in b.at(rest - dg) {
                            let source = Srgb8::new([red, green, blue]);
                            if accept(source)? {
                                return Some(source);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}
