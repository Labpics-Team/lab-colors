use labcolors::*;
use std::collections::HashMap;
use std::sync::Arc;

fn gray(value: u8) -> ProgramRgb8 {
    ProgramRgb8 {
        red: value,
        green: value,
        blue: value,
    }
}

#[test]
fn selected_opacity_and_animated_backdrop_share_every_hard_contrast_case()
-> Result<(), Box<dyn std::error::Error>> {
    let system = colors(None);
    let ground = system.clone().surface("page".into())?;
    let fade = declare_color_opacity(system.clone(), "fade".into(), 0.0)?;
    let film = apply_color_with_opacity(
        system.clone().fixed("film".into(), gray(128))?,
        ground,
        fade.clone(),
        None,
        None,
    )?;
    let alpha = select_color_opacity(
        system.clone(),
        ColorOpacityDomain::Values {
            preferred: 0.6,
            alternatives: vec![1.0],
        },
    )?;
    let ink = apply_color_with_opacity(
        system.clone().fixed("ink".into(), gray(0))?,
        film.surface(),
        alpha,
        Some(Wcag22Criterion::Sc143TextDefault),
        None,
    )?;
    let program = compile_material_colors(
        system,
        vec![ink.clone()],
        ColorMaterialField {
            coordinate: "phase".into(),
            direct: vec![fade],
            complement: vec![],
        },
    )?;
    let white = program.resolve(HashMap::from([("page".into(), gray(255))]))?;
    assert_eq!(white.state(), "ready");
    assert_eq!(
        white
            .paint(ink.clone())?
            .ok_or("missing verified paint")?
            .opacity,
        1.0
    );
    let black = program.resolve(HashMap::from([("page".into(), gray(0))]))?;
    assert_ne!(black.state(), "ready");
    assert!(black.paint(ink)?.is_none());
    Ok(())
}

struct InkRenderer {
    ink: Arc<ColorUse>,
    fade: Arc<ColorOpacity>,
    invalid: bool,
}

struct EditingRenderer {
    ink: Box<InkRenderer>,
    program: Arc<ColorProgram>,
    surfaces: HashMap<String, ProgramRgb8>,
    changed: std::sync::atomic::AtomicBool,
}

impl ColorMaterialRenderer for EditingRenderer {
    fn draw(
        &self,
        input: Arc<ColorMaterialRenderInput>,
        reference: bool,
        byte: u8,
    ) -> Result<MaterialRasterImage, LabColorsError> {
        if !self
            .changed
            .swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            self.program.resolve_anchors(
                self.surfaces.clone(),
                HashMap::from([("ink".into(), gray(32))]),
                None,
                None,
            )?;
        }
        self.ink.draw(input, reference, byte)
    }
}

struct Stopped;

impl ColorMaterialRenderer for Stopped {
    fn draw(
        &self,
        _: Arc<ColorMaterialRenderInput>,
        _: bool,
        _: u8,
    ) -> Result<MaterialRasterImage, LabColorsError> {
        Err(LabColorsError::Refused {
            code: "renderer_stopped".into(),
            operation: "draw".into(),
        })
    }
}

#[test]
fn unusable_authored_reference_returns_the_ready_ordinary_frame_without_drawing()
-> Result<(), Box<dyn std::error::Error>> {
    let c = colors(Some(HashMap::from([("paper".into(), gray(230))])));
    let fade = declare_color_opacity(c.clone(), "phase".into(), 0.)?;
    let coat = apply_color_with_opacity(
        c.clone().fixed("coat".into(), gray(0))?,
        c.clone().surface("paper".into())?,
        fade.clone(),
        None,
        None,
    )?;
    let ink = c.clone().fixed("ink".into(), gray(255))?.on(
        coat.surface(),
        1.,
        Some(Wcag22Criterion::Sc143TextDefault),
        None,
    )?;
    let p = compile_material_colors(
        c,
        vec![ink.clone()],
        ColorMaterialField {
            coordinate: "phase".into(),
            direct: vec![fade],
            complement: vec![],
        },
    )?;
    let r = p.compare_material_raster(
        HashMap::from([("paper".into(), gray(0))]),
        Box::new(Stopped),
        None,
        None,
        true,
    )?;
    assert_eq!(
        (r.action.as_str(), r.field_relation.as_str()),
        ("reference-unavailable", "unavailable")
    );
    assert_eq!(
        r.frame.paint(ink)?.ok_or("missing ordinary ink")?.rgb,
        gray(255)
    );
    assert_eq!(
        r.reference_frame.ok_or("no reference diagnostic")?.state(),
        "unsatisfied"
    );
    assert_eq!(
        r.rendering
            .ok_or("missing ordinary rendering")?
            .sample(119)
            .paint(coat)?
            .opacity,
        119. / 255.
    );
    Ok(())
}

struct Hidden {
    film: Arc<ColorUse>,
    stain: Arc<ColorUse>,
    choice: Arc<ColorOpacity>,
}

impl ColorMaterialRenderer for Hidden {
    fn draw(
        &self,
        input: Arc<ColorMaterialRenderInput>,
        reference: bool,
        byte: u8,
    ) -> Result<MaterialRasterImage, LabColorsError> {
        let film = input.paint(self.film.clone())?;
        let stain = input.paint(self.stain.clone())?;
        assert_eq!(film.rgb, gray(32));
        assert_eq!(film.opacity, f64::from(byte) / 255.);
        assert_eq!(stain.opacity, input.opacity(self.choice.clone())?);
        let paper = 255. * (1. - film.opacity) + 32. * film.opacity;
        let coverage = if reference { 1. } else { 0.5 };
        let shade = (paper * (1. - stain.opacity * coverage)).round() as u8;
        Ok(MaterialRasterImage {
            width: 1,
            height: 1,
            rgba: vec![shade, shade, shade, 255],
        })
    }
}

#[test]
fn identical_scalar_exports_do_not_merge_distinct_hidden_layers()
-> Result<(), Box<dyn std::error::Error>> {
    let surfaces = HashMap::from([("paper".to_owned(), gray(255))]);
    let c = colors(Some(surfaces.clone()));
    let fade = declare_color_opacity(c.clone(), "fade".into(), 0.)?;
    let film = apply_color_with_opacity(
        c.clone().fixed("film".into(), gray(64))?,
        c.clone().surface("paper".into())?,
        fade.clone(),
        None,
        None,
    )?;
    let choice = select_color_opacity(
        c.clone(),
        ColorOpacityDomain::Values {
            preferred: 0.5,
            alternatives: vec![1.],
        },
    )?;
    let stain = apply_color_with_opacity(
        c.clone().fixed("stain".into(), gray(0))?,
        film.surface(),
        choice.clone(),
        None,
        None,
    )?;
    let label = c
        .clone()
        .fixed("label".into(), gray(9))?
        .on(stain.surface(), 1., None, None)?;
    let p = compile_material_colors(
        c,
        vec![label.clone()],
        ColorMaterialField {
            coordinate: "phase".into(),
            direct: vec![fade],
            complement: vec![],
        },
    )?;
    p.resolve_anchors(
        surfaces.clone(),
        HashMap::from([("film".into(), gray(32))]),
        None,
        None,
    )?;
    let r = p.compare_material_raster(
        surfaces,
        Box::new(Hidden {
            film: film.clone(),
            stain: stain.clone(),
            choice: choice.clone(),
        }),
        None,
        None,
        true,
    )?;
    assert_eq!(
        (r.action.as_str(), r.field_relation.as_str()),
        ("restored", "not-dirtier")
    );
    assert_eq!(
        r.frame.paint(label)?.ok_or("missing ordinary export")?.rgb,
        gray(9)
    );
    drop(p);
    let sample = r.rendering.ok_or("missing restored rendering")?.sample(37);
    assert_eq!(
        sample.paint(film)?,
        ColorPaint {
            rgb: gray(32),
            opacity: 37. / 255.
        }
    );
    assert_eq!(sample.paint(stain)?.opacity, 1.);
    assert_eq!(sample.opacity(choice)?, 1.);
    Ok(())
}

struct Panel {
    mark: Arc<ColorUse>,
    coat: Arc<ColorUse>,
    incoming: Arc<ColorOpacity>,
    outgoing: Arc<ColorOpacity>,
    before: Arc<ColorUse>,
    after: Arc<ColorUse>,
    choice: Arc<ColorOpacity>,
}

fn rgb([red, green, blue]: [u8; 3]) -> ProgramRgb8 {
    ProgramRgb8 { red, green, blue }
}

impl ColorMaterialRenderer for Panel {
    fn draw(
        &self,
        input: Arc<ColorMaterialRenderInput>,
        _: bool,
        byte: u8,
    ) -> Result<MaterialRasterImage, LabColorsError> {
        let coat = input.paint(self.coat.clone())?;
        let mark = input.paint(self.mark.clone())?;
        let incoming = input.opacity(self.incoming.clone())?;
        let outgoing = input.opacity(self.outgoing.clone())?;
        let before = input.paint(self.before.clone())?;
        let after = input.paint(self.after.clone())?;
        assert_eq!((before.opacity, after.opacity), (outgoing, incoming));
        assert_eq!(input.opacity(self.choice.clone())?, coat.opacity);
        let pixels = match input.surface("base".into()) {
            Some(base) => [base; 2],
            None => {
                let gradient = input
                    .gradient("base".into())
                    .expect("the independent gradient is registered");
                [gradient.stops[0].color, gradient.stops[1].color]
            }
        };
        let over = |base: ProgramRgb8, ink: ProgramRgb8, alpha: f64| {
            let ch = |a, b| (f64::from(a) * (1.0 - alpha) + f64::from(b) * alpha).round() as u8;
            rgb([
                ch(base.red, ink.red),
                ch(base.green, ink.green),
                ch(base.blue, ink.blue),
            ])
        };
        let mut rgba = Vec::new();
        for (i, base) in pixels.into_iter().enumerate() {
            let under = over(base, coat.rgb, coat.opacity);
            let photo = over(
                over(under, before.rgb, before.opacity),
                after.rgb,
                after.opacity,
            );
            let pixel = if i == 1 && byte != 0 && byte != 255 {
                over(photo, mark.rgb, mark.opacity)
            } else {
                photo
            };
            rgba.extend_from_slice(&[pixel.red, pixel.green, pixel.blue, 255]);
        }
        Ok(MaterialRasterImage {
            width: 2,
            height: 1,
            rgba,
        })
    }
}

#[test]
fn shared_physical_coat_and_dependent_pigment_restore_together()
-> Result<(), Box<dyn std::error::Error>> {
    let initial = rgb([158, 172, 196]);
    let c = colors(Some(HashMap::from([("base".into(), initial)])));
    let base = c.clone().surface("base".into())?;
    let choose = select_color_opacity(
        c.clone(),
        ColorOpacityDomain::Values {
            preferred: 0.5,
            alternatives: vec![1.0],
        },
    )?;
    let coat = apply_color_with_opacity(
        c.clone().fixed("coat".into(), initial)?,
        base.clone(),
        choose.clone(),
        None,
        None,
    )?;
    let repeat = reapply_color(c.clone(), coat.clone(), base, None, None)?;
    let marker = c.clone().role("marker".into(), gray(56), true)?.on(
        coat.surface(),
        1.0,
        Some(Wcag22Criterion::Sc143TextDefault),
        None,
    )?;
    let outgoing = declare_color_opacity(c.clone(), "out".into(), 1.0)?;
    let incoming = declare_color_opacity(c.clone(), "in".into(), 0.0)?;
    let before = apply_color_with_opacity(
        c.clone()
            .fixed("placeholder".into(), rgb([241, 245, 249]))?,
        coat.surface(),
        outgoing.clone(),
        None,
        None,
    )?;
    let after = apply_color_with_opacity(
        c.clone().fixed("photo".into(), rgb([170, 162, 235]))?,
        before.surface(),
        incoming.clone(),
        None,
        None,
    )?;
    let mark = reapply_color(c.clone(), marker, after.surface(), None, None)?;
    c.order_by_lightness(vec![mark.clone(), after.clone()], false)?;
    c.separate(mark.clone(), after.clone(), 0.12, 2.0)?;
    let p = compile_material_colors(
        c,
        vec![repeat.clone(), mark.clone()],
        ColorMaterialField {
            coordinate: "phase".into(),
            direct: vec![incoming.clone()],
            complement: vec![outgoing.clone()],
        },
    )?;
    let ground = rgb([70, 66, 91]);
    for gradient in [false, true] {
        let (surfaces, gradients) = if gradient {
            (
                HashMap::new(),
                Some(HashMap::from([(
                    "base".into(),
                    ColorGradient {
                        coordinate: Some("x".into()),
                        stops: vec![
                            ProgramGradientStop {
                                at: 0.0,
                                color: ground,
                            },
                            ProgramGradientStop {
                                at: 1.0,
                                color: rgb([71, 67, 91]),
                            },
                        ],
                    },
                )])),
            )
        } else {
            (HashMap::from([("base".into(), ground)]), None)
        };
        let renderer = Panel {
            mark: mark.clone(),
            coat: repeat.clone(),
            incoming: incoming.clone(),
            outgoing: outgoing.clone(),
            choice: choose.clone(),
            before: before.clone(),
            after: after.clone(),
        };
        let result =
            p.compare_material_raster(surfaces, Box::new(renderer), gradients, None, true)?;
        assert_eq!(
            (result.action.as_str(), result.field_relation.as_str()),
            ("restored", "not-dirtier")
        );
        assert_eq!(
            result
                .frame
                .paint(repeat.clone())?
                .ok_or("missing verified paint")?
                .opacity,
            1.0
        );
        assert_eq!(
            result
                .frame
                .paint(mark.clone())?
                .ok_or("missing verified paint")?
                .rgb,
            gray(56)
        );
    }
    Ok(())
}

impl ColorMaterialRenderer for InkRenderer {
    fn draw(
        &self,
        input: Arc<ColorMaterialRenderInput>,
        reference: bool,
        byte: u8,
    ) -> Result<MaterialRasterImage, LabColorsError> {
        let ink = input.paint(self.ink.clone())?;
        let layer = input.opacity(self.fade.clone())?;
        let base = f64::from(
            input
                .surface("page".into())
                .expect("page is registered")
                .red,
        );
        let paper = base * (1.0 - layer) + 255.0 * layer;
        let coverage = if reference { 1.0 } else { 0.5 };
        let alpha = ink.opacity * coverage;
        let channel = (f64::from(ink.rgb.red) * alpha + paper * (1.0 - alpha)).round() as u8;
        let alpha_byte = if self.invalid && byte == 201 {
            128
        } else {
            255
        };
        Ok(MaterialRasterImage {
            width: 2,
            height: 1,
            rgba: vec![channel, channel, channel, alpha_byte, byte, 0, 0, 255],
        })
    }
}

#[test]
fn one_authored_nested_material_restores_point_and_independent_gradient_after_anchor_change()
-> Result<(), Box<dyn std::error::Error>> {
    let surfaces = HashMap::from([("page".into(), gray(128)), ("side".into(), gray(10))]);
    let system = colors(Some(surfaces.clone()));
    let fade = declare_color_opacity(system.clone(), "fade".into(), 0.0)?;
    let film = apply_color_with_opacity(
        system.clone().fixed("film".into(), gray(255))?,
        system.clone().surface("page".into())?,
        fade.clone(),
        None,
        None,
    )?;
    let material = select_color_opacity(
        system.clone(),
        ColorOpacityDomain::Values {
            preferred: 0.5,
            alternatives: vec![1.0],
        },
    )?;
    let ink = apply_color_with_opacity(
        system.clone().fixed("ink".into(), gray(0))?,
        film.surface(),
        material,
        None,
        None,
    )?;
    let side = system.clone().fixed("neighbor".into(), gray(240))?.on(
        system.clone().surface("side".into())?,
        1.0,
        None,
        None,
    )?;
    let program = compile_material_colors(
        system,
        vec![ink.clone(), side],
        ColorMaterialField {
            coordinate: "phase".into(),
            direct: vec![fade.clone()],
            complement: vec![],
        },
    )?;
    let renderer = |invalid| {
        Box::new(InkRenderer {
            ink: ink.clone(),
            fade: fade.clone(),
            invalid,
        })
    };
    let point =
        program.compare_material_raster(surfaces.clone(), renderer(false), None, None, true)?;
    assert_eq!(
        (point.action.as_str(), point.field_relation.as_str()),
        ("restored", "not-dirtier")
    );
    assert_eq!(
        point
            .frame
            .paint(ink.clone())?
            .ok_or("missing verified paint")?
            .opacity,
        1.0
    );
    let changed = program.resolve_anchors(
        surfaces.clone(),
        HashMap::from([("ink".into(), gray(16))]),
        None,
        None,
    )?;
    assert_eq!(changed.snapshot().revision(), 1);
    let gradients = HashMap::from([(
        "side".into(),
        ColorGradient {
            coordinate: Some("x".into()),
            stops: vec![
                ProgramGradientStop {
                    at: 0.0,
                    color: gray(10),
                },
                ProgramGradientStop {
                    at: 1.0,
                    color: gray(15),
                },
            ],
        },
    )]);
    let field = program.compare_material_raster(
        HashMap::from([("page".into(), gray(128))]),
        renderer(false),
        Some(gradients),
        None,
        true,
    )?;
    assert_eq!(
        (field.action.as_str(), field.frame.state().as_str()),
        ("restored", "modeled")
    );
    let paint = field
        .frame
        .paint(ink.clone())?
        .ok_or("missing verified paint")?;
    assert_eq!((paint.rgb, paint.opacity), (gray(16), 1.0));
    let invalid =
        program.compare_material_raster(surfaces.clone(), renderer(true), None, None, true)?;
    assert_eq!(
        (invalid.action.as_str(), invalid.field_relation.as_str()),
        ("incomparable-bitmap", "unavailable")
    );
    let edited = program.compare_material_raster(
        surfaces.clone(),
        Box::new(EditingRenderer {
            ink: renderer(false),
            program: program.clone(),
            surfaces: surfaces.clone(),
            changed: false.into(),
        }),
        None,
        None,
        true,
    )?;
    assert_eq!(
        (edited.action.as_str(), edited.field_relation.as_str()),
        ("restored", "not-dirtier")
    );
    let verified = edited
        .frame
        .paint(ink.clone())?
        .ok_or("missing verified paint")?;
    assert_eq!((verified.rgb, verified.opacity), (gray(16), 1.0));
    assert!(
        matches!(program.compare_material_raster(surfaces.clone(), Box::new(Stopped), None, None, true),
        Err(LabColorsError::Refused { code, .. }) if code == "renderer_stopped")
    );
    let after = program.resolve(surfaces)?;
    assert_eq!(after.snapshot().revision(), 3);
    let paint = after.paint(ink)?.ok_or("missing verified paint")?;
    assert_eq!((paint.rgb, paint.opacity), (gray(32), 0.5));
    Ok(())
}
