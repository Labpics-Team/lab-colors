use ColorFieldPresentation::{IsolatedSwatch, Scene};
use labcolors::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const WHITE: ProgramRgb8 = ProgramRgb8 {
    red: 255,
    green: 255,
    blue: 255,
};
const BROWN: ProgramRgb8 = ProgramRgb8 {
    red: 185,
    green: 122,
    blue: 87,
};

fn context(backdrop: ProgramRgb8) -> ColorCompositionContext {
    ColorCompositionContext {
        surfaces: HashMap::from([("paper".into(), backdrop)]),
        ..Default::default()
    }
}

struct Draw {
    program: Arc<ColorProgram>,
    ink: Arc<ColorUse>,
    coverage: Arc<ColorOpacity>,
    opacities: Arc<Mutex<Vec<f64>>>,
    marked: bool,
}

impl ColorFieldRenderer for Draw {
    fn draw(
        &self,
        input: Arc<ColorMaterialRenderInput>,
    ) -> Result<MaterialRasterImage, LabColorsError> {
        // A host can reenter the program. Both the paint and backdrop stay in this draw's frame.
        self.program.resolve(context(BROWN).surfaces)?;
        let paint = input.paint(self.ink.clone())?;
        assert_eq!(input.opacity(self.coverage.clone())?, paint.opacity);
        self.opacities
            .lock()
            .expect("renderer opacity log")
            .push(paint.opacity);
        let rgb = if paint.opacity == 0. {
            input
                .surface("paper".into())
                .expect("registered paper surface")
        } else {
            assert_eq!(paint.opacity, 1.);
            paint.rgb
        };
        let mut rgba = [rgb.red, rgb.green, rgb.blue, 255].repeat(2);
        if self.marked && rgb == WHITE {
            rgba[4] -= 1;
        }
        Ok(MaterialRasterImage {
            width: 2,
            height: 1,
            rgba,
        })
    }
}

struct CoatingProgram {
    program: Arc<ColorProgram>,
    ink: Arc<ColorUse>,
    coverage: Arc<ColorOpacity>,
}

fn program(
    pigment: ProgramRgb8,
    preferred: f64,
    label: Option<Wcag22Criterion>,
) -> Result<CoatingProgram, LabColorsError> {
    let c = colors(None);
    let paper = c.clone().surface("paper".into())?;
    let coverage = select_color_opacity(
        c.clone(),
        ColorOpacityDomain::Values {
            preferred,
            alternatives: vec![1. - preferred],
        },
    )?;
    let ink = apply_color_with_opacity(
        c.clone().fixed("pigment".into(), pigment)?,
        paper,
        coverage.clone(),
        None,
        None,
    )?;
    let mut outputs = vec![ink.clone()];
    if let Some(criterion) = label {
        outputs.push(c.clone().fixed("label".into(), WHITE)?.on(
            ink.surface(),
            1.,
            Some(criterion),
            None,
        )?);
    }
    Ok(CoatingProgram {
        program: c.compile(outputs)?,
        ink,
        coverage,
    })
}

#[test]
fn a_pigment_preview_has_its_own_palette_and_observations() -> Result<(), LabColorsError> {
    let CoatingProgram {
        program: live, ink, ..
    } = program(BROWN, 1., None)?;
    let rgb = |frame: Arc<ColorFrame>| -> Result<_, LabColorsError> {
        Ok(frame.paint(ink.clone())?.expect("ready coating").rgb)
    };
    let palette = |value| HashMap::from([("pigment".into(), value)]);
    let on_paper = || context(BROWN).surfaces;
    let base = live.resolve_anchors(on_paper(), palette(WHITE), None, None)?;
    assert_eq!(rgb(base.clone())?, WHITE);
    let blue = ProgramRgb8 {
        red: 0,
        green: 163,
        blue: 232,
    };
    for (edit, expected) in [
        (HashMap::new(), WHITE),
        (palette(WHITE), WHITE),
        (palette(blue), blue),
    ] {
        let draft = live.preview(edit)?;
        assert_eq!(draft.resolve(HashMap::new())?.state(), "waiting");
        let held = draft.resolve(on_paper())?;
        assert_eq!(rgb(held.clone())?, expected);
        assert_eq!(
            rgb(draft.resolve_anchors(on_paper(), palette(BROWN), None, None)?)?,
            BROWN
        );
        drop(draft);
        assert_eq!(rgb(held)?, expected);
        assert_eq!(rgb(live.resolve(on_paper())?)?, WHITE);
    }
    assert!(
        live.preview(HashMap::from([("missing".into(), blue)]))
            .is_err()
    );
    let accepted = live.preview(palette(blue))?;
    drop(live);
    assert_eq!(rgb(accepted.resolve(on_paper())?)?, blue);
    assert_eq!(rgb(base)?, WHITE);
    Ok(())
}

#[test]
fn native_swatch_returns_the_drawn_image_and_its_admitted_frame() -> Result<(), LabColorsError> {
    for (pigment, backdrop, preferred, selected) in [(WHITE, BROWN, 0., 1.), (BROWN, WHITE, 1., 0.)]
    {
        let CoatingProgram {
            program,
            ink,
            coverage,
        } = program(pigment, preferred, None)?;
        let opacities = Arc::new(Mutex::new(Vec::new()));
        let renderer = |marked| {
            Box::new(Draw {
                program: program.clone(),
                ink: ink.clone(),
                coverage: coverage.clone(),
                opacities: opacities.clone(),
                marked,
            })
        };
        let scene = program.prefer_cleaner(context(backdrop), Scene, renderer(false))?;
        assert_eq!(scene.decision, "outside-model");
        assert!(scene.model.is_none());
        assert_eq!((scene.ordinary_rgb, scene.selected_rgb), (None, None));
        assert_eq!(
            scene.image.expect("ready scene image").rgba,
            [185, 122, 87, 255].repeat(2)
        );
        assert_eq!(
            opacities.lock().expect("renderer opacity log").as_slice(),
            &[preferred]
        );
        let result = program.prefer_cleaner(context(backdrop), IsolatedSwatch, renderer(false))?;
        assert_eq!(result.decision, "improved");
        assert_eq!(
            result.model.as_deref(),
            Some("skilters-2023-ordinal-srgb8-v1")
        );
        assert_eq!(
            (result.ordinary_rgb, result.selected_rgb),
            (Some(BROWN), Some(WHITE))
        );
        assert_eq!(
            result.image.expect("selected swatch image").rgba,
            vec![255; 8]
        );
        assert_eq!(
            result.frame.paint(ink.clone())?.map(|paint| paint.opacity),
            Some(selected)
        );
        let outside = program.prefer_cleaner(context(backdrop), IsolatedSwatch, renderer(true))?;
        assert_eq!(outside.decision, "outside-model");
        assert_eq!(
            outside.image.expect("retained ordinary image").rgba,
            [185, 122, 87, 255].repeat(2)
        );
        assert_eq!(
            outside.frame.paint(ink.clone())?.map(|paint| paint.opacity),
            Some(preferred)
        );
        opacities.lock().expect("renderer opacity log").clear();
        let missing =
            program.prefer_cleaner(Default::default(), IsolatedSwatch, renderer(false))?;
        assert_eq!(missing.decision, "unavailable");
        assert!(missing.image.is_none());
        assert!(missing.rendering.is_none());
        assert_eq!(missing.frame.missing_inputs(), vec!["paper"]);
        assert!(opacities.lock().expect("renderer opacity log").is_empty());
    }
    Ok(())
}

#[test]
fn native_swatch_draws_only_frames_that_keep_the_local_contrast() -> Result<(), LabColorsError> {
    let CoatingProgram {
        program,
        ink,
        coverage,
    } = program(WHITE, 0., Some(Wcag22Criterion::Sc143TextLargeScale))?;
    let opacities = Arc::new(Mutex::new(Vec::new()));
    let result = program.prefer_cleaner(
        context(BROWN),
        IsolatedSwatch,
        Box::new(Draw {
            program: program.clone(),
            ink: ink.clone(),
            coverage: coverage.clone(),
            opacities: opacities.clone(),
            marked: false,
        }),
    )?;
    assert_eq!(result.decision, "no-alternative");
    drop(program);
    let rendering = result
        .rendering
        .expect("ready field retains its physical paints");
    assert_eq!(rendering.paint(ink)?.opacity, 0.);
    assert_eq!(rendering.opacity(coverage)?, 0.);
    assert_eq!(result.selected_rgb, Some(BROWN));
    assert_eq!(
        opacities.lock().expect("renderer opacity log").as_slice(),
        &[0.]
    );
    Ok(())
}

struct Series {
    west: Arc<ColorUse>,
    east: Arc<ColorUse>,
}

impl ColorFieldRenderer for Series {
    fn draw(
        &self,
        input: Arc<ColorMaterialRenderInput>,
    ) -> Result<MaterialRasterImage, LabColorsError> {
        let mut rgba = Vec::new();
        for (name, app) in [("west", &self.west), ("east", &self.east)] {
            let paint = input.paint(app.clone())?;
            let base = input
                .surface(name.into())
                .ok_or_else(|| LabColorsError::Refused {
                    code: "missing_surface".into(),
                    operation: name.into(),
                })?;
            let channels = |c: ProgramRgb8| [c.red, c.green, c.blue];
            for (b, p) in channels(base).into_iter().zip(channels(paint.rgb)) {
                rgba.push(
                    (f64::from(b) + (f64::from(p) - f64::from(b)) * paint.opacity).round() as u8,
                );
            }
            rgba.push(255);
        }
        Ok(MaterialRasterImage {
            width: 2,
            height: 1,
            rgba,
        })
    }
}

#[test]
fn native_field_uses_the_authored_render_and_selects_a_nonidentical_material()
-> Result<(), Box<dyn std::error::Error>> {
    let (a, b) = (
        ProgramRgb8 {
            red: 64,
            green: 128,
            blue: 192,
        },
        ProgramRgb8 {
            red: 192,
            green: 128,
            blue: 64,
        },
    );
    let surfaces = |west, east| HashMap::from([("west".into(), west), ("east".into(), east)]);
    let c = colors(Some(surfaces(b, a)));
    let coverage = select_color_opacity(
        c.clone(),
        ColorOpacityDomain::Values {
            preferred: 0.5,
            alternatives: vec![0.25, 0.75],
        },
    )?;
    let bar = |name: &str, rgb, ground: &str| {
        apply_color_with_opacity(
            c.clone().fixed(name.into(), rgb)?,
            c.clone().surface(ground.into())?,
            coverage.clone(),
            None,
            None,
        )
    };
    let west = bar("warm", b, "west")?;
    let east = bar("cool", a, "east")?;
    let p = c.compile(vec![west.clone(), east.clone()])?;
    let run = |w, e| {
        p.prefer_authored_field(
            ColorCompositionContext {
                surfaces: surfaces(w, e),
                ..Default::default()
            },
            Box::new(Series {
                west: west.clone(),
                east: east.clone(),
            }),
        )
    };
    let result = run(a, b)?;
    assert_eq!(result.decision, "toward-reference");
    assert_eq!(result.model, None);
    assert_eq!((result.ordinary_rgb, result.selected_rgb), (None, None));
    assert_eq!(
        result
            .rendering
            .ok_or("no selected rendering")?
            .opacity(coverage)?,
        0.75
    );
    assert_eq!(
        result.image.ok_or("no selected image")?.rgba,
        [160, 128, 96, 255, 96, 128, 160, 255]
    );
    assert_eq!(run(b, a)?.decision, "at-reference");
    assert_eq!(
        p.resolve(surfaces(a, b))?
            .paint(west.clone())?
            .ok_or("ordinary frame has no west series")?
            .opacity,
        0.5
    );
    Ok(())
}

struct WireField(Arc<ProgramRuntime>);

impl ProgramFieldPreparer for WireField {
    fn prepare(
        &self,
        opacities: HashMap<u32, f64>,
    ) -> Result<MaterialRasterPreparation, LabColorsError> {
        let trial = self
            .0
            .composition_trial(HashMap::new())?
            .expect("scalar trial");
        let frame =
            trial.update_observed_with_opacities(1, vec![1], vec![185, 122, 87], 1, opacities)?;
        if frame.state() != "ready" {
            return Ok(MaterialRasterPreparation::NotReady);
        }
        assert_eq!(frame.output_rgb(0)?, [255; 3]);
        let input = match frame.output_opacity(0)? {
            0.0 => 27,
            1.0 => 34,
            alpha => panic!("unexpected coverage {alpha}"),
        };
        Ok(MaterialRasterPreparation::Ready { input })
    }
}

impl ProgramFieldRenderer for WireField {
    fn draw(&self, input: u32) -> Result<MaterialRasterImage, LabColorsError> {
        let pixel = match input {
            27 => [185, 122, 87, 255],
            34 => [255; 4],
            _ => panic!("unprepared input {input}"),
        };
        Ok(MaterialRasterImage {
            width: 2,
            height: 1,
            rgba: pixel.repeat(2),
        })
    }
}

#[test]
fn native_wire_selects_the_actual_prepared_input_and_complete_image() -> Result<(), LabColorsError>
{
    use labcolors_core::program_wire::{
        AuthoredColorGraph, AuthoredColorNode, AuthoredColorOptions, AuthoredColorRole,
        AuthoredOpacityChoice,
    };
    let declaration = AuthoredColorGraph {
        roles: vec![AuthoredColorRole {
            name: "ink".into(),
            anchor: labcolors_core::Srgb8::new([255; 3]),
            fixed: true,
            neutral: false,
        }],
        nodes: vec![
            AuthoredColorNode::Input {
                name: "paper".into(),
                reference: None,
            },
            AuthoredColorNode::Use {
                role: 0,
                backdrop: 0,
                opacity: 0.,
                contrast: None,
                tone: None,
            },
        ],
        relations: vec![],
    };
    let mut options = AuthoredColorOptions::default();
    options.opacity_ports.insert(1, 9);
    options.selected_opacities.insert(
        9,
        AuthoredOpacityChoice::values(0., vec![1.]).expect("two valid coverages"),
    );
    let bytes = declaration
        .encode_with_options(&[1], false, &options)
        .expect("valid scalar program")
        .composition
        .bytes;
    let runtime = compile_color_program(bytes, 1)?;
    let choose = |presentation| {
        runtime.prefer_cleaner_material(
            presentation,
            27,
            HashMap::new(),
            Box::new(WireField(runtime.clone())),
            Box::new(WireField(runtime.clone())),
        )
    };
    assert_eq!(presentation_model(Scene), None);
    let scene = choose(Scene)?;
    assert_eq!(
        (scene.decision.as_str(), scene.input),
        ("outside-model", 27)
    );
    assert_eq!(
        presentation_model(IsolatedSwatch).as_deref(),
        Some("skilters-2023-ordinal-srgb8-v1")
    );
    let chosen = choose(IsolatedSwatch)?;
    assert_eq!((chosen.decision.as_str(), chosen.input), ("improved", 34));
    assert_eq!(
        (chosen.ordinary_rgb, chosen.selected_rgb),
        (Some(BROWN), Some(WHITE))
    );
    assert_eq!(chosen.image.rgba, [255; 8]);
    let reference = capture_raster_reference(2, 1, vec![255; 8]).expect("opaque authored image");
    let toward = runtime.prefer_reference_material(
        reference,
        27,
        HashMap::new(),
        Box::new(WireField(runtime.clone())),
        Box::new(WireField(runtime.clone())),
    )?;
    assert_eq!(
        (toward.decision.as_str(), toward.input),
        ("toward-reference", 34)
    );
    assert_eq!((toward.ordinary_rgb, toward.selected_rgb), (None, None));
    Ok(())
}

#[test]
fn native_registered_swatch_selects_declared_paint_without_changing_coverage()
-> Result<(), LabColorsError> {
    let c = colors(Some(HashMap::from([("paper".into(), WHITE)])));
    let pigment =
        c.clone()
            .role_from_palette("ink".into(), BROWN, vec![WHITE, BROWN], Default::default())?;
    let ink = pigment.on(c.clone().surface("paper".into())?, 1., None, None)?;
    let program = c.compile(vec![ink.clone()])?;
    let grid = ColorPixelGrid::new(-1, 4, 3, 1)?;
    let substrate = grid.rgba8([0, 0, 0, 255].repeat(3))?;
    let scene = grid.scene(
        HashMap::from([("paper".into(), substrate)]),
        vec![ink.clone().at(grid.rectangle(-1, 4, 3, 1)?)],
        None,
    )?;
    struct PigmentField {
        ink: Arc<ColorUse>,
        allow_authored_surface: bool,
    }
    impl ColorFieldRenderer for PigmentField {
        fn draw(
            &self,
            input: Arc<ColorMaterialRenderInput>,
        ) -> Result<MaterialRasterImage, LabColorsError> {
            let paint = input.paint(self.ink.clone())?;
            assert_eq!(paint.opacity, 1.);
            let mut rgba = if let Some(substrate) = input.pixel_surface("paper".into()) {
                let bytes = substrate.copy_rgba8()?;
                assert_eq!(bytes, [0, 0, 0, 255].repeat(3));
                bytes
            } else {
                assert!(
                    self.allow_authored_surface,
                    "missing registered pixel plane"
                );
                let rgb = input.surface("paper".into()).expect("authored substrate");
                assert_eq!(rgb, WHITE);
                [rgb.red, rgb.green, rgb.blue, 255].repeat(3)
            };
            for pixel in rgba.chunks_exact_mut(4) {
                pixel.copy_from_slice(&[paint.rgb.red, paint.rgb.green, paint.rgb.blue, 255]);
            }
            Ok(MaterialRasterImage {
                width: 3,
                height: 1,
                rgba,
            })
        }
    }
    let observed = program.prefer_cleaner_scene(
        scene.clone(),
        HashMap::new(),
        IsolatedSwatch,
        Box::new(PigmentField {
            ink: ink.clone(),
            allow_authored_surface: false,
        }),
    )?;
    assert_eq!(observed.decision, "improved");
    assert_eq!(observed.ordinary_rgb, Some(BROWN));
    assert_eq!(
        observed
            .frame
            .paint(ink.clone())?
            .expect("physical selection")
            .rgb,
        WHITE
    );
    assert_eq!(observed.image.expect("complete readback").rgba, [255; 12]);
    let replay = program.prefer_authored_pixel_field(
        scene.clone(),
        HashMap::new(),
        Box::new(PigmentField {
            ink: ink.clone(),
            allow_authored_surface: true,
        }),
    )?;
    assert_eq!(replay.decision, "at-reference");
    assert_eq!(replay.frame.paint(ink)?.expect("ordinary paint").rgb, BROWN);
    Ok(())
}

#[test]
fn two_visible_pins_can_resolve_to_one_physical_pigment_or_incomparable_fields()
-> Result<(), LabColorsError> {
    struct DrawPair([Arc<ColorUse>; 2]);
    impl ColorFieldRenderer for DrawPair {
        fn draw(
            &self,
            input: Arc<ColorMaterialRenderInput>,
        ) -> Result<MaterialRasterImage, LabColorsError> {
            let mut rgba = Vec::new();
            for application in &self.0 {
                let paint = input.paint(application.clone())?;
                assert_eq!(paint.opacity, 1.);
                rgba.extend_from_slice(&[paint.rgb.red, paint.rgb.green, paint.rgb.blue, 255]);
            }
            Ok(MaterialRasterImage {
                width: 2,
                height: 1,
                rgba,
            })
        }
    }
    let teal = ProgramRgb8 {
        red: 0,
        green: 128,
        blue: 128,
    };
    let blue = ProgramRgb8 {
        red: 0,
        green: 163,
        blue: 232,
    };
    for (max_change, decision, expected) in [
        (0.30, "improved", blue),
        (0.36, "ambiguous-composition", BROWN),
    ] {
        let c = colors(None);
        let canvas = c.clone().surface("canvas".into())?;
        let preview = c.clone().surface("preview".into())?;
        let ink = c
            .clone()
            .role_with_options(
                "ink".into(),
                BROWN,
                ColorRoleOptions {
                    max_change: Some(max_change),
                    max_hue_deviation: Some(180.),
                    chroma: Some(ColorRange {
                        minimum: 0.,
                        maximum: 1.,
                    }),
                    ..Default::default()
                },
            )?
            .on(canvas, 1., None, None)?;
        let repeated = reapply_color(c.clone(), ink.clone(), preview, None, None)?;
        let selected = c
            .compile(vec![ink.clone(), repeated.clone()])?
            .prefer_cleaner(
                ColorCompositionContext {
                    surfaces: HashMap::from([("canvas".into(), teal), ("preview".into(), teal)]),
                    ..Default::default()
                },
                IsolatedSwatch,
                Box::new(DrawPair([ink, repeated])),
            )?;
        assert_eq!(selected.decision, decision);
        assert_eq!(selected.selected_rgb, Some(expected));
        assert_eq!(
            selected.image.expect("whole field").rgba,
            [expected.red, expected.green, expected.blue, 255].repeat(2)
        );
    }
    Ok(())
}

#[test]
fn authored_field_retries_the_verified_source_instead_of_the_declared_anchor()
-> Result<(), LabColorsError> {
    struct DrawCaption(Arc<ColorUse>);
    impl ColorFieldRenderer for DrawCaption {
        fn draw(
            &self,
            input: Arc<ColorMaterialRenderInput>,
        ) -> Result<MaterialRasterImage, LabColorsError> {
            let paint = input.paint(self.0.clone())?;
            let paper = input
                .surface("paper".into())
                .or_else(|| {
                    input
                        .gradient("paper".into())
                        .map(|field| field.stops[0].color)
                })
                .expect("backdrop");
            Ok(MaterialRasterImage {
                width: 2,
                height: 1,
                rgba: vec![
                    paint.rgb.red,
                    paint.rgb.green,
                    paint.rgb.blue,
                    255,
                    paper.red,
                    paper.green,
                    paper.blue,
                    255,
                ],
            })
        }
    }
    let rgb = |red, green, blue| ProgramRgb8 { red, green, blue };
    let paper = rgb(212, 219, 228);
    let changed = rgb(215, 223, 230);
    let c = colors(Some(HashMap::from([("paper".into(), paper)])));
    let ink = c
        .clone()
        .role("caption".into(), rgb(150, 150, 150), false)?
        .on(
            c.clone().surface("paper".into())?,
            1.,
            Some(Wcag22Criterion::Sc143TextDefault),
            None,
        )?;
    let program = c.compile(vec![ink.clone()])?;
    let ordinary = program.resolve(context(changed).surfaces)?;
    assert_eq!(
        ordinary.paint(ink.clone())?.expect("ready").rgb,
        rgb(98, 98, 98)
    );
    let selected =
        program.prefer_authored_field(context(changed), Box::new(DrawCaption(ink.clone())))?;
    assert_eq!(selected.decision, "toward-reference");
    assert_eq!(
        selected.frame.paint(ink.clone())?.expect("selected").rgb,
        rgb(96, 96, 96)
    );
    assert_eq!(
        selected.image.expect("complete field").rgba,
        [96, 96, 96, 255, 215, 223, 230, 255]
    );
    let gradient = ColorGradient {
        stops: vec![
            ProgramGradientStop {
                at: 0.0,
                color: changed,
            },
            ProgramGradientStop {
                at: 1.0,
                color: rgb(217, 223, 230),
            },
        ],
        coordinate: None,
    };
    let modeled = program.prefer_authored_field(
        ColorCompositionContext {
            gradients: HashMap::from([("paper".into(), gradient)]),
            ..Default::default()
        },
        Box::new(DrawCaption(ink.clone())),
    )?;
    assert_eq!(modeled.frame.state(), "modeled");
    assert_eq!(modeled.decision, "toward-reference");
    assert_eq!(
        modeled.frame.paint(ink)?.expect("selected").rgb,
        rgb(96, 96, 96)
    );
    Ok(())
}

#[test]
fn one_registered_coating_restores_two_pigments_under_the_same_viewing_conditions()
-> Result<(), LabColorsError> {
    struct CoatedPanel {
        film: Arc<ColorUse>,
        stamp: Arc<ColorUse>,
        coating: Arc<ColorOpacity>,
        neighbor_changed: bool,
        half_down: bool,
    }
    impl ColorFieldRenderer for CoatedPanel {
        fn draw(
            &self,
            input: Arc<ColorMaterialRenderInput>,
        ) -> Result<MaterialRasterImage, LabColorsError> {
            let base = input.surface("paper".into()).expect("registered paper");
            assert_eq!(input.opacity(self.coating.clone())?, 0.5);
            let pixel = |application: &Arc<ColorUse>| -> Result<[u8; 4], LabColorsError> {
                let paint = input.paint(application.clone())?;
                assert_eq!(paint.opacity, 0.5);
                let over = |source: u8, ground: u8| {
                    if self.half_down {
                        return ((u16::from(source) + u16::from(ground)) / 2) as u8;
                    }
                    (f64::from(source) * paint.opacity + f64::from(ground) * (1. - paint.opacity))
                        .round() as u8
                };
                Ok([
                    over(paint.rgb.red, base.red),
                    over(paint.rgb.green, base.green),
                    over(paint.rgb.blue, base.blue),
                    255,
                ])
            };
            let panel = pixel(&self.film)?;
            let stamped = pixel(&self.stamp)?;
            let mut rgba = [230, 230, 230, 255].repeat(64 * 40);
            for y in 6..29 {
                for x in 5..53 {
                    let offset = 4 * (64 * y + x);
                    let fill = if (8..12).contains(&x) && (9..13).contains(&y) {
                        stamped
                    } else {
                        panel
                    };
                    rgba[offset..offset + 4].copy_from_slice(&fill);
                }
            }
            if self.neighbor_changed && base.red == 140 {
                rgba[0] = 229;
            }
            Ok(MaterialRasterImage {
                width: 64,
                height: 40,
                rgba,
            })
        }
    }
    let rgb = |red, green, blue| ProgramRgb8 { red, green, blue };
    let paper = rgb(160, 160, 160);
    let changed = rgb(140, 140, 140);
    let over = |half_down: bool, source: u8, ground: u8| -> u8 {
        if half_down {
            ((u16::from(source) + u16::from(ground)) / 2) as u8
        } else {
            (f64::from(source) * 0.5 + f64::from(ground) * 0.5).round() as u8
        }
    };
    // A role palette names the authored pigment and one pigment that renders
    // to the same visible byte on the changed ground under this renderer's
    // quantization. The test then exercises restoration itself, not which
    // continuous shade a path happens to generate.
    let inverse_palette = |anchor: ProgramRgb8, half_down: bool| -> Vec<ProgramRgb8> {
        let channel = |source: u8| -> u8 {
            let target = over(half_down, source, 160);
            (0..=255u8)
                .find(|&candidate| over(half_down, candidate, 140) == target)
                .expect("a byte has an inverse on the changed ground")
        };
        let inverse = rgb(
            channel(anchor.red),
            channel(anchor.green),
            channel(anchor.blue),
        );
        assert_ne!(inverse, anchor);
        vec![anchor, inverse]
    };
    // The second renderer quantizes half-byte ties down. Its two endpoints miss
    // different regions, and only the mixed physical sources restore the field.
    for (protected, half_down, mark) in [
        (false, false, rgb(62, 83, 119)),
        (true, false, rgb(62, 83, 119)),
        (false, true, rgb(158, 83, 30)),
    ] {
        let c = colors(Some(context(paper).surfaces));
        let base = c.clone().surface("paper".into())?;
        let coat = declare_color_opacity(c.clone(), "coat".into(), 0.5)?;
        let film = c.clone().role_from_palette(
            "film".into(),
            rgb(80, 80, 80),
            inverse_palette(rgb(80, 80, 80), half_down),
            ColorRoleOptions {
                max_change: Some(0.25),
                prefer: Some(ColorRolePreference::HueAndChroma),
                ..Default::default()
            },
        )?;
        let stamp = if protected {
            c.clone().fixed("stamp".into(), mark)?
        } else {
            c.clone().role_from_palette(
                "stamp".into(),
                mark,
                inverse_palette(mark, half_down),
                ColorRoleOptions {
                    max_hue_deviation: Some(180.),
                    chroma: Some(ColorRange {
                        minimum: 0.,
                        maximum: 1.,
                    }),
                    max_change: Some(0.30),
                    prefer: Some(ColorRolePreference::HueAndChroma),
                    ..Default::default()
                },
            )?
        };
        let on_coat =
            |source| apply_color_with_opacity(source, base.clone(), coat.clone(), None, None);
        let film = on_coat(film)?;
        let stamp = on_coat(stamp)?;
        let program = c.compile(vec![film.clone(), stamp.clone()])?;
        let draw = |neighbor_changed| {
            Box::new(CoatedPanel {
                film: film.clone(),
                stamp: stamp.clone(),
                coating: coat.clone(),
                neighbor_changed,
                half_down,
            })
        };
        let observation = |base| ColorCompositionContext {
            opacities: HashMap::from([("coat".into(), 0.5)]),
            ..context(base)
        };
        let original = program.prefer_authored_field(observation(paper), draw(false))?;
        assert_eq!(original.decision, "at-reference");
        let expected = original.image.expect("authored field").rgba;
        let result = program.prefer_authored_field(observation(changed), draw(false))?;
        let selected = result.rendering.expect("selected rendering");
        assert_eq!(selected.field_relation(false), "unavailable");
        if protected {
            assert_ne!(result.decision, "restored");
            assert_eq!(selected.paint(stamp)?.rgb, mark);
            assert_eq!(selected.field_relation(true), "incomparable");
        } else {
            assert_eq!(result.decision, "restored");
            assert_eq!(selected.field_relation(true), "not-dirtier");
            assert_eq!(result.image.expect("selected field").rgba, expected);
            assert_ne!(selected.paint(film.clone())?.rgb, rgb(80, 80, 80));
            assert_ne!(selected.paint(stamp.clone())?.rgb, mark);
            assert_eq!(draw(false).draw(selected)?.rgba, expected);
            let neighbor = program.prefer_authored_field(observation(changed), draw(true))?;
            assert_ne!(neighbor.decision, "restored");
            assert_eq!(
                neighbor
                    .rendering
                    .expect("selected rendering")
                    .field_relation(true),
                "incomparable"
            );
            assert_eq!(neighbor.image.expect("whole field").rgba[0], 229);
        }
    }
    Ok(())
}
