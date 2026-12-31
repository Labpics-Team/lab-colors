use labcolors::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn a_shared_selected_strength_scales_independent_registered_materials_in_paint_order() -> TestResult
{
    let c = colors(None);
    let paper = c.clone().surface("photo".into())?;
    let shape = declare_color_opacity(c.clone(), "shape".into(), 1.)?;
    let mask = declare_color_opacity(c.clone(), "mask".into(), 1.)?;
    let strength = select_color_opacity(
        c.clone(),
        ColorOpacityDomain::Values {
            preferred: 0.,
            alternatives: vec![0.9],
        },
    )?;
    let pigment = c.clone().fixed("film".into(), gray(0))?;
    let foreign = declare_color_opacity(colors(None), "foreign".into(), 1.)?;
    for invalid in [vec![], vec![shape.clone(), foreign]] {
        assert!(
            apply_color_with_opacity_factors(pigment.clone(), paper.clone(), invalid, None, None)
                .is_err()
        );
    }
    let film = apply_color_with_opacity_factors(
        pigment,
        paper.clone(),
        vec![shape.clone(), mask.clone(), strength.clone()],
        None,
        None,
    )?;
    let inherited = reapply_color(c.clone(), film.clone(), film.surface(), None, None)?;
    let replaced = reapply_color(
        c.clone(),
        inherited.clone(),
        paper.clone(),
        Some(0.25),
        None,
    )?;
    let label = c.clone().fixed("title".into(), gray(255))?.on(
        inherited.surface(),
        1.,
        Some(Wcag22Criterion::Sc143TextDefault),
        None,
    )?;
    let program = c.compile(vec![label.clone(), replaced.clone()])?;
    let grid = ColorPixelGrid::new(0, 0, 2, 1)?;
    let scene = grid.scene_with_opacities(
        HashMap::new(),
        vec![label.clone().at(grid.rectangle(0, 0, 1, 1)?)],
        HashMap::from([
            ("shape".into(), grid.alpha8(vec![200, 255])?),
            ("mask".into(), grid.alpha8(vec![212, 0])?),
        ]),
        Some(HashMap::from([("photo".into(), gray(255))])),
    )?;

    struct Draw {
        film: Arc<ColorUse>,
        repeated: Arc<ColorUse>,
        shape: Arc<ColorOpacity>,
        mask: Arc<ColorOpacity>,
        strength: Arc<ColorOpacity>,
        replaced: Arc<ColorUse>,
        label: Arc<ColorUse>,
    }
    impl ColorFieldRenderer for Draw {
        fn draw(
            &self,
            frame: Arc<ColorMaterialRenderInput>,
        ) -> Result<MaterialRasterImage, LabColorsError> {
            let strength = frame.opacity(self.strength.clone())?;
            assert_eq!(strength, 0.9);
            let mut rgba = Vec::new();
            for (x, (a, b)) in [(200., 212.), (255., 0.)].into_iter().enumerate() {
                let x = x as i32;
                let (a, b) = (a / 255., b / 255.);
                assert_eq!(frame.opacity_at(self.shape.clone(), x, 0)?, a);
                assert_eq!(frame.opacity_at(self.mask.clone(), x, 0)?, b);
                let effective = (a * b) * strength;
                if x == 0 {
                    assert_ne!(effective, a * (b * strength));
                }
                let mut backdrop = 255.;
                for application in [&self.film, &self.repeated] {
                    let paint = frame.paint_at(application.clone(), x, 0)?;
                    assert_eq!(paint.opacity, effective);
                    assert_eq!(paint.rgb, gray(0));
                    backdrop = (backdrop * (1. - paint.opacity)).round();
                }
                assert_eq!(backdrop as u8, if x == 0 { 43 } else { 255 });
                if x == 0 {
                    let label = frame.paint_at(self.label.clone(), x, 0)?;
                    assert_eq!(label.rgb, gray(255));
                    assert_eq!(label.opacity, 1.0);
                    backdrop = f64::from(label.rgb.red);
                }
                let channel = backdrop as u8;
                rgba.extend([channel, channel, channel, 255]);
            }
            assert_eq!(frame.paint(self.replaced.clone())?.opacity, 0.25);
            Ok(MaterialRasterImage {
                width: 2,
                height: 1,
                rgba,
            })
        }
    }
    let result = program.prefer_cleaner_scene(
        scene,
        HashMap::new(),
        ColorFieldPresentation::Scene,
        Box::new(Draw {
            film,
            repeated: inherited,
            shape,
            mask,
            strength,
            replaced,
            label,
        }),
    )?;
    assert_eq!(result.frame.state(), "ready");
    assert_eq!(result.image.ok_or("render missing")?.rgba, vec![255; 8]);
    Ok(())
}

#[test]
fn named_coverage_uses_device_sites_while_an_independent_opacity_stays_scalar() -> TestResult {
    let system = colors(None);
    let paper = system.clone().surface("paper".into())?;
    let coating = declare_color_opacity(system.clone(), "coating".into(), 0.0)?;
    let ink_alpha = declare_color_opacity(system.clone(), "ink".into(), 1.0)?;
    let film = apply_color_with_opacity(
        system.clone().fixed("film".into(), gray(255))?,
        paper,
        coating.clone(),
        None,
        None,
    )?;
    let letters = apply_color_with_opacity(
        system.clone().fixed("letters".into(), gray(0))?,
        film.surface(),
        ink_alpha.clone(),
        Some(Wcag22Criterion::Sc143TextDefault),
        None,
    )?;
    let program = system.compile(vec![letters.clone()])?;
    let grid = ColorPixelGrid::new(-2, 3, 2, 1)?;
    let scene = |coverage: Arc<ColorPixelCoverage>, placements: Vec<ColorPixelPlacement>| {
        grid.scene_with_opacities(
            HashMap::new(),
            placements,
            HashMap::from([("coating".into(), coverage)]),
            Some(HashMap::from([("paper".into(), gray(0))])),
        )
    };
    let mask = || -> Result<Vec<ColorPixelPlacement>, LabColorsError> {
        Ok(vec![letters.clone().at(grid.rectangle(-2, 3, 1, 1)?)])
    };
    assert!(
        matches!(grid.alpha8(vec![255]), Err(LabColorsError::Refused { code, operation }) if code == "color_invalid_context" && operation == "alpha8")
    );
    let alpha = grid.alpha8(vec![255, 0])?;
    let current = scene(alpha.clone(), mask()?)?;
    let scalar = || HashMap::from([("ink".into(), 1.)]);
    let resolve = |scene| resolve_scene_opacities(program.clone(), scene, scalar());
    assert_eq!(
        resolve(current.clone())?
            .paint(letters.clone())?
            .map(|paint| paint.opacity),
        Some(1.)
    );
    assert_eq!(
        resolve(scene(alpha.clone(), vec![])?)?.state(),
        "unsatisfied"
    );
    let changed = alpha.patch_alpha8(-2, 3, 1, 1, vec![0])?;
    assert_eq!(resolve(scene(changed, mask()?)?)?.state(), "unsatisfied");
    let proposed = resolve_scene_opacities_with(
        program.clone(),
        scene(grid.alpha8(vec![240, 40])?, mask()?)?,
        scalar(),
        Box::new(Reject(Arc::new(Mutex::new(None)))),
    )?;
    assert!(!proposed.accepted);
    assert_eq!(proposed.frame.state(), "ready");
    assert_eq!(resolve(current.clone())?.state(), "ready");
    assert!(
        resolve_scene_opacities(
            program.clone(),
            current.clone(),
            HashMap::from([("coating".into(), 1.), ("ink".into(), 1.)])
        )
        .is_err()
    );
    assert_eq!(
        program.resolve_scene(current.clone())?.missing_inputs(),
        vec!["ink"]
    );
    let wrong_grid = ColorPixelGrid::new(-2, 3, 2, 1)?;
    assert!(scene(wrong_grid.alpha8(vec![255, 0])?, mask()?).is_err());

    struct Draw {
        film: Arc<ColorUse>,
        letters: Arc<ColorUse>,
        coat: Arc<ColorOpacity>,
        ink: Arc<ColorOpacity>,
    }
    impl ColorFieldRenderer for Draw {
        fn draw(
            &self,
            input: Arc<ColorMaterialRenderInput>,
        ) -> Result<MaterialRasterImage, LabColorsError> {
            assert!(input.paint(self.film.clone()).is_err());
            assert!(input.opacity(self.coat.clone()).is_err());
            assert!(input.paint_at(self.film.clone(), -3, 3).is_err());
            assert_eq!(
                input
                    .pixel_opacity("coating".into())
                    .map(|plane| plane.copy_alpha8())
                    .transpose()?,
                Some(vec![255, 0])
            );
            let mut rgba = Vec::new();
            for (x, expected) in [(-2, 1.), (-1, 0.)] {
                let film = input.paint_at(self.film.clone(), x, 3)?;
                assert_eq!(film.rgb, gray(255));
                assert_eq!(film.opacity, expected);
                assert_eq!(input.opacity_at(self.coat.clone(), x, 3)?, film.opacity);
                let fill = (255. * film.opacity) as u8;
                let output = if x == -2 {
                    input.paint(self.letters.clone())?.rgb.red
                } else {
                    fill
                };
                rgba.extend([output, output, output, 255]);
            }
            assert_eq!(input.opacity(self.ink.clone())?, 1.);
            Ok(MaterialRasterImage {
                width: 2,
                height: 1,
                rgba,
            })
        }
    }
    let choice = program.prefer_cleaner_scene(
        current,
        scalar(),
        ColorFieldPresentation::Scene,
        Box::new(Draw {
            film,
            letters,
            coat: coating,
            ink: ink_alpha,
        }),
    )?;
    assert_eq!(
        choice.image.map(|image| image.rgba),
        Some(vec![0, 0, 0, 255, 0, 0, 0, 255])
    );
    Ok(())
}

#[test]
fn independent_requirements_only_report_the_coordinate_they_read() -> TestResult {
    let c = colors(None);
    let fade = declare_color_opacity(c.clone(), "fade".into(), 0.0)?;
    let film = apply_color_with_opacity(
        c.clone().fixed("film".into(), gray(0))?,
        c.clone().surface("ground".into())?,
        fade.clone(),
        None,
        None,
    )?;
    let ink = c.clone().fixed("ink".into(), gray(255))?;
    let criterion = Some(Wcag22Criterion::Sc143TextDefault);
    let on_space = ink.on(c.clone().surface("spatial".into())?, 1.0, criterion, None)?;
    let on_film = ink.on(film.surface(), 1.0, criterion, None)?;
    let program = compile_material_colors(
        c,
        vec![on_space.clone(), on_film.clone()],
        ColorMaterialField {
            coordinate: "load".into(),
            direct: vec![fade],
            complement: vec![],
        },
    )?;
    let fields = HashMap::from([(
        "spatial".into(),
        ColorGradient {
            coordinate: None,
            stops: vec![
                ProgramGradientStop {
                    at: 0.0,
                    color: gray(240),
                },
                ProgramGradientStop {
                    at: 1.0,
                    color: gray(255),
                },
            ],
        },
    )]);
    let frame = resolve_color_gradients(
        program,
        HashMap::from([("ground".into(), gray(255))]),
        fields,
        HashMap::new(),
        None,
    )?;
    let spatial = frame.field_violations(Some(on_space))?;
    assert!(!spatial.is_empty());
    assert!(
        spatial
            .iter()
            .all(|w| w.gradients.contains_key("spatial") && w.material_byte.is_none())
    );
    let material = frame.field_violations(Some(on_film))?;
    assert!(!material.is_empty());
    assert!(
        material
            .iter()
            .all(|w| w.gradients.is_empty() && w.material_byte.is_some())
    );
    Ok(())
}

#[test]
fn byte_material_authoring_validates_opaque_handles_and_keeps_other_inputs_scalar() -> TestResult {
    let c = colors(None);
    let alpha = |name: &str| declare_color_opacity(c.clone(), name.into(), 0.5);
    let drive = alpha("load")?;
    let scalar = alpha("tint")?;
    let spare = alpha("unused")?;
    let base = c.clone().surface("page".into())?;
    let paint = c.clone().fixed("film".into(), gray(240))?;
    let one = apply_color_with_opacity(paint.clone(), base, drive.clone(), None, None)?;
    let two = apply_color_with_opacity(paint, one.surface(), scalar, None, None)?;
    let stroke = c
        .clone()
        .fixed("stroke".into(), gray(20))?
        .on(two.surface(), 1.0, None, None)?;
    c.separate(stroke.clone(), two, 0.09, 2.0)?;
    let with = |direct, complement| {
        compile_material_colors(
            c.clone(),
            vec![stroke.clone()],
            ColorMaterialField {
                coordinate: "progress".into(),
                direct,
                complement,
            },
        )
    };
    let foreign = declare_color_opacity(colors(None), "load".into(), 0.5)?;
    assert!(matches!(with(vec![foreign], vec![]),
        Err(LabColorsError::Refused { code, .. }) if code == "color_foreign_reference"));
    for (direct, complement) in [
        (vec![], vec![]),
        (vec![spare], vec![]),
        (vec![drive.clone()], vec![drive.clone()]),
    ] {
        assert!(matches!(with(direct, complement),
            Err(LabColorsError::Refused { code, .. }) if code == "color_invalid_definition"));
    }
    let program = with(vec![drive], vec![])?;
    let page = HashMap::from([("page".into(), gray(240))]);
    assert_eq!(program.resolve(page.clone())?.missing_inputs(), ["tint"]);
    let gradient = |name: &str, end| {
        HashMap::from([(
            name.to_owned(),
            ColorGradient {
                coordinate: Some("space".into()),
                stops: vec![
                    ProgramGradientStop {
                        at: 0.0,
                        color: gray(230),
                    },
                    ProgramGradientStop {
                        at: end,
                        color: gray(240),
                    },
                ],
            },
        )])
    };
    let observe = |surfaces, gradients| {
        resolve_color_gradients(program.clone(), surfaces, gradients, HashMap::new(), None)
    };
    assert_eq!(
        observe(HashMap::new(), gradient("page", 1.0))?.missing_inputs(),
        ["tint"]
    );
    for (colors, fields) in [
        (page.clone(), gradient("page", 1.0)),
        (HashMap::new(), gradient("unknown", 1.0)),
        (HashMap::new(), gradient("page", 0.5)),
    ] {
        assert!(matches!(observe(colors, fields),
            Err(LabColorsError::Refused { code, .. }) if code == "color_invalid_context"));
    }
    let ready = resolve_color_opacities(
        program.clone(),
        page.clone(),
        HashMap::from([("tint".into(), 0.3)]),
    )?;
    assert_eq!(ready.material_coordinate().as_deref(), Some("progress"));
    assert!(ready.paint(stroke.clone())?.is_some());
    assert_eq!(
        ready.snapshot().assessment_report()?.unwrap().cells.len(),
        256
    );
    let twice = HashMap::from([("tint".into(), 0.3), ("load".into(), 0.3)]);
    assert!(matches!(resolve_color_opacities(program, page, twice),
        Err(LabColorsError::Refused { code, .. }) if code == "color_invalid_context"));
    Ok(())
}

#[test]
fn first_frame_refusal_keeps_outputs_and_host_bound_to_the_right_observation() -> TestResult {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let c = colors(None);
    let map = c.clone().surface("map".into())?;
    let ink = c.clone().role("ink".into(), gray(102), false)?.on(
        map,
        0.98,
        Some(Wcag22Criterion::Sc143TextDefault),
        None,
    )?;
    let program = c.compile(vec![ink.clone()])?;
    let context = |gray_value| HashMap::from([("map".into(), gray(gray_value))]);
    let old = resolve_point_colors(
        program.clone(),
        context(255),
        ColorResolutionPriority::FirstFrame,
        None,
    )?;
    let old_paint = old.paint(ink.clone())?.ok_or("missing first paint")?;
    let installations = Arc::new(AtomicUsize::new(0));
    // On a middle gray neither black nor white reaches 4.5:1 text contrast.
    let update = resolve_point_colors_with(
        program.clone(),
        context(117),
        ColorResolutionPriority::FirstFrame,
        Box::new(Install(installations.clone())),
        None,
    )?;
    assert!(!update.accepted);
    assert_eq!(installations.load(Ordering::SeqCst), 0);
    assert_eq!(update.frame.state(), "unsatisfied");
    assert!(!stopped_after_initial_proposals(update.frame.snapshot()));
    assert!(update.frame.copy_paints()?.is_none());
    assert!(update.frame.paint(ink.clone())?.is_none());
    let refined = program.resolve(context(140))?;
    assert_eq!(refined.state(), "ready");
    assert_ne!(refined.paint(ink.clone())?.unwrap().rgb, old_paint.rgb);
    assert_eq!(old.paint(ink.clone())?, Some(old_paint));
    assert_eq!(
        program
            .resolve(context(255))?
            .paint(ink)?
            .ok_or("missing old paint")?
            .rgb,
        old_paint.rgb
    );
    Ok(())
}

#[test]
fn role_character_applies_on_each_surface_without_a_text_requirement() -> TestResult {
    let anchor = ProgramRgb8 {
        red: 66,
        green: 99,
        blue: 164,
    };
    for reference in [
        None,
        Some(HashMap::from([
            ("sheet".into(), gray(255)),
            ("card".into(), gray(240)),
        ])),
    ] {
        let c = colors(reference);
        let range = |minimum, maximum| Some(ColorRange { minimum, maximum });
        let options = ColorRoleOptions {
            max_hue_deviation: Some(16.0),
            chroma: range(0.04, 0.07),
            lightness: range(0.48, 0.62),
            max_change: Some(0.25),
            prefer: Some(ColorRolePreference::HueAndChroma),
            ..Default::default()
        };
        for invalid in [
            ColorRoleOptions {
                lightness: range(0.8, 0.2),
                ..options
            },
            ColorRoleOptions {
                max_change: Some(f64::NAN),
                ..options
            },
            ColorRoleOptions {
                neutral: true,
                ..options
            },
        ] {
            assert!(
                c.clone()
                    .role_with_options("ink".into(), anchor, invalid)
                    .is_err()
            );
        }
        let ink = c.clone().role_with_options("ink".into(), anchor, options)?;
        let sheet = ink.on(c.clone().surface("sheet".into())?, 1.0, None, None)?;
        let card = ink.on(c.clone().surface("card".into())?, 1.0, None, None)?;
        let p = c.compile(vec![sheet.clone(), card.clone()])?;
        for (a, b) in [(239, 48), (48, 239)] {
            let f = p.resolve(HashMap::from([
                ("sheet".into(), gray(a)),
                ("card".into(), gray(b)),
            ]))?;
            assert_eq!(f.state(), "ready");
            for handle in [&sheet, &card] {
                let paint = f.paint(handle.clone())?.ok_or("missing ink")?.rgb;
                assert_ne!(paint, anchor);
                assert!(paint.blue > paint.green && paint.green > paint.red);
            }
        }
    }
    Ok(())
}

#[test]
fn relative_chroma_of_a_rebranded_native_role_accepts_gray_from_its_palette() -> TestResult {
    let system = colors(None);
    let blue = ProgramRgb8 {
        red: 31,
        green: 192,
        blue: 255,
    };
    let relative = ColorRange {
        minimum: 2.0 / 3.0,
        maximum: 1.0,
    };
    let options = ColorRoleOptions {
        prefer: Some(ColorRolePreference::Pigment),
        ..Default::default()
    };
    let role = |options| {
        role_with_relative_chroma(
            system.clone(),
            "button".into(),
            blue,
            relative,
            options,
            Some(vec![gray(0)]),
        )
    };
    assert!(
        role(ColorRoleOptions {
            chroma: Some(relative),
            ..options
        })
        .is_err()
    );
    let button = role(options)?.on(system.clone().surface("page".into())?, 1.0, None, None)?;
    let program = system.compile(vec![button.clone()])?;
    let paper = || HashMap::from([("page".into(), gray(255))]);
    assert_eq!(program.resolve(paper())?.state(), "unsatisfied");
    let frame = program.resolve_anchors(
        paper(),
        HashMap::from([("button".into(), gray(128))]),
        None,
        None,
    )?;
    assert_eq!(frame.state(), "ready");
    assert_eq!(frame.paint(button)?.ok_or("missing button")?.rgb, gray(0));
    Ok(())
}

#[test]
fn separate_anchor_edits_and_resets_keep_accepted_shared_native_pigments() -> TestResult {
    let paper = || HashMap::from([("paper".into(), gray(255))]);
    let system = colors(Some(paper()));
    let page = system.clone().surface("paper".into())?;
    let wash =
        system
            .clone()
            .fixed("wash".into(), gray(160))?
            .on(page.clone(), 0.25, None, None)?;
    let text = Some(Wcag22Criterion::Sc143TextDefault);
    let mut outputs = vec![];
    for (name, value) in [("story", 70), ("author", 100)] {
        let ink = system.clone().role(name.into(), gray(value), true)?;
        let plain = ink.on(page.clone(), 1.0, text, None)?;
        outputs.push(reapply_color(
            system.clone(),
            plain,
            wash.surface(),
            None,
            text,
        )?);
    }
    let runtime = system.compile(outputs.clone())?;
    let mut applied = HashMap::new();
    assert_eq!(runtime.resolve(paper())?.state(), "ready");
    for (name, value) in [
        ("story", 80),
        ("author", 90),
        ("wash", 32),
        ("story", 70),
        ("author", 100),
    ] {
        let delta = HashMap::from([(name.to_string(), gray(value))]);
        applied.extend(delta.clone());
        let expected = system.compile(outputs.clone())?.resolve_anchors(
            paper(),
            applied.clone(),
            None,
            None,
        )?;
        let frame = runtime.resolve_anchors(paper(), delta, None, None)?;
        assert_eq!(frame.state(), "ready");
        for output in &outputs {
            assert_eq!(
                frame.paint(output.clone())?,
                expected.paint(output.clone())?
            );
        }
        let refused = runtime.resolve_anchors_with(
            paper(),
            HashMap::from([("author".into(), gray(12))]),
            Box::new(Reject(Arc::new(Mutex::new(None)))),
            None,
            None,
        )?;
        assert!(!refused.accepted);
    }
    Ok(())
}

#[test]
fn reference_tone_preserves_the_visible_translucent_sample() -> TestResult {
    let c = colors(Some(HashMap::from([("paper".into(), gray(255))])));
    let root = c.clone().surface("paper".into())?;
    let role = c.clone().role("ink".into(), gray(100), true)?;
    let fixed = c.clone().fixed("fixed".into(), gray(100))?;
    assert!(fixed.on_reference_tone(root.clone(), 0.5, None).is_err());
    let application = role.on_reference_tone(root.clone(), 0.5, None)?;
    let alpha = declare_color_opacity(c.clone(), "alpha".into(), 0.5)?;
    let managed = apply_reference_tone_with_opacity(role, root, alpha, None)?;
    let program = c.compile(vec![application.clone(), managed.clone()])?;
    for background in [255, 128, 255] {
        let frame = resolve_color_opacities(
            program.clone(),
            HashMap::from([("paper".into(), gray(background))]),
            HashMap::from([("alpha".into(), 0.5)]),
        )?;
        assert_eq!(frame.state(), "ready");
        let first = frame
            .paint(application.clone())?
            .ok_or("missing constant opacity")?;
        let second = frame
            .paint(managed.clone())?
            .ok_or("missing opacity input")?;
        assert_eq!(first, second);
        let visible = (u16::from(first.rgb.red) + u16::from(background)).div_ceil(2);
        assert!(visible.abs_diff(178) <= 2, "{background}: {visible}");
        if background == 255 {
            assert_eq!(first.rgb, gray(100));
        }
    }
    let orphan = colors(None);
    assert!(
        orphan
            .clone()
            .role("ink".into(), gray(100), true)?
            .on_reference_tone(orphan.surface("unobserved".into())?, 0.5, None)
            .is_err()
    );
    Ok(())
}

#[test]
fn native_backdrop_separation_rejects_a_rebrand_without_rewriting_the_original_corridor()
-> TestResult {
    let white = || HashMap::from([("paper".into(), gray(255))]);
    let c = colors_with_stable_relations(white());
    let panel = c.clone().fixed("shell".into(), gray(247))?.on(
        c.clone().surface("paper".into())?,
        1.0,
        None,
        None,
    )?;
    assert!(
        c.preserve_backdrop_separation(panel.clone(), 1.1, 1.5)
            .is_err()
    );
    assert!(
        colors(Some(white()))
            .preserve_backdrop_separation(panel.clone(), 0.7, 1.5)
            .is_err()
    );
    c.preserve_backdrop_separation(panel.clone(), 0.7, 1.5)?;
    let p = c.compile(vec![panel.clone()])?;
    let ready = p.resolve(white())?;
    let report = ready
        .snapshot()
        .assessment_report()?
        .ok_or("expected report")?;
    assert!(matches!(report.cells[0].assessment,
        ProgramConstraintAssessment::VisibleSeparation {
            verdict: ProgramAssessmentVerdict::Pass, visible, backdrop, minimum, maximum, distance, ..
        } if visible == gray(247) && backdrop == gray(255)
            && minimum > 0.0 && minimum < distance && distance < maximum));
    let rejected = p.resolve_anchors(
        white(),
        HashMap::from([("shell".into(), gray(5))]),
        None,
        None,
    )?;
    assert_eq!(rejected.state(), "unsatisfied");
    assert!(rejected.paint(panel.clone())?.is_none());
    let violations = rejected.violations(Some(panel.clone()))?;
    assert_eq!(violations.len(), 1);
    assert_eq!(
        violations[0].requirement,
        ColorRequirement::BackdropSeparation
    );
    assert_eq!(ready.paint(panel)?.ok_or("old frame kept")?.rgb, gray(247));
    Ok(())
}

#[test]
fn one_pigment_can_match_the_visible_film_and_the_source_independently() -> TestResult {
    let rgb = |red, green, blue| ProgramRgb8 { red, green, blue };
    let pigment = rgb(100, 150, 160);
    let new_pigment = rgb(110, 145, 155);
    let compensation = rgb(80, 220, 200);
    let new_compensation = rgb(100, 210, 190);
    let reference_compensation = rgb(160, 250, 220);
    let surface = |color| HashMap::from([("paper".into(), color)]);
    for source_scene in [false, true] {
        let c = colors(source_scene.then(|| surface(gray(180))));
        let paper = c.clone().surface("paper".into())?;
        let role = c.clone().role_from_palette(
            "ink".into(),
            pigment,
            vec![
                pigment,
                new_pigment,
                compensation,
                new_compensation,
                reference_compensation,
            ],
            ColorRoleOptions {
                max_change: Some(0.),
                prefer: Some(ColorRolePreference::Pigment),
                ..Default::default()
            },
        )?;
        let visible = matching_color(role.clone(), ColorMatch::Visible)
            .with_character(1., None)?
            .on(paper.clone(), 0.5, None, None)?;
        let sampled = matching_color(
            role.with_character_sample(pigment, None),
            ColorMatch::Visible,
        )
        .on(paper.clone(), 0.5, None, None)?;
        let physical = role.on(paper, 0.5, None, None)?;
        let program = c.compile(vec![visible.clone(), sampled.clone(), physical.clone()])?;
        let observed = || surface(rgb(120, 80, 120));
        let frame = program.resolve(observed())?;
        for application in [visible.clone(), sampled] {
            let paint = frame.paint(application)?.ok_or("missing film")?;
            assert_eq!(
                paint.rgb,
                if source_scene {
                    reference_compensation
                } else {
                    compensation
                }
            );
            assert_eq!(paint.opacity, 0.5);
        }
        assert_eq!(
            frame.paint(physical.clone())?.ok_or("missing pigment")?.rgb,
            pigment
        );
        if !source_scene {
            let edited = program.resolve_anchors(
                observed(),
                HashMap::from([("ink".into(), new_pigment)]),
                None,
                None,
            )?;
            assert_eq!(
                edited.paint(visible)?.ok_or("missing edited film")?.rgb,
                new_compensation
            );
            assert_eq!(
                edited.paint(physical)?.ok_or("missing edited pigment")?.rgb,
                new_pigment
            );
        }
    }
    Ok(())
}

#[test]
fn a_pigment_role_retains_the_source_at_every_opacity() -> TestResult {
    let c = colors(Some(HashMap::from([("paper".into(), gray(255))])));
    let paper = c.clone().surface("paper".into())?;
    let role = c.clone().role_with_options(
        "ink".into(),
        gray(128),
        ColorRoleOptions {
            max_change: Some(0.),
            prefer: Some(ColorRolePreference::Pigment),
            ..Default::default()
        },
    )?;
    assert!(role.on_reference_tone(paper.clone(), 0.5, None).is_err());
    let role = role.with_character(1., None)?;
    let mut films = Vec::new();
    for opacity in [0., 0.5, 1.] {
        films.push(role.on(paper.clone(), opacity, None, None)?);
    }
    let program = c.compile(films.clone())?;
    let paper = ProgramRgb8 {
        red: 85,
        green: 119,
        blue: 170,
    };
    let frame = program.resolve(HashMap::from([("paper".into(), paper)]))?;
    for (film, opacity) in films.into_iter().zip([0., 0.5, 1.]) {
        let paint = frame.paint(film)?.ok_or("missing pigment on blue paper")?;
        assert_eq!(paint.rgb, gray(128));
        assert_eq!(paint.opacity, opacity);
    }
    Ok(())
}

#[test]
fn contrast_order_follows_each_local_backdrop_without_a_reference() -> TestResult {
    for allow_ties in [false, true] {
        let c = colors(None);
        let title = c.clone().fixed("ink".into(), gray(0))?.on(
            c.clone().surface("panel".into())?,
            1.,
            None,
            None,
        )?;
        let note = c.clone().fixed("paper".into(), gray(255))?.on(
            c.clone().surface("inset".into())?,
            1.,
            None,
            None,
        )?;
        c.order_by_contrast(vec![title.clone(), note.clone()], allow_ties)?;
        let program = c.compile(vec![title.clone()])?;
        let grounds = |panel, inset| {
            HashMap::from([("panel".into(), gray(panel)), ("inset".into(), gray(inset))])
        };
        let ready = program.resolve(grounds(255, 85))?;
        let report = ready
            .snapshot()
            .assessment_report()?
            .ok_or("expected an assessment for the contrast pair")?;
        assert!(report.cells.iter().any(|cell| matches!(cell.assessment,
            ProgramConstraintAssessment::VisibleContrastOrder {
                verdict: ProgramAssessmentVerdict::Pass, stronger_contrast, weaker_contrast,
                stronger_upper, stronger_lower, weaker_upper, weaker_lower, allow_ties: ties,
            } if stronger_contrast == 21. && weaker_contrast > 7. && weaker_contrast < 8.
                && (stronger_lower..=stronger_upper).contains(&stronger_contrast)
                && (weaker_lower..=weaker_upper).contains(&weaker_contrast) && ties == allow_ties
        )));
        let inverted = program.resolve(grounds(136, 85))?;
        let violations = inverted.violations(Some(note.clone()))?;
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].requirement, ColorRequirement::ContrastOrder);
        assert!(violations[0].participants[0].application.same_as(title));
        assert!(violations[0].participants[1].application.same_as(note));
        assert_eq!(
            program.resolve(grounds(255, 0))?.state(),
            if allow_ties { "ready" } else { "unsatisfied" }
        );
    }
    Ok(())
}

#[test]
fn visible_lightness_order_tracks_adjacent_pairs_on_separate_surfaces() -> TestResult {
    for allow_ties in [false, true] {
        let c = colors(None);
        let clear = c.clone().fixed("clear".into(), gray(0))?;
        let uses = ["low", "middle", "high"]
            .map(|name| clear.on(c.clone().surface(name.into())?, 0.0, None, None))
            .into_iter()
            .collect::<Result<Vec<_>, _>>()?;
        assert!(c.order_by_lightness(vec![uses[0].clone()], false).is_err());
        assert!(
            c.order_by_lightness(
                vec![uses[0].clone(), uses[1].clone(), uses[0].clone()],
                true
            )
            .is_err()
        );
        assert!(
            colors(None)
                .order_by_lightness(uses.clone(), false)
                .is_err()
        );
        c.order_by_lightness(uses.clone(), allow_ties)?;
        let program = c.compile(vec![uses[0].clone()])?;
        let surfaces = |high| {
            HashMap::from([
                ("low".into(), gray(0)),
                ("middle".into(), gray(128)),
                ("high".into(), gray(high)),
            ])
        };
        let ordered = program.resolve(surfaces(255))?;
        let pairs: Vec<_> = ordered
            .snapshot()
            .assessment_report()?
            .ok_or("the resolved order must expose its assessment")?
            .cells
            .into_iter()
            .filter_map(|cell| match cell.assessment {
                ProgramConstraintAssessment::VisibleLightnessOrder {
                    verdict,
                    darker,
                    lighter,
                    delta,
                    delta_lower,
                    delta_upper,
                    allow_ties: ties,
                } => {
                    assert_eq!(verdict, ProgramAssessmentVerdict::Pass);
                    assert!(delta > 0.0 && delta == delta_lower && delta == delta_upper);
                    assert_eq!(allow_ties, ties);
                    Some([darker, lighter])
                }
                _ => None,
            })
            .collect();
        assert_eq!(pairs, [[gray(0), gray(128)], [gray(128), gray(255)]]);
        let tied = program.resolve(surfaces(128))?;
        assert_eq!(
            tied.state(),
            if allow_ties { "ready" } else { "unsatisfied" }
        );
        if !allow_ties {
            for node in &uses[1..] {
                let issues = tied.violations(Some(node.clone()))?;
                assert_eq!(issues.len(), 1);
                assert_eq!(issues[0].requirement, ColorRequirement::LightnessOrder);
                assert!(
                    issues[0].participants[0]
                        .application
                        .same_as(uses[1].clone())
                );
                assert!(
                    issues[0].participants[1]
                        .application
                        .same_as(uses[2].clone())
                );
            }
            assert!(tied.violations(Some(uses[0].clone()))?.is_empty());
        }
    }
    Ok(())
}

#[test]
fn changing_only_opacity_rechecks_covered_pixels_and_keeps_the_installed_frame() -> TestResult {
    let c = colors(None);
    let paper = c.clone().surface("paper".into())?;
    let ink = c.clone().fixed("ink".into(), gray(0))?;
    let a = declare_color_opacity(c.clone(), "a".into(), 1.0)?;
    let wcag = Some(Wcag22Criterion::Sc143TextDefault);
    let title = apply_color_with_opacity(ink.clone(), paper.clone(), a, wcag, None)?;
    let duplicate = reapply_color(c.clone(), title.clone(), paper.clone(), None, wcag)?;
    let fixed = reapply_color(c.clone(), title.clone(), paper.clone(), Some(0.5), None)?;
    let foreign = declare_color_opacity(colors(None), "a".into(), 0.6)?;
    assert!(apply_color_with_opacity(ink, paper, foreign, None, None).is_err());
    let p = c.compile(vec![title.clone(), duplicate.clone(), fixed.clone()])?;
    let grid = ColorPixelGrid::new(-1, 4, 2, 1)?;
    let planes = HashMap::from([("paper".into(), grid.rgba8(vec![255; 8])?)]);
    let scene = grid.scene(
        planes.clone(),
        vec![
            ColorPixelPlacement {
                application: title.clone(),
                area: grid.rectangle(-1, 4, 1, 1)?,
            },
            ColorPixelPlacement {
                application: duplicate.clone(),
                area: grid.rectangle(0, 4, 1, 1)?,
            },
        ],
        None,
    )?;
    let actual = |alpha| HashMap::from([("a".into(), alpha)]);
    let first = resolve_scene_opacities(p.clone(), scene.clone(), actual(0.95))?;
    assert_eq!(first.state(), "ready");
    assert_eq!(first.paint(title.clone())?.unwrap().opacity, 0.95);
    assert_eq!(first.paint(fixed)?.unwrap().opacity, 0.5);
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let host = || Box::new(Install(calls.clone())) as Box<dyn ColorUpdateHost>;
    let refused = resolve_scene_opacities_with(p.clone(), scene.clone(), actual(0.0), host())?;
    assert!(!refused.accepted);
    let issues = refused
        .frame
        .placed_pixel_violations(Some(duplicate.clone()))?;
    assert!(issues.iter().flat_map(|i| &i.pixels).any(|pixel| {
        pixel.application.same_as(duplicate.clone())
            && pixel.pixel == ColorDevicePixel { x: 0, y: 4 }
    }));
    let whole = resolve_pixel_opacities_with(p.clone(), planes.clone(), actual(0.0), host(), None)?;
    assert!(!whole.accepted);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(resolve_pixel_opacities(p.clone(), planes, actual(f64::NAN), None).is_err());
    let restored = resolve_scene_opacities(p.clone(), scene.clone(), actual(0.95))?;
    assert_eq!(restored.paint(duplicate.clone())?, first.paint(duplicate)?);
    assert_eq!(
        restored.snapshot().revision(),
        first.snapshot().revision() + 1
    );
    assert_eq!(p.resolve_scene(scene)?.missing_inputs(), ["a"]);
    Ok(())
}

#[test]
fn verified_pixel_first_frame_can_refine_at_the_same_occupied_sites() -> TestResult {
    let c = colors(Some(HashMap::from([(
        "ground".into(),
        ProgramRgb8 {
            red: 212,
            green: 219,
            blue: 228,
        },
    )])));
    let ink = c
        .clone()
        .role_with_options(
            "ink".into(),
            ProgramRgb8 {
                red: 0,
                green: 110,
                blue: 219,
            },
            ColorRoleOptions {
                prefer: Some(ColorRolePreference::HueAndChroma),
                ..Default::default()
            },
        )?
        .on(
            c.clone().surface("ground".into())?,
            1.0,
            Some(Wcag22Criterion::Sc143TextDefault),
            None,
        )?;
    let program = c.compile(vec![ink.clone()])?;
    let grid = ColorPixelGrid::new(0, 0, 2, 1)?;
    let plane = grid.rgba8(vec![205, 215, 224, 255, 23, 31, 40, 255])?;
    let scene = |mask| {
        grid.scene(
            HashMap::from([("ground".into(), plane.clone())]),
            vec![ColorPixelPlacement {
                application: ink.clone(),
                area: grid.mask(mask)?,
            }],
            None,
        )
    };
    let left = scene(vec![255, 0])?;
    let update = |scene, priority| {
        resolve_pixel_scene_with_priority(program.clone(), scene, HashMap::new(), None, priority)
    };
    let early = update(left.clone(), ColorResolutionPriority::FirstFrame)?;
    let quality = update(left.clone(), ColorResolutionPriority::Quality)?;
    assert_eq!(early.state(), "ready");
    assert_eq!(quality.state(), "ready");
    assert_eq!(early.paint(ink.clone())?, quality.paint(ink.clone())?);
    let repeated = update(left, ColorResolutionPriority::FirstFrame)?;
    assert_eq!(repeated.paint(ink.clone())?, quality.paint(ink.clone())?);
    let both = scene(vec![255, 255])?;
    let limited = update(both.clone(), ColorResolutionPriority::FirstFrame)?;
    assert_eq!(limited.state(), "unsatisfied");
    assert!(limited.copy_paints()?.is_none());
    let conflict = update(both, ColorResolutionPriority::Quality)?;
    assert_eq!(conflict.state(), "unsatisfied");
    assert!(
        conflict
            .placed_pixel_violations(Some(ink.clone()))?
            .iter()
            .flat_map(|violation| &violation.pixels)
            .any(|site| site.application.same_as(ink.clone())
                && site.pixel.y == 0
                && site.pixel.x < 2)
    );
    let whole = grid.scene(HashMap::from([("ground".into(), plane)]), vec![], None)?;
    let limited = update(whole.clone(), ColorResolutionPriority::FirstFrame)?;
    assert_eq!(limited.state(), "unsatisfied");
    let conflict = update(whole, ColorResolutionPriority::Quality)?;
    assert_eq!(conflict.state(), "unsatisfied");
    assert!(conflict.located_pixel_region().is_none());
    assert_eq!(conflict.observed_pixel_region().unwrap().width, 2);
    assert!(
        conflict
            .pixel_violations(Some(ink))?
            .iter()
            .any(|violation| violation
                .pixel
                .is_some_and(|site| site.y == 0 && (0..2).contains(&site.x)))
    );
    Ok(())
}

#[test]
fn registered_pixel_proposals_keep_location_and_reject_unrelated_pixels() -> TestResult {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let rgba = |values: &[u8]| values.iter().flat_map(|&v| [v, v, v, 255]).collect();
    let c = colors(None);
    let ink = c.clone().fixed("clear".into(), gray(0))?;
    let left = ink.on(c.clone().surface("A".into())?, 0.0, None, None)?;
    let right = ink.on(c.clone().surface("B".into())?, 0.0, None, None)?;
    c.separate(left.clone(), right.clone(), 0.5, 2.0)?;
    let program = c.compile(vec![left.clone(), right.clone()])?;
    let grid = ColorPixelGrid::new(0, 0, 2, 2)?;
    let a = grid.rgba8(rgba(&[0, 255, 255, 0]))?;
    let b = grid.rgba8(rgba(&[255, 0, 0, 255]))?;
    let bind = |b| HashMap::from([("A".into(), a.clone()), ("B".into(), b)]);
    let first = program.resolve_pixels(bind(b.clone()), None)?;
    assert_eq!(first.state(), "ready");
    let calls = Arc::new(AtomicUsize::new(0));
    let host = || Box::new(Install(calls.clone()));
    let changed = grid.rgba8(rgba(&[255, 0, 0, 0]))?;
    let refused = program.resolve_pixels_with(bind(changed), host(), None)?;
    assert!(!refused.accepted);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let issues = refused.frame.pixel_violations(Some(right))?;
    assert_eq!(issues.len(), 1);
    assert_eq!(
        issues[0].violation.requirement,
        ColorRequirement::PairSeparation
    );
    assert_eq!(issues[0].pixel, Some(ColorDevicePixel { x: 1, y: 1 }));
    let foreign = ColorPixelGrid::new(0, 0, 2, 2)?.rgba8(rgba(&[255, 0, 0, 255]))?;
    assert!(
        matches!(program.resolve_pixels(bind(foreign), None), Err(LabColorsError::Refused{code,..}) if code=="color_unsupported_context")
    );
    assert!(grid.rgba8(vec![0; 16]).is_err());
    assert!(
        program
            .resolve_pixels(
                bind(b.clone()),
                Some(HashMap::from([("B".into(), gray(0))]))
            )
            .is_err()
    );
    let restored = program.resolve_pixels_with(bind(b), host(), None)?;
    assert!(restored.accepted);
    assert_eq!(
        restored.frame.snapshot().revision(),
        refused.frame.snapshot().revision()
    );
    let lost = program.resolve_pixels(HashMap::from([("A".into(), a)]), None)?;
    assert_eq!(lost.state(), "stale");
    assert_eq!(lost.missing_inputs(), ["B"]);
    assert!(lost.observed_pixel_region().is_none());
    assert_eq!(
        refused.frame.pixel_violations(None)?[0].pixel,
        Some(ColorDevicePixel { x: 1, y: 1 })
    );
    assert!(first.paint(left)?.is_some());
    Ok(())
}

fn gray(g: u8) -> ProgramRgb8 {
    ProgramRgb8 {
        red: g,
        green: g,
        blue: g,
    }
}
fn context(page: u8, rail: u8) -> HashMap<String, ProgramRgb8> {
    HashMap::from([("page".into(), gray(page)), ("rail".into(), gray(rail))])
}

#[test]
fn reference_separation_survives_native_authoring_and_reports_its_bound() -> TestResult {
    let reference = context(255, 0);
    let c = colors(Some(reference.clone()));
    let ink = c.clone().fixed("clear".into(), gray(120))?;
    let left = ink.on(c.clone().surface("page".into())?, 0.0, None, None)?;
    let right = ink.on(c.clone().surface("rail".into())?, 0.0, None, None)?;
    assert!(separate_reference_colors(c.clone(), left.clone(), left.clone()).is_err());
    let other = colors(None);
    let paint = other.clone().fixed("clear".into(), gray(120))?;
    let a = paint.on(other.clone().surface("page".into())?, 0.0, None, None)?;
    let b = paint.on(other.clone().surface("rail".into())?, 0.0, None, None)?;
    assert!(
        matches!(separate_reference_colors(c.clone(), left.clone(), a.clone()),
        Err(LabColorsError::Refused { code, .. }) if code == "color_foreign_reference")
    );
    assert!(matches!(separate_reference_colors(other, a, b),
        Err(LabColorsError::Refused { code, .. }) if code == "color_invalid_definition"));
    separate_reference_colors(c.clone(), left.clone(), right.clone())?;
    c.separate(left.clone(), right.clone(), 0.25, 2.0)?;
    separate_reference_colors(c.clone(), right.clone(), left.clone())?;
    let program = c.compile(vec![left])?;
    let first = program.resolve(reference.clone())?;
    let report = first
        .snapshot()
        .assessment_report()?
        .ok_or("missing reference report")?;
    let mut bounds = Vec::new();
    for cell in report.cells {
        let ProgramConstraintAssessment::VisiblePairSeparation {
            minimum, maximum, ..
        } = cell.assessment
        else {
            return Err("expected a visible pair".into());
        };
        bounds.push((cell.constraint_id, minimum, maximum));
    }
    assert_eq!(bounds.len(), 3);
    assert!((0.99..=1.01).contains(&bounds[0].1));
    assert_eq!(
        bounds,
        [
            (16, bounds[0].1, 2.0),
            (17, 0.25, 2.0),
            (18, bounds[0].1, 2.0)
        ]
    );
    let failed = program.resolve(context(255, 255))?;
    let problems = failed.violations(Some(right))?;
    assert!(!problems.is_empty());
    assert_eq!(program.resolve(reference)?.state(), "ready");
    for problem in problems {
        let ProgramDiagnostic::HardConstraint { constraint_id, .. } = problem.detail else {
            return Err("expected the reference pair diagnostic".into());
        };
        let (_, minimum, maximum) = bounds
            .iter()
            .find(|b| b.0 == constraint_id)
            .ok_or("unknown constraint")?;
        let range = failed
            .snapshot()
            .pair_separation_range(constraint_id)
            .ok_or("missing pair range")?;
        assert_eq!((range.minimum, range.maximum), (*minimum, *maximum));
    }
    assert!(failed.snapshot().pair_separation_range(u32::MAX).is_none());
    Ok(())
}

#[test]
fn reused_paint_has_one_selected_rgb_and_a_local_material_and_witness() -> TestResult {
    let c = colors(Some(context(255, 238)));
    let page = c.clone().surface("page".into())?;
    let rail = c.clone().surface("rail".into())?;
    let text = Some(Wcag22Criterion::Sc143TextDefault);
    let ink = c.clone().role("ink".into(), gray(32), true)?;
    let body = ink.on(page.clone(), 0.9, text, None)?;
    let strip = reapply_color(c.clone(), body.clone(), rail.clone(), Some(0.03), None)?;
    let caption = reapply_color(c.clone(), strip.clone(), strip.surface(), Some(1.0), text)?;
    let repeated = reapply_color(c.clone(), strip.clone(), page, None, None)?;
    let p = c.compile(vec![
        body.clone(),
        strip.clone(),
        caption.clone(),
        repeated.clone(),
    ])?;
    let first = p.resolve(context(255, 238))?;
    let dark = p.resolve(context(21, 56))?;
    for frame in [&first, &dark] {
        let selected = frame.paint(body.clone())?.ok_or("missing source")?;
        assert_eq!(selected.opacity, 0.9);
        for (material, alpha) in [(&strip, 0.03), (&caption, 1.0), (&repeated, 0.03)] {
            let paint = frame.paint(material.clone())?.ok_or("missing material")?;
            assert_eq!(paint.rgb, selected.rgb);
            assert_eq!(paint.opacity, alpha);
        }
    }
    assert_ne!(first.paint(body.clone())?, dark.paint(body.clone())?);
    let invisible = reapply_color(c.clone(), body, rail, Some(0.0), text)?;
    let refused = c
        .compile(vec![invisible.clone()])?
        .resolve(context(21, 56))?;
    let issues = refused.violations(Some(invisible.clone()))?;
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].requirement, ColorRequirement::Contrast);
    let participant = &issues[0].participants[0];
    assert!(participant.application.same_as(invisible));
    assert_eq!(participant.role, "ink");
    assert_eq!(participant.backdrop, ["rail"]);
    Ok(())
}

#[test]
fn quality_finds_readable_text_when_its_fill_is_also_text_on_a_card() -> TestResult {
    let rgb = |red, green, blue| ProgramRgb8 { red, green, blue };
    let page_rgb = rgb(248, 246, 242);
    let card_rgb = rgb(245, 234, 209);
    let context = HashMap::from([("page".into(), page_rgb), ("card".into(), card_rgb)]);
    let c = colors(None);
    let page = c.clone().surface("page".into())?;
    let card = c.clone().surface("card".into())?;
    let hard = Wcag22Criterion::Sc143TextDefault;
    let brand = role_with_preference(
        c.clone(),
        "brand".into(),
        rgb(228, 155, 0),
        false,
        ColorRolePreference::HueAndChroma,
    )?;
    let fill = brand.on(page, 1., None, None)?;
    let label = c.clone().role("ink".into(), rgb(56, 56, 64), false)?.on(
        fill.surface(),
        1.,
        Some(hard),
        None,
    )?;
    let link = reapply_color(c.clone(), fill, card, None, Some(hard))?;
    let hex = |rgb: ProgramRgb8| format!("#{:02x}{:02x}{:02x}", rgb.red, rgb.green, rgb.blue);
    for early in [true, false] {
        let program = c.compile(vec![link.clone(), label.clone()])?;
        if early {
            let frame = resolve_point_colors(
                program.clone(),
                context.clone(),
                ColorResolutionPriority::FirstFrame,
                None,
            )?;
            assert_eq!(frame.state(), "ready");
        }
        let frame = program.resolve(context.clone())?;
        assert_eq!(frame.state(), "ready", "Quality after early frame: {early}");
        let paints = frame.copy_paints()?.ok_or("missing accepted paints")?;
        for (foreground, background) in [(paints[1].rgb, paints[0].rgb), (paints[0].rgb, card_rgb)]
        {
            assert_eq!(
                evaluate_wcag22(hex(foreground), hex(background), hard)?.decision,
                Wcag22Decision::Pass
            );
        }
    }
    Ok(())
}

#[test]
fn a_reapplied_material_keeps_the_original_roles_character_preference() -> TestResult {
    let rgb = |red, green, blue| ProgramRgb8 { red, green, blue };
    let c = colors(Some(context(255, 230)));
    let page = c.clone().surface("page".into())?;
    let rail = c.clone().surface("rail".into())?;
    let ink = role_with_preference(
        c.clone(),
        "berry".into(),
        rgb(110, 20, 76),
        false,
        ColorRolePreference::HueAndChroma,
    )?;
    let stop = |value| ColorToneStop {
        input: ColorToneValue::Lightness { value },
        desired: ColorToneValue::Lightness { value: 0.9 },
    };
    let text = ink.on(
        page,
        1.0,
        None,
        Some(ColorToneCurve {
            from: None,
            stops: vec![stop(0.0), stop(1.0)],
        }),
    )?;
    let tint = reapply_color(c.clone(), text.clone(), rail, Some(0.03), None)?;
    let f = c
        .compile(vec![text.clone(), tint.clone()])?
        .resolve(HashMap::from([
            ("page".into(), rgb(36, 37, 36)),
            ("rail".into(), gray(20)),
        ]))?;
    let selected = f.paint(text)?.ok_or("missing source")?.rgb;
    assert_eq!(
        f.paint(tint.clone())?.ok_or("missing material")?.rgb,
        selected
    );
    assert_eq!(f.paint(tint)?.ok_or("missing material")?.opacity, 0.03);
    let anchor = oklab(rgb(110, 20, 76));
    let chosen = oklab(selected);
    let hue = |lab: [f64; 3]| lab[2].atan2(lab[1]).to_degrees();
    let difference = (hue(chosen) - hue(anchor) + 540.0) % 360.0 - 180.0;
    assert!(
        difference.abs() < 10.0,
        "a lighter berry must keep its hue, not drift by {difference} degrees"
    );
    assert!(chosen[1].hypot(chosen[2]) > 0.03);
    assert!(chosen[0] > anchor[0]);
    Ok(())
}

fn oklab(rgb: ProgramRgb8) -> [f64; 3] {
    let linear = |channel: u8| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = [linear(rgb.red), linear(rgb.green), linear(rgb.blue)];
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

fn curve() -> ColorToneCurve {
    let stop = |a, b| ColorToneStop {
        input: ColorToneValue::Swatch { color: gray(a) },
        desired: ColorToneValue::Swatch { color: gray(b) },
    };
    ColorToneCurve {
        from: None,
        stops: vec![stop(0, 240), stop(255, 32)],
    }
}

struct Reject(Arc<Mutex<Option<Arc<ColorFrame>>>>);
struct Install(Arc<std::sync::atomic::AtomicUsize>);
impl ColorUpdateHost for Install {
    fn accept(&self, _: Arc<ColorFrame>) -> Result<bool, ColorUpdateError> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(true)
    }
}

#[test]
fn named_witnesses_distinguish_applications_and_only_ready_frames_reach_the_host() -> TestResult {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let c = colors(None);
    let sheet = c.clone().surface("sheet".into())?;
    let tray = c.clone().surface("tray".into())?;
    let frost = c
        .clone()
        .fixed("frost".into(), gray(255))?
        .on(sheet, 0.9, None, None)?;
    let black = c.clone().fixed("legend".into(), gray(0))?;
    let small = black.on(
        frost.surface(),
        1.0,
        Some(Wcag22Criterion::Sc143TextDefault),
        None,
    )?;
    let large = black.on(tray, 1.0, Some(Wcag22Criterion::Sc143TextLargeScale), None)?;
    let program = c.compile(vec![small.clone(), large.clone()])?;
    let partial = || HashMap::from([("sheet".to_owned(), gray(255))]);
    let context =
        |tray| HashMap::from([("sheet".to_owned(), gray(255)), ("tray".into(), gray(tray))]);
    let waiting = program.resolve(partial())?;
    assert_eq!(waiting.state(), "waiting");
    assert_eq!(waiting.missing_inputs(), ["tray"]);
    let calls = Arc::new(AtomicUsize::new(0));
    let install = || Box::new(Install(calls.clone()));
    let first = program.resolve_with(context(255), install())?;
    assert!(first.accepted);
    assert_eq!(first.frame.snapshot().revision(), 2);
    let unavailable = program.resolve_with(partial(), install())?;
    assert!(!unavailable.accepted);
    assert_eq!(unavailable.frame.missing_inputs(), ["tray"]);
    let rejected = program.resolve_with(context(0), install())?;
    assert!(!rejected.accepted);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(rejected.frame.snapshot().revision(), 3);
    assert!(rejected.frame.violations(Some(small.clone()))?.is_empty());
    let all = rejected.frame.violations(None)?;
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].requirement, ColorRequirement::Contrast);
    let participant = &all[0].participants[0];
    assert_eq!(participant.role, "legend");
    assert_eq!(participant.backdrop, ["tray"]);
    assert!(participant.application.same_as(large.clone()));
    assert!(!participant.application.same_as(small.clone()));
    assert_eq!(rejected.frame.violations(Some(large.clone()))?.len(), 1);
    assert!(rejected.frame.paint(large.clone())?.is_none());
    assert!(first.frame.paint(large.clone())?.is_some());
    let stale = program.resolve(partial())?;
    assert_eq!(stale.state(), "stale");
    assert_eq!(stale.snapshot().revision(), 3);
    assert_eq!(stale.missing_inputs(), ["tray"]);
    assert!(stale.paint(large)?.is_none());
    let restored = program.resolve(context(255))?;
    assert_eq!(restored.state(), "ready");
    assert_eq!(restored.snapshot().revision(), 4);
    assert!(restored.missing_inputs().is_empty() && restored.violations(None)?.is_empty());
    Ok(())
}

#[test]
fn pair_witness_identifies_both_sides_including_an_unexported_nested_use() -> TestResult {
    let c = colors(None);
    let page = c.clone().surface("page".into())?;
    let panel = c
        .clone()
        .fixed("panel".into(), gray(255))?
        .on(page.clone(), 0.5, None, None)?;
    let ink = c.clone().fixed("ink".into(), gray(0))?;
    let outer = ink.on(page, 1.0, None, None)?;
    let inner = ink.on(panel.surface(), 1.0, None, None)?;
    c.separate(outer.clone(), inner.clone(), 0.5, 2.0)?;
    let program = c.compile(vec![outer.clone()])?;
    let failed = program.resolve(HashMap::from([("page".into(), gray(255))]))?;
    let violations = failed.violations(Some(inner.clone()))?;
    assert_eq!(violations.len(), 1);
    assert_eq!(violations[0].requirement, ColorRequirement::PairSeparation);
    let participants = &violations[0].participants;
    assert_eq!(participants.len(), 2);
    assert!(participants[0].application.same_as(outer));
    assert!(participants[1].application.same_as(inner.clone()));
    assert_eq!(participants[1].backdrop, ["page", "panel"]);
    assert!(failed.paint(inner).is_err());
    Ok(())
}

impl ColorUpdateHost for Reject {
    fn accept(&self, frame: Arc<ColorFrame>) -> Result<bool, ColorUpdateError> {
        *self.0.lock().map_err(|_| ColorUpdateError::Failed)? = Some(frame);
        Ok(false)
    }
}

struct FailingHost(Arc<ColorProgram>);
impl ColorUpdateHost for FailingHost {
    fn accept(&self, _: Arc<ColorFrame>) -> Result<bool, ColorUpdateError> {
        if matches!(self.0.resolve(context(0, 255)), Err(LabColorsError::Refused { code, .. }) if code == "color_busy")
        {
            Err(uniffi::UnexpectedUniFFICallbackError::new("frame installation failed").into())
        } else {
            Ok(true)
        }
    }
}

#[test]
fn hierarchy_reaches_an_unexported_peer_and_preserves_the_reference() -> TestResult {
    let reference = HashMap::from([("sheet".to_owned(), gray(255))]);
    let c = colors(Some(reference.clone()));
    let page = c.clone().surface("sheet".into())?;
    let title =
        c.clone()
            .role("title".into(), gray(68), true)?
            .on(page.clone(), 1.0, None, None)?;
    let caption = c
        .clone()
        .role("caption".into(), gray(102), true)?
        .on(page, 1.0, None, None)?;
    c.preserve_tonal_hierarchy(vec![title.clone(), caption.clone()])?;
    let program = c.compile(vec![title.clone()])?;
    let first = program.resolve(reference)?;
    assert_eq!(
        first
            .paint(title.clone())?
            .ok_or("missing reference title")?
            .rgb,
        gray(68)
    );
    let second = program.resolve(HashMap::from([("sheet".into(), gray(0))]))?;
    assert_eq!(second.state(), "ready");
    let snapshot = second.snapshot();
    let report = snapshot.assessment_report()?.ok_or("reference report")?;
    assert_eq!(report.tonal_hierarchy.len(), 1);
    assert_eq!(snapshot.output_count(), 1);
    assert!(
        matches!(second.paint(caption), Err(LabColorsError::Refused { code, .. }) if code == "color_unexported_use")
    );
    assert_ne!(
        second.paint(title)?.ok_or("missing new title")?.rgb,
        gray(68)
    );
    Ok(())
}

#[test]
fn same_roles_as_javascript_keep_separate_paints_nested_tones_and_frame_history() -> TestResult {
    let c = colors(Some(context(255, 0)));
    let page = c.clone().surface("page".into())?;
    let rail = c.clone().surface("rail".into())?;
    let panel = c
        .clone()
        .fixed("glass".into(), gray(32))?
        .on(rail, 0.5, None, None)?;
    let ink = c.clone().role("lettering".into(), gray(102), true)?;
    let contrast = Some(Wcag22Criterion::Sc143TextDefault);
    let body = ink.on(page, 1.0, contrast, None)?;
    let label = ink.on(panel.surface(), 1.0, contrast, Some(curve()))?;
    let unused = ink.on(c.clone().surface("spare".into())?, 1.0, None, None)?;
    c.separate(body.clone(), label.clone(), 0.05, 2.0)?;
    let program = c.compile(vec![
        label.clone(),
        panel.clone(),
        body.clone(),
        label.clone(),
    ])?;
    let wire = include_bytes!("../../labcolors-core/tests/fixtures/authored-surfaces.lcpw");
    let js = compile_program_wire(wire.to_vec(), 1)?;
    let first = program.resolve(context(255, 0))?;
    assert_eq!(first.state(), "ready");
    let light = first.paint(body.clone())?.ok_or("missing body")?;
    let dark = first.paint(label.clone())?.ok_or("missing label")?;
    assert_ne!(light, dark);
    assert_eq!(
        first.paint(panel.clone())?.ok_or("missing panel")?,
        ColorPaint {
            rgb: gray(32),
            opacity: 0.5
        }
    );
    let expected = js.update_observed(1, vec![1], vec![255, 255, 255, 0, 0, 0], 2)?;
    assert_eq!(
        first.snapshot().assessment_report()?,
        expected.assessment_report()?
    );
    assert_eq!(
        first.snapshot().copy_output_table()?,
        expected.copy_output_table()?
    );
    assert_eq!(first.snapshot().output_count(), 3);
    let fill = first.paint(panel.clone())?.ok_or("missing panel")?;
    assert_eq!(first.copy_paints()?, Some(vec![dark, fill, light, dark]));
    assert!(
        matches!(first.violations(Some(unused.clone())), Err(LabColorsError::Refused { code, .. }) if code == "color_unreachable_use")
    );
    assert!(
        matches!(first.paint(unused), Err(LabColorsError::Refused {code,..}) if code == "color_unexported_use")
    );

    let other = colors(None);
    let foreign_surface = other.clone().surface("page".into())?;
    assert!(
        matches!(ink.on(foreign_surface.clone(), 1.0, None, None), Err(LabColorsError::Refused { code,.. }) if code == "color_foreign_reference")
    );
    let foreign =
        other
            .clone()
            .fixed("lettering".into(), gray(102))?
            .on(foreign_surface, 1.0, None, None)?;
    assert!(first.paint(foreign.clone()).is_err());
    assert!(
        matches!(first.violations(Some(foreign.clone())), Err(LabColorsError::Refused { code, .. }) if code == "color_foreign_reference")
    );
    assert!(c.compile(vec![foreign]).is_err());
    assert!(
        program
            .resolve(HashMap::from([("typo".into(), gray(0))]))
            .is_err()
    );
    let capture = Arc::new(Mutex::new(None));
    assert!(
        !program
            .resolve_with(context(0, 255), Box::new(Reject(capture.clone())))?
            .accepted
    );
    let retained = capture
        .lock()
        .map_err(|_| "poisoned capture")?
        .take()
        .ok_or("missing rejected frame")?;
    assert!(matches!(
        program.resolve_with(context(0, 255), Box::new(FailingHost(program.clone()))),
        Err(LabColorsError::Refused { code, operation }) if code == "program_host_protocol" && operation == "ColorUpdateHost.accept"
    ));
    let next = program.resolve(context(0, 255))?;
    assert_eq!(next.state(), "ready");
    assert_eq!(next.snapshot().revision(), 2);
    let expected = js.update_observed(2, vec![1], vec![0, 0, 0, 255, 255, 255], 2)?;
    assert_eq!(
        next.snapshot().copy_output_table()?,
        expected.copy_output_table()?
    );
    assert_eq!(next.paint(body.clone())?, retained.paint(body.clone())?);
    assert_ne!(next.paint(body.clone())?, Some(light));
    assert_eq!(first.paint(body)?, Some(light));
    assert_eq!(first.copy_paints()?, Some(vec![dark, fill, light, dark]));
    assert_eq!(program.resolve(HashMap::new())?.copy_paints()?, None);
    Ok(())
}
#[test]
fn authored_pigment_palette_is_an_exact_set_in_joint_composition() -> TestResult {
    let context = |value| HashMap::from([("sheet".into(), gray(value))]);
    let c = colors(Some(context(255)));
    let options = ColorRoleOptions::default();
    for invalid in [vec![], vec![gray(20); 2]] {
        assert!(
            c.clone()
                .role_from_palette("ink".into(), gray(119), invalid, options)
                .is_err()
        );
    }
    let sheet = c.clone().surface("sheet".into())?;
    let ink = c
        .clone()
        .role_from_palette("ink".into(), gray(119), vec![gray(244), gray(17)], options)?
        .on(
            sheet.clone(),
            1.0,
            Some(Wcag22Criterion::Sc143TextDefault),
            None,
        )?;
    let other = c.clone().role("other".into(), gray(119), true)?.on(
        sheet,
        1.0,
        Some(Wcag22Criterion::Sc143TextDefault),
        None,
    )?;
    let graph = c.compile(vec![ink.clone(), other])?;
    for (ground, expected) in [(255, 17), (0, 244)] {
        let frame = graph.resolve(context(ground))?;
        assert_eq!(frame.state(), "ready");
        assert_eq!(
            frame.paint(ink.clone())?.ok_or("missing ink")?.rgb,
            gray(expected)
        );
    }
    Ok(())
}
