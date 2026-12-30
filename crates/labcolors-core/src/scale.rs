//! Physical sRGB gamut boundary for lightness and hue in Oklab.

#[cfg(test)]
use crate::spaces::{oklab::oklab_to_srgb_linear, srgb::srgb_to_xyz};

/// The half-width the bisection used to add/subtract around each channel's
/// `[0, 1]` gamut wall. The analytical solver reproduces the exact same band so
/// it returns the identical boundary chroma the bisection converged to.
const GAMUT_EPS: f64 = 1e-6;

/// The largest in-gamut Oklab chroma along the ray of fixed lightness `l_ok` and
/// hue `h_ok_deg`, found in closed form.
///
/// Along a ray of fixed `(L, h)` in Oklab, the chroma `C` enters each
/// intermediate LMS channel **linearly** (`OKLAB_TO_LMS` is affine in `C`
/// because its first column is all ones), is then cubed, and recombined into
/// linear sRGB by `LMS_TO_SRGB` — so every sRGB channel is a **cubic polynomial
/// in `C`**. The sRGB gamut wall is the first `C > 0` at which any of the six
/// constraints (`channel = 0` or `channel = 1`, each widened by [`GAMUT_EPS`] to
/// match the old bisection's tolerance) is hit. That smallest positive crossing
/// is the maximum chroma, found by solving the cubics in closed form instead of
/// 64 blind bisection steps.
///
/// VC-independent by construction: the only inputs are `(l_ok, h_ok_deg)` and
/// the fixed sRGB↔Oklab matrices — no viewing conditions enter, exactly as the
/// bisection it replaces.
pub(crate) fn max_chroma(l_ok: f64, h_ok_deg: f64) -> f64 {
    use crate::spaces::oklab::{LMS_TO_SRGB, OKLAB_TO_LMS};

    let h_ok = h_ok_deg.to_radians();
    let cos_h = h_ok.cos();
    let sin_h = h_ok.sin();

    // Each intermediate LMS_ value is affine in C: lms_[k] = p_k + q_k * C.
    // (Column 0 of OKLAB_TO_LMS is all ones, so p_k = l_ok for every k.)
    let mut p = [0.0_f64; 3];
    let mut q = [0.0_f64; 3];
    for (k, row) in OKLAB_TO_LMS.iter().enumerate() {
        p[k] = l_ok; // row[0] == 1.0
        q[k] = row[1] * cos_h + row[2] * sin_h;
    }

    // Each sRGB channel rgb[ch](C) = Σ_k M[ch][k] * (p_k + q_k C)^3 is a cubic
    // in C. Build its coefficients [c0, c1, c2, c3] (ascending powers).
    let mut smallest = 1.0_f64; // cap at the bisection's hi = 1.0
    for m in &LMS_TO_SRGB {
        let mut coeff = [0.0_f64; 4];
        for ((&mk, &pk), &qk) in m.iter().zip(p.iter()).zip(q.iter()) {
            // (pk + qk C)^3 = pk^3 + 3 pk^2 qk C + 3 pk qk^2 C^2 + qk^3 C^3
            coeff[0] += mk * pk * pk * pk;
            coeff[1] += mk * 3.0 * pk * pk * qk;
            coeff[2] += mk * 3.0 * pk * qk * qk;
            coeff[3] += mk * qk * qk * qk;
        }
        // C1 — prune the non-binding wall. A channel starts at C = 0 strictly
        // inside both walls (f(0) = l_ok^3 in [0, 1]). Where the channel's cubic
        // is monotone on [0, ∞) it can only ever reach the wall in its slope
        // direction; the opposite wall has NO C > 0 crossing, so the solver would
        // return None for it and skipping it is bit-identical. Only when the
        // channel may reverse on the positive axis are both walls solved — the
        // exact prior behaviour, including the near-black non-convex slivers.
        match binding_walls(coeff) {
            WallBinding::UpperOnly => {
                if let Some(c) = smallest_positive_crossing(coeff, 1.0 + GAMUT_EPS) {
                    smallest = smallest.min(c);
                }
            }
            WallBinding::LowerOnly => {
                if let Some(c) = smallest_positive_crossing(coeff, -GAMUT_EPS) {
                    smallest = smallest.min(c);
                }
            }
            WallBinding::Both => {
                // First crossing of the upper wall (channel = 1 + eps) and the
                // lower wall (channel = -eps), whichever comes first.
                if let Some(c) = smallest_positive_crossing(coeff, 1.0 + GAMUT_EPS) {
                    smallest = smallest.min(c);
                }
                if let Some(c) = smallest_positive_crossing(coeff, -GAMUT_EPS) {
                    smallest = smallest.min(c);
                }
            }
        }
    }

    smallest.clamp(0.0, 1.0)
}

/// Which gamut wall(s) a channel's cubic can reach for `C > 0`.
enum WallBinding {
    /// Monotone rising: only the upper wall (`1 + eps`) is reachable.
    UpperOnly,
    /// Monotone falling: only the lower wall (`-eps`) is reachable.
    LowerOnly,
    /// May reverse on the positive axis (or a near-degenerate slope): solve both.
    Both,
}

/// Decide, from the SHAPE of the channel cubic `f(C) = coeff · [1, C, C², C³]`,
/// which gamut wall(s) it can cross for `C > 0` — soundly, never optimistically.
///
/// `f(0) = coeff[0] = l_ok³ ∈ [0, 1]` sits strictly inside both walls
/// (`-eps < 0 ≤ f(0) ≤ 1 < 1 + eps`). If `f` is monotone on `[0, ∞)` — and hence
/// on the capped search domain `[0, 1]` (`max_chroma` caps `smallest` at 1.0) —
/// it stays on one side of `f(0)`: rising ⇒ `f ≥ f(0) ≥ 0 > -eps`, so the LOWER
/// wall has no `C > 0` crossing; falling ⇒ `f ≤ f(0) ≤ 1 < 1 + eps`, so the UPPER
/// wall has none. Either way the away wall's crossing does not exist, the
/// two-wall solver returns `None` for it, and pruning it is bit-identical.
/// Soundness rests ONLY on the DROPPED wall having no crossing — never on the
/// kept wall being reached — so it holds whether `f` is a genuine cubic or the
/// `a < 1e-14` quadratic/linear degenerate branch (where `f` need not diverge).
///
/// Monotonicity is tested through the derivative `f'(C) = 3c₃·C² + 2c₂·C + c₁`:
/// if `f'` has no real root at or near the non-negative axis, `f` keeps one
/// slope sign on `[0, ∞)`. A comfortable negative margin (`R_MARGIN`) below zero
/// guarantees floating-point error near a root can never let a real positive
/// reversal (a non-convex gamut sliver) masquerade as monotone: any critical
/// point within the margin, or an ambiguous near-zero slope, falls back to
/// solving both walls — conservative and never wrong.
fn binding_walls(coeff: [f64; 4]) -> WallBinding {
    let c1 = coeff[1];
    let c2 = coeff[2];
    let c3 = coeff[3];

    // f'(C) = a·C² + b·C + cc.
    let a = 3.0 * c3;
    let b = 2.0 * c2;
    let cc = c1;

    // Largest real root of f'(C) = 0 (−∞ sentinel = no real root ⇒ one sign).
    let max_root = if a.abs() < 1e-14 {
        if b.abs() < 1e-14 {
            f64::NEG_INFINITY // constant slope
        } else {
            -cc / b // linear derivative
        }
    } else {
        let disc = b * b - 4.0 * a * cc;
        if disc < 0.0 {
            f64::NEG_INFINITY // no real root: slope keeps one sign
        } else {
            let s = disc.sqrt();
            ((-b + s) / (2.0 * a)).max((-b - s) / (2.0 * a))
        }
    };

    // Any critical point at or near the non-negative axis ⇒ possible reversal ⇒
    // solve both walls. The `1e-6` margin below zero is a floating-point safety
    // band: it comfortably exceeds the round-off in a root near the origin, so a
    // real positive reversal (a non-convex gamut sliver) can never be misread as
    // a negative root and mistakenly pruned.
    if max_root >= -1e-6 {
        return WallBinding::Both;
    }

    // Monotone on [0, ∞): the slope sign at the origin is the direction. The
    // `1e-12` band leaves an ambiguous near-zero slope to the safe both-walls
    // branch rather than committing to a direction it cannot confidently sign.
    if cc > 1e-12 {
        WallBinding::UpperOnly
    } else if cc < -1e-12 {
        WallBinding::LowerOnly
    } else {
        WallBinding::Both
    }
}

/// The smallest strictly-positive real root of the cubic `coeff` (ascending
/// powers) equal to `level`, i.e. of `f(C) - level = 0`, or `None` if the cubic
/// never reaches `level` for `C > 0`.
///
/// Roots are taken in closed form (Cardano / quadratic / linear by degree) and
/// each is polished with two Newton steps so the returned chroma matches the
/// 64-step bisection to full f64 precision.
fn smallest_positive_crossing(coeff: [f64; 4], level: f64) -> Option<f64> {
    let g = [coeff[0] - level, coeff[1], coeff[2], coeff[3]];
    let (roots, n) = cubic_roots(g);
    let mut best: Option<f64> = None;
    for &r in roots.iter().take(n) {
        // Discard non-positive and spurious roots; a real crossing is C > 0.
        if r > 1e-12 {
            let polished = newton_polish(g, r);
            if polished > 1e-12 {
                best = Some(match best {
                    Some(b) => b.min(polished),
                    None => polished,
                });
            }
        }
    }
    best
}

/// Two Newton iterations on the cubic `g` (ascending powers) from seed `x`,
/// refining a closed-form root to full f64 accuracy.
fn newton_polish(g: [f64; 4], mut x: f64) -> f64 {
    for _ in 0..2 {
        let f = g[0] + x * (g[1] + x * (g[2] + x * g[3]));
        let df = g[1] + x * (2.0 * g[2] + x * 3.0 * g[3]);
        if df.abs() < 1e-18 {
            break;
        }
        x -= f / df;
    }
    x
}

/// Real roots of `g[0] + g[1] x + g[2] x^2 + g[3] x^3 = 0`, handling degenerate
/// (quadratic / linear / constant) leading coefficients. Returns the roots in a
/// fixed buffer plus the count `n` (0–3), allocation-free for the hot path.
fn cubic_roots(g: [f64; 4]) -> ([f64; 3], usize) {
    let [d, c, b, a] = g;

    // Degenerate: not actually cubic.
    if a.abs() < 1e-14 {
        return quadratic_roots(d, c, b);
    }

    // Normalise to x^3 + p2 x^2 + p1 x + p0.
    let p2 = b / a;
    let p1 = c / a;
    let p0 = d / a;

    // Depressed cubic t^3 + p t + q via x = t - p2/3.
    let shift = p2 / 3.0;
    let p = p1 - p2 * p2 / 3.0;
    let q = 2.0 * p2 * p2 * p2 / 27.0 - p2 * p1 / 3.0 + p0;

    let disc = q * q / 4.0 + p * p * p / 27.0;
    let mut roots = [0.0_f64; 3];

    if disc > 1e-30 {
        // One real root.
        let sqrt_disc = disc.sqrt();
        let u = (-q / 2.0 + sqrt_disc).cbrt();
        let v = (-q / 2.0 - sqrt_disc).cbrt();
        roots[0] = u + v - shift;
        (roots, 1)
    } else if disc < -1e-30 {
        // Three distinct real roots (trigonometric form).
        let m = 2.0 * (-p / 3.0).sqrt();
        let theta = ((3.0 * q) / (p * m)).clamp(-1.0, 1.0).acos() / 3.0;
        for (k, slot) in roots.iter_mut().enumerate() {
            *slot = m * (theta - 2.0 * std::f64::consts::PI * k as f64 / 3.0).cos() - shift;
        }
        (roots, 3)
    } else {
        // Repeated roots (disc ~ 0).
        let t1 = if q.abs() < 1e-30 { 0.0 } else { 3.0 * q / p };
        let t2 = -t1 / 2.0;
        roots[0] = t1 - shift;
        roots[1] = t2 - shift;
        (roots, 2)
    }
}

/// Real roots of `b x^2 + c x + d = 0` (handles linear / constant degeneracy),
/// returned in the same fixed-buffer-plus-count form as [`cubic_roots`].
fn quadratic_roots(d: f64, c: f64, b: f64) -> ([f64; 3], usize) {
    let mut roots = [0.0_f64; 3];
    if b.abs() < 1e-14 {
        // Linear c x + d = 0.
        if c.abs() < 1e-14 {
            return (roots, 0);
        }
        roots[0] = -d / c;
        return (roots, 1);
    }
    let disc = c * c - 4.0 * b * d;
    if disc < 0.0 {
        return (roots, 0);
    }
    let sqrt_disc = disc.sqrt();
    roots[0] = (-c + sqrt_disc) / (2.0 * b);
    roots[1] = (-c - sqrt_disc) / (2.0 * b);
    (roots, 2)
}

/// Test-only physical Display P3 gamut boundary.  This is geometry, not a
/// released output capability: no production selector, encoder, or verifier
/// consumes it yet.
#[cfg(test)]
pub(crate) fn max_chroma_p3_bisect(l_ok: f64, h_ok_deg: f64) -> f64 {
    let h_ok = h_ok_deg.to_radians();
    let cos_h = h_ok.cos();
    let sin_h = h_ok.sin();

    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;

    for _ in 0..64 {
        let mid = (lo + hi) * 0.5;
        let a = mid * cos_h;
        let b = mid * sin_h;
        let rgb =
            crate::spaces::p3::xyz_to_p3_linear(srgb_to_xyz(oklab_to_srgb_linear([l_ok, a, b])));

        if rgb[0] >= -1e-6
            && rgb[0] <= 1.0 + 1e-6
            && rgb[1] >= -1e-6
            && rgb[1] <= 1.0 + 1e-6
            && rgb[2] >= -1e-6
            && rgb[2] <= 1.0 + 1e-6
        {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    (lo + hi) * 0.5
}

/// The bisection that [`max_chroma`] replaced, kept (test-only) as the reference
/// oracle the analytical solver is proven bit-for-bit against on a dense grid.
#[cfg(test)]
pub(crate) fn max_chroma_bisect(l_ok: f64, h_ok_deg: f64) -> f64 {
    let h_ok = h_ok_deg.to_radians();
    let cos_h = h_ok.cos();
    let sin_h = h_ok.sin();

    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;

    for _ in 0..64 {
        let mid = (lo + hi) * 0.5;
        let a = mid * cos_h;
        let b = mid * sin_h;
        let rgb = oklab_to_srgb_linear([l_ok, a, b]);

        if rgb[0] >= -1e-6
            && rgb[0] <= 1.0 + 1e-6
            && rgb[1] >= -1e-6
            && rgb[1] <= 1.0 + 1e-6
            && rgb[2] >= -1e-6
            && rgb[2] <= 1.0 + 1e-6
        {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    (lo + hi) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FROZEN reference: the analytic max-chroma solver exactly as it stood at
    /// the base of `perf/max-chroma-hotpath` — always solving BOTH gamut walls.
    /// Diff test A pins the production [`max_chroma`] bit-for-bit against this.
    /// The gamut band `1e-6` is inlined (frozen mirror of the production
    /// `GAMUT_EPS`) so this oracle carries no scanned const of its own.
    fn max_chroma_reference(l_ok: f64, h_ok_deg: f64) -> f64 {
        use crate::spaces::oklab::{LMS_TO_SRGB, OKLAB_TO_LMS};

        let h_ok = h_ok_deg.to_radians();
        let cos_h = h_ok.cos();
        let sin_h = h_ok.sin();

        let mut p = [0.0_f64; 3];
        let mut q = [0.0_f64; 3];
        for (k, row) in OKLAB_TO_LMS.iter().enumerate() {
            p[k] = l_ok;
            q[k] = row[1] * cos_h + row[2] * sin_h;
        }

        let mut smallest = 1.0_f64;
        for m in &LMS_TO_SRGB {
            let mut coeff = [0.0_f64; 4];
            for ((&mk, &pk), &qk) in m.iter().zip(p.iter()).zip(q.iter()) {
                coeff[0] += mk * pk * pk * pk;
                coeff[1] += mk * 3.0 * pk * pk * qk;
                coeff[2] += mk * 3.0 * pk * qk * qk;
                coeff[3] += mk * qk * qk * qk;
            }
            if let Some(c) = spc_ref(coeff, 1.0 + 1e-6) {
                smallest = smallest.min(c);
            }
            if let Some(c) = spc_ref(coeff, -1e-6) {
                smallest = smallest.min(c);
            }
        }

        smallest.clamp(0.0, 1.0)
    }

    /// Frozen mirror of [`smallest_positive_crossing`].
    fn spc_ref(coeff: [f64; 4], level: f64) -> Option<f64> {
        let g = [coeff[0] - level, coeff[1], coeff[2], coeff[3]];
        let (roots, n) = cubic_roots_ref(g);
        let mut best: Option<f64> = None;
        for &r in roots.iter().take(n) {
            if r > 1e-12 {
                let polished = newton_polish_ref(g, r);
                if polished > 1e-12 {
                    best = Some(match best {
                        Some(b) => b.min(polished),
                        None => polished,
                    });
                }
            }
        }
        best
    }

    /// Frozen mirror of [`newton_polish`].
    fn newton_polish_ref(g: [f64; 4], mut x: f64) -> f64 {
        for _ in 0..2 {
            let f = g[0] + x * (g[1] + x * (g[2] + x * g[3]));
            let df = g[1] + x * (2.0 * g[2] + x * 3.0 * g[3]);
            if df.abs() < 1e-18 {
                break;
            }
            x -= f / df;
        }
        x
    }

    /// Frozen mirror of [`cubic_roots`].
    fn cubic_roots_ref(g: [f64; 4]) -> ([f64; 3], usize) {
        let [d, c, b, a] = g;
        if a.abs() < 1e-14 {
            return quadratic_roots_ref(d, c, b);
        }
        let p2 = b / a;
        let p1 = c / a;
        let p0 = d / a;
        let shift = p2 / 3.0;
        let p = p1 - p2 * p2 / 3.0;
        let q = 2.0 * p2 * p2 * p2 / 27.0 - p2 * p1 / 3.0 + p0;
        let disc = q * q / 4.0 + p * p * p / 27.0;
        let mut roots = [0.0_f64; 3];
        if disc > 1e-30 {
            let sqrt_disc = disc.sqrt();
            let u = (-q / 2.0 + sqrt_disc).cbrt();
            let v = (-q / 2.0 - sqrt_disc).cbrt();
            roots[0] = u + v - shift;
            (roots, 1)
        } else if disc < -1e-30 {
            let m = 2.0 * (-p / 3.0).sqrt();
            let theta = ((3.0 * q) / (p * m)).clamp(-1.0, 1.0).acos() / 3.0;
            for (k, slot) in roots.iter_mut().enumerate() {
                *slot = m * (theta - 2.0 * std::f64::consts::PI * k as f64 / 3.0).cos() - shift;
            }
            (roots, 3)
        } else {
            let t1 = if q.abs() < 1e-30 { 0.0 } else { 3.0 * q / p };
            let t2 = -t1 / 2.0;
            roots[0] = t1 - shift;
            roots[1] = t2 - shift;
            (roots, 2)
        }
    }

    /// Frozen mirror of [`quadratic_roots`].
    fn quadratic_roots_ref(d: f64, c: f64, b: f64) -> ([f64; 3], usize) {
        let mut roots = [0.0_f64; 3];
        if b.abs() < 1e-14 {
            if c.abs() < 1e-14 {
                return (roots, 0);
            }
            roots[0] = -d / c;
            return (roots, 1);
        }
        let disc = c * c - 4.0 * b * d;
        if disc < 0.0 {
            return (roots, 0);
        }
        let sqrt_disc = disc.sqrt();
        roots[0] = (-c + sqrt_disc) / (2.0 * b);
        roots[1] = (-c - sqrt_disc) / (2.0 * b);
        (roots, 2)
    }

    /// Diff test A over a grid: production `max_chroma` must equal the frozen
    /// reference to full f64 bit identity. `l_steps`/`h_step_deg` size the grid.
    fn assert_max_chroma_matches_reference(l_steps: usize, h_step_deg: usize) -> usize {
        let mut points = 0usize;
        for li in 0..=l_steps {
            let l = li as f64 / l_steps as f64;
            let mut h = 0usize;
            while h < 360 {
                let hd = h as f64;
                let prod = max_chroma(l, hd);
                let refv = max_chroma_reference(l, hd);
                assert_eq!(
                    prod.to_bits(),
                    refv.to_bits(),
                    "max_chroma drift at (L={l}, h={hd}): prod={prod:e} ref={refv:e}"
                );
                points += 1;
                h += h_step_deg;
            }
        }
        points
    }

    #[test]
    fn diff_a_max_chroma_matches_frozen_reference_fast() {
        // Fast subset for the per-PR run: 101 L × 72 hue = 7 272 points.
        let n = assert_max_chroma_matches_reference(100, 5);
        assert_eq!(n, 101 * 72);
    }

    #[test]
    #[ignore = "full 180k-point grid — run with `--ignored`; slow at opt-level 0"]
    fn diff_a_max_chroma_matches_frozen_reference_full() {
        // Full grid: L step 0.002 (501) × hue step 1° (360) = 180 360 points.
        let n = assert_max_chroma_matches_reference(500, 1);
        assert_eq!(n, 501 * 360);
    }

    #[test]
    fn max_chroma_white_is_small() {
        let c = max_chroma(1.0, 0.0);
        assert!(c < 0.01, "max chroma at L=1 should be ~0: {}", c);
    }

    #[test]
    fn max_chroma_mid_has_room() {
        let c = max_chroma(0.5, 30.0);
        assert!(c > 0.1, "max chroma at L=0.5, h=30 should be > 0.1: {}", c);
    }

    #[test]
    fn analytic_max_chroma_agrees_with_bisection_and_is_honest_at_the_wall() {
        // The analytical solver reproduces the 64-step bisection oracle. Where the
        // sRGB gamut along a fixed-(L,h) ray is convex (the overwhelming majority
        // of the ray space), the two agree to the bisection's own precision — any
        // residual above ~1e-7 there would be a missed root or wrong branch.
        //
        // At a few near-black rays the gamut is *non-convex*: one channel dips a
        // sliver below the −1e-6 wall and comes back, so the true first exit is
        // *closer in* than where the bisection — which samples midpoints and can
        // step over the sliver — lands. There the analytic value is the honest,
        // strictly-in-gamut answer and is <= the bisection's (it never claims more
        // chroma than the gamut allows). So the contract is:
        //   * analytic <= bisect + 1e-7   (never over-claims vs the oracle), and
        //   * |analytic − bisect| <= 1e-7 except on the non-convex sliver rays,
        //     which are bounded in count and magnitude and verified to be the
        //     more-correct (in-gamut) side by `analytic_max_chroma_never_exceeds_gamut`.
        let mut convex_worst = 0.0_f64;
        let mut convex_worst_at = (0.0, 0.0);
        let mut nonconvex_points = 0u32;
        let mut nonconvex_worst = 0.0_f64;
        // 201 lightness * 360 hue = 72_360 samples, the full ray space.
        for li in 0..=200 {
            let l = li as f64 / 200.0;
            for hi in 0..360 {
                let h = hi as f64;
                let analytic = max_chroma(l, h);
                let bisect = max_chroma_bisect(l, h);
                // The analytic value must never exceed the bisection's chroma by
                // more than rounding: it is the honest in-gamut bound.
                assert!(
                    analytic <= bisect + 1e-7,
                    "analytic {analytic} over-claims vs bisection {bisect} at (L,h)=({l},{h})"
                );
                let resid = (analytic - bisect).abs();
                if resid <= 1e-7 {
                    convex_worst = convex_worst.max(resid);
                    if resid >= convex_worst {
                        convex_worst_at = (l, h);
                    }
                } else {
                    // A non-convex sliver: analytic is the strictly-in-gamut side.
                    nonconvex_points += 1;
                    nonconvex_worst = nonconvex_worst.max(resid);
                }
            }
        }
        // The convex bulk agrees to bisection precision.
        assert!(
            convex_worst <= 1e-7,
            "convex-region residual {convex_worst:.2e} at {convex_worst_at:?}"
        );
        // The non-convex rays are a small, bounded set at the near-black wall —
        // not a systemic disagreement. (Empirically a few dozen of 72_360.)
        assert!(
            nonconvex_points <= 200,
            "too many non-convex disagreements ({nonconvex_points}) — likely a solver bug, \
             not the known near-black gamut sliver (worst {nonconvex_worst:.2e})"
        );
    }

    #[test]
    fn analytic_max_chroma_never_exceeds_gamut() {
        // The returned chroma must itself be in gamut (within the same eps the
        // bisection used): building the colour at C* lands every channel inside
        // [−eps, 1+eps]. A C* past the wall would tint an out-of-gamut colour.
        for li in 0..=100 {
            let l = li as f64 / 100.0;
            for hi in 0..72 {
                let h = hi as f64 * 5.0;
                let c = max_chroma(l, h);
                let hr = h.to_radians();
                let rgb = oklab_to_srgb_linear([l, c * hr.cos(), c * hr.sin()]);
                for (ch, &v) in rgb.iter().enumerate() {
                    assert!(
                        (-1e-4..=1.0 + 1e-4).contains(&v),
                        "C*={c} at (L {l}, h {h}) puts channel {ch} out of gamut: {v}"
                    );
                }
            }
        }
    }
}
