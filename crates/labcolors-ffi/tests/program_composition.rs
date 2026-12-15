use labcolors::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
struct Reader {
    runtime: Arc<ProgramRuntime>,
    reference: ColorPaint,
    ordinary: ColorPaint,
    proposal: Arc<Mutex<Option<ColorPaint>>>,
}

fn render(runtime: &ProgramRuntime) -> Result<ColorPaint, LabColorsError> {
    let frame = runtime.update_observed(1, vec![9], vec![0; 3], 1)?;
    assert_eq!(frame.state(), "ready");
    assert_eq!(frame.output_slot(0)?, 7);
    let channels = frame.output_rgb(0)?;
    Ok(ColorPaint {
        rgb: ProgramRgb8 {
            red: channels[0],
            green: channels[1],
            blue: channels[2],
        },
        opacity: frame.output_opacity(0)?,
    })
}

impl ProgramCompositionReader for Reader {
    fn read(
        &self,
        input: ProgramCompositionInput,
    ) -> Result<HashMap<u32, ColorPaint>, LabColorsError> {
        let paint = match input {
            ProgramCompositionInput::Reference => self.reference,
            ProgramCompositionInput::Ordinary => self.ordinary,
            ProgramCompositionInput::Proposal => self
                .proposal
                .lock()
                .expect("proposal lock")
                .expect("the preparer supplied a verified paint"),
        };
        Ok(HashMap::from([(5, paint)]))
    }
}

impl ProgramCompositionPreparer for Reader {
    fn prepare(
        &self,
        opacities: HashMap<u32, f64>,
        pigments: HashMap<u32, ProgramRgb8>,
    ) -> Result<ProgramCompositionPreparation, LabColorsError> {
        assert!(opacities.is_empty());
        assert_eq!(pigments, HashMap::from([(10, self.reference.rgb)]));
        // Reenter the originating runtime to fork its accepted graph with the same target ids.
        let trial = self
            .runtime
            .composition_trial(pigments)?
            .expect("room for a pigment");
        *self.proposal.lock().expect("proposal lock") = Some(render(&trial)?);
        Ok(ProgramCompositionPreparation::Ready)
    }
}

#[test]
fn native_consumer_replays_the_prepared_source_over_assignment() -> Result<(), LabColorsError> {
    let runtime = compile_color_program(
        include_bytes!("../../labcolors-core/tests/fixtures/visible-separation.lcpw").to_vec(),
        1,
    )?;
    let pigment = ProgramRgb8 {
        red: 40,
        green: 40,
        blue: 40,
    };
    let authored = runtime
        .composition_trial(HashMap::from([(10, pigment)]))?
        .expect("room for a pigment");
    let reader = Reader {
        ordinary: render(&runtime)?,
        reference: render(&authored)?,
        runtime: runtime.clone(),
        proposal: Default::default(),
    };
    assert_ne!(reader.reference, reader.ordinary);
    let run = |has_reference| {
        runtime.match_source_over(
            has_reference,
            true,
            HashMap::new(),
            Box::new(reader.clone()),
            ProgramCompositionRegistration {
                roots: vec![5],
                reference_surfaces: HashMap::from([(2, 51)]),
                current_surfaces: HashMap::from([(2, 51)]),
            },
            Box::new(reader.clone()),
        )
    };
    let result = run(true)?;
    assert_eq!(result.action, "restored");
    let chosen = result.selected.expect("ready trial");
    assert_eq!(chosen.input, ProgramCompositionInput::Proposal);
    assert_eq!(
        chosen.passes,
        vec![ProgramSourceOverPass {
            surface: Some(51),
            coats: vec![reader.reference]
        }]
    );

    let missing = run(false)?;
    assert_eq!(missing.action, "reference-unavailable");
    assert_eq!(
        missing.selected.expect("ordinary selection").input,
        ProgramCompositionInput::Ordinary
    );
    Ok(())
}

#[test]
fn native_color_program_matches_its_own_gradients_and_intermediate_material()
-> Result<(), LabColorsError> {
    let c = colors(None);
    let sheet = c.clone().surface("sheet".into())?;
    let white = ProgramRgb8 {
        red: 255,
        green: 255,
        blue: 255,
    };
    let pigment = c.clone().fixed("white".into(), white)?;
    let alpha = 1.0 / 1024.0;
    let selectable = select_color_opacity(
        c.clone(),
        ColorOpacityDomain::Values {
            preferred: alpha,
            alternatives: vec![0.],
        },
    )?;
    let glaze = apply_color_with_opacity(pigment, sheet, selectable, None, None)?;
    let exposed = declare_color_opacity(c.clone(), "exposed".into(), 0.)?;
    let finish =
        reapply_color_with_opacity(c.clone(), glaze.clone(), glaze.surface(), exposed, None)?;
    let program = c.compile(vec![finish.clone()])?;
    let context = |axis: &str, opacity: f64| ColorCompositionContext {
        surfaces: HashMap::new(),
        gradients: HashMap::from([(
            "sheet".into(),
            ColorGradient {
                coordinate: Some(axis.into()),
                stops: vec![
                    ProgramGradientStop {
                        at: 0.,
                        color: ProgramRgb8 {
                            red: 0,
                            green: 0,
                            blue: 0,
                        },
                    },
                    ProgramGradientStop {
                        at: 1.,
                        color: white,
                    },
                ],
            },
        )]),
        opacities: HashMap::from([("exposed".into(), opacity)]),
    };
    let source = context("clock", 0.);
    let current = context("clock", alpha);
    let normal = program.match_composition(current.clone(), current.clone())?;
    assert_eq!(
        normal.composition.expect("ordinary passes")[0].coats.len(),
        2
    );
    let restored = program.match_composition(source.clone(), current.clone())?;
    assert_eq!(restored.action, "restored");
    assert_eq!(
        restored.basis.as_deref(),
        Some("identical-composition-inputs")
    );
    assert_eq!(restored.field_relation, "unavailable");
    assert_eq!(restored.frame.state(), "modeled");
    let passes = restored.composition.expect("complete instructions");
    assert_eq!(passes.len(), 1);
    assert!(passes[0].application.same_as(finish));
    assert_eq!(
        passes[0].coats,
        vec![ColorPaint {
            rgb: white,
            opacity: alpha
        }]
    );
    match passes[0]
        .backdrop
        .as_ref()
        .expect("a visible registered surface")
    {
        ColorCompositionBackdrop::Gradient { input, gradient } => {
            assert_eq!(input, "sheet");
            assert!(gradient == &current.gradients["sheet"]);
        }
        _ => panic!("expected the whole gradient"),
    }
    let different = program.match_composition(source.clone(), context("independent", alpha))?;
    assert_eq!(different.action, "different-composition");
    assert!(different.basis.is_none());
    let missing = program.match_composition(Default::default(), current)?;
    assert_eq!(missing.action, "reference-unavailable");
    assert_eq!(
        missing.composition.expect("ordinary passes")[0].coats.len(),
        2
    );
    assert!(missing.reference_frame.is_some());
    Ok(())
}

#[test]
fn raw_authored_reference_restores_through_a_verified_independent_trial()
-> Result<(), LabColorsError> {
    use labcolors_core::program_wire as core;
    struct Paint(u32);
    impl ProgramRestorationPreparer for Paint {
        fn prepare(
            &self,
            runtime: Arc<ProgramRuntime>,
            opacities: HashMap<u32, f64>,
        ) -> Result<MaterialRasterPreparation, LabColorsError> {
            assert!(opacities.is_empty());
            let frame = runtime.update_observed(1, vec![9], vec![0; 3], 1)?;
            if frame.state() != "ready" {
                return Ok(MaterialRasterPreparation::NotReady);
            }
            let rgb = frame.output_rgb(0)?;
            assert_eq!(rgb, [self.0 as u8; 3]);
            assert_eq!(frame.output_opacity(0)?, 0.5);
            Ok(MaterialRasterPreparation::Ready { input: self.0 })
        }
    }
    impl ProgramFieldRenderer for Paint {
        fn draw(&self, input: u32) -> Result<MaterialRasterImage, LabColorsError> {
            let visible = (f64::from(input) * 0.5).round() as u8;
            Ok(MaterialRasterImage {
                width: 2,
                height: 1,
                rgba: vec![visible, visible, visible, 255, 1, 2, 3, 255],
            })
        }
    }
    impl ProgramFieldCompositionPreparer for Paint {
        fn prepare(
            &self,
            _: HashMap<u32, f64>,
            _: HashMap<u32, ProgramRgb8>,
            _: Option<ProgramVisibleColor>,
        ) -> Result<MaterialRasterPreparation, LabColorsError> {
            Ok(MaterialRasterPreparation::NotReady)
        }
    }
    let graph = core::AuthoredColorGraph {
        roles: vec![core::AuthoredColorRole {
            name: "ink".into(),
            anchor: labcolors_core::Srgb8::new([48; 3]),
            fixed: false,
            neutral: true,
        }],
        nodes: vec![
            core::AuthoredColorNode::Input {
                name: "ground".into(),
                reference: Some(labcolors_core::Srgb8::new([0; 3])),
            },
            core::AuthoredColorNode::Use {
                role: 0,
                backdrop: 0,
                opacity: 0.5,
                contrast: None,
                tone: None,
            },
        ],
        relations: vec![],
    };
    let mut options = core::AuthoredColorOptions::default();
    options
        .role_preferences
        .insert(0, core::ColorRolePreference::HueAndChroma);
    let encoded = graph
        .encode_with_options(&[1], true, &options)
        .expect("physical program");
    let target = encoded.anchor_targets[0].1;
    let bytes = encoded.composition.bytes;
    let runtime = compile_color_program(bytes, 1)?;
    let authored = runtime
        .composition_trial(HashMap::from([(
            target,
            ProgramRgb8 {
                red: 40,
                green: 40,
                blue: 40,
            },
        )]))?
        .expect("room for a pigment")
        .update_observed(1, vec![9], vec![0; 3], 1)?;
    let ordinary = runtime.update_observed(1, vec![9], vec![0; 3], 1)?;
    let ordinary_input = u32::from(ordinary.output_rgb(0)?[0]);
    assert_ne!(ordinary_input, 40);
    for same_view in [true, false] {
        let reference = runtime
            .clone()
            .capture_composition_reference(
                2,
                1,
                Paint(40).draw(40)?.rgba,
                authored.clone(),
                ordinary.clone(),
                HashMap::new(),
                same_view,
                Box::new(Paint(40)),
            )?
            .expect("registered complete field");
        let run = |owner: &ProgramRuntime| {
            owner.prefer_reference_composition(
                reference.clone(),
                ordinary_input,
                HashMap::new(),
                Box::new(Paint(40)),
                Box::new(Paint(40)),
                None,
            )
        };
        let selected = run(&runtime)?;
        assert_eq!(
            (selected.input, selected.decision.as_str()),
            (40, "restored")
        );
        assert_eq!(selected.image.rgba, [20, 20, 20, 255, 1, 2, 3, 255]);
        assert_eq!(
            reference.field_relation(selected.image),
            if same_view {
                "not-dirtier"
            } else {
                "unavailable"
            }
        );
        let rebranded = runtime
            .with_anchors(vec![target], vec![47; 3])?
            .expect("changed pigment");
        assert_eq!(run(&rebranded)?.input, ordinary_input);
    }
    let unresolved = runtime.update_unknown(2, 1)?;
    assert!(
        runtime
            .capture_composition_reference(
                2,
                1,
                Paint(40).draw(40)?.rgba,
                unresolved,
                ordinary,
                HashMap::new(),
                true,
                Box::new(Paint(40))
            )?
            .is_none()
    );
    Ok(())
}
