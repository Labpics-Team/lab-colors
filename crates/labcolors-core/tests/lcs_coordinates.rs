use labcolors_core::lcs::{LcsCoordinateError, LcsCoordinates};
use labcolors_core::{CurvePosition, Srgb8, ViewingConditions};

fn close(actual: [f64; 3], expected: [f64; 3], tolerance: f64) {
    for (got, want) in actual.into_iter().zip(expected) {
        assert!(
            (got - want).abs() <= tolerance,
            "{actual:?} != {expected:?}"
        );
    }
}

#[test]
fn centered_coordinates_match_independent_cam16_reference() {
    // Python scalar oracle: CSS Color 4 rational sRGB matrix; published CAM16
    // response with +0.1/-0.305 offsets; 64-step bisection of the D65 gray ray
    // instead of Core's Newton inverse. See docs/reference/lcs.md for inputs.
    for (view, expected) in [
        (
            ViewingConditions::srgb(),
            [
                [62.665389684, 43.902493066, 21.462698693],
                [51.673651493, 0.161494773, -37.849241996],
                [98.641781554, 0.526884406, 0.138869193],
            ],
        ),
        (
            ViewingConditions::dim_surround(),
            [
                [67.487374731, 43.324490635, 21.295679643],
                [57.508850269, 0.648575629, -36.937703178],
                [98.838239637, 0.427649114, 0.114208585],
            ],
        ),
    ] {
        let stimuli = [[255, 59, 48], [31, 109, 237], [251, 250, 250]];
        for (rgb, want) in stimuli.into_iter().zip(expected) {
            let color = LcsCoordinates::from_srgb8(Srgb8::new(rgb), &view);
            let [u, v] = color.uv();
            close([color.jp(), u, v], want, 2.0e-8);
        }
    }
}

#[test]
fn linear_editing_and_analytic_inverse_do_not_quantize() -> Result<(), LcsCoordinateError> {
    let vc = ViewingConditions::srgb();
    let pigment = LcsCoordinates::from_srgb8(Srgb8::new([255, 59, 48]), &vc);
    let sample = Srgb8::new([16, 16, 18]);
    let retone = pigment.with_srgb8_tone(sample);
    assert_eq!(retone.uv(), pigment.uv());
    assert_eq!(retone.jp(), LcsCoordinates::from_srgb8(sample, &vc).jp());
    let edit = LcsCoordinates::new(retone.jp(), retone.uv().map(|v| v * 0.12), &vc)?;
    // Independent inverse uses the alternate sin/cos branches (Colour CAM16).
    close(
        edit.to_xyz()?,
        [0.005_648_814_703, 0.005_108_455_755, 0.004_344_308_595],
        2.0e-11,
    );
    close(
        edit.project_linear_srgb(),
        [0.008_287_865_705, 0.004_288_747_270, 0.003_864_047_177],
        2.0e-11,
    );
    assert_eq!(edit.project_srgb8(), Srgb8::new([22, 14, 13]));
    Ok(())
}

#[test]
fn exact_neutral_axis_and_continuous_round_trips_include_gamut_faces()
-> Result<(), LcsCoordinateError> {
    for vc in [ViewingConditions::srgb(), ViewingConditions::dim_surround()] {
        for byte in 0..=255 {
            let rgb = Srgb8::new([byte; 3]);
            let p = LcsCoordinates::from_srgb8(rgb, &vc);
            assert_eq!(p.uv(), [0.0; 2]);
            assert_eq!(p.hue(), None);
            assert_eq!(p.project_srgb8(), rgb);
        }
        for r in [0.0, 0.0017, 0.07, 0.43, 0.91, 1.0] {
            for g in [0.0, 0.0031, 0.14, 0.58, 0.92, 1.0] {
                for b in [0.0, 0.0012, 0.11, 0.66, 0.84, 1.0] {
                    let rgb = [r, g, b];
                    let p = LcsCoordinates::from_linear_srgb(rgb, &vc)?;
                    close(p.project_linear_srgb(), rgb, 1.0e-11);
                }
            }
        }
        let x = LcsCoordinates::from_linear_srgb([0.25, 0.25, 0.25 + 1.0e-8], &vc)?;
        assert!(x.chroma() < 1.0e-4);
        assert!(x.hue().is_some());
    }
    Ok(())
}

#[test]
fn mathematical_inverse_is_not_gamut_projection() -> Result<(), LcsCoordinateError> {
    let vc = ViewingConditions::srgb();
    // The inverse branch exists but has negative Z. Clipping it as part of
    // inversion would hide a distinct failure from the output-profile policy.
    let outside = LcsCoordinates::new(50.0, [0.0, 49.0], &vc)?;
    close(
        outside.to_xyz()?,
        [0.178751843335, 0.161232169394, -0.007960160324],
        2.0e-10,
    );
    let projected = outside.project_linear_srgb();
    let p = LcsCoordinates::from_linear_srgb(projected, &vc)?;
    assert!((p.jp() - 50.0).abs() < 1.0e-9);
    assert!((p.hue().ok_or(LcsCoordinateError::OutsideModelDomain)? - 90.0).abs() < 1.0e-8);
    assert!((0.0..49.0).contains(&p.chroma()));
    assert!(p.chroma() > 10.0);
    assert!(
        projected[2] < 1.0e-8,
        "expected the blue gamut face: {projected:?}"
    );

    for [j, u, v] in [[0.0, 1.0, 0.0], [50.0, 0.0, -100.0], [50.0, f64::MAX, 0.0]] {
        let singular = LcsCoordinates::new(j, [u, v], &vc)?;
        assert_eq!(
            singular.to_xyz(),
            Err(LcsCoordinateError::OutsideModelDomain)
        );
        assert!(
            singular
                .project_linear_srgb()
                .iter()
                .all(|v| (0.0..=1.0).contains(v))
        );
    }
    let maximal = LcsCoordinates::new(50.0, [f64::MAX, 0.0], &vc)?;
    let reasonable = LcsCoordinates::new(50.0, [120.0, 0.0], &vc)?;
    close(
        maximal.project_linear_srgb(),
        reasonable.project_linear_srgb(),
        5.0e-9,
    );
    assert!(LcsCoordinates::new(50.0, [f64::MAX, f64::MAX], &vc).is_err());
    assert!(LcsCoordinates::new(50.0, [f64::NAN, 0.0], &vc).is_err());
    assert!(LcsCoordinates::new(101.0, [0.0; 2], &vc).is_err());
    assert!(LcsCoordinates::from_linear_srgb([-0.1, 0.0, 0.0], &vc).is_err());
    let tiny = LcsCoordinates::new(f64::MIN_POSITIVE, [0.0; 2], &vc)?;
    assert_eq!(tiny.to_xyz()?, [0.0; 3]);
    Ok(())
}

#[test]
fn interpolation_uses_one_coordinate_system() -> Result<(), LcsCoordinateError> {
    let vc = ViewingConditions::srgb();
    let a = LcsCoordinates::new(40.0, [5.0, -9.0], &vc)?;
    let b = LcsCoordinates::new(80.0, [-5.0, 9.0], &ViewingConditions::srgb_high_contrast())?;
    let middle = a.interpolate(b, CurvePosition::MIDPOINT)?;
    assert_eq!(middle.jp(), 60.0);
    assert_eq!(middle.uv(), [0.0; 2]);
    assert_eq!(middle.hue(), None);
    let [r, g, b] = middle.project_srgb8().bytes();
    assert_eq!([r, g, b], [r; 3]);
    let dim = LcsCoordinates::new(80.0, [0.0; 2], &ViewingConditions::dim_surround())?;
    assert!(matches!(
        a.interpolate(dim, CurvePosition::MIDPOINT),
        Err(LcsCoordinateError::DifferentViewingConditions)
    ));
    Ok(())
}
