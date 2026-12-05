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
        self.opacities.lock().unwrap().push(paint.opacity);
        let rgb = if paint.opacity == 0. {
            input.surface("paper".into()).unwrap()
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

fn program(
    pigment: ProgramRgb8,
    preferred: f64,
    label: bool,
) -> Result<(Arc<ColorProgram>, Arc<ColorUse>), LabColorsError> {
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
        coverage,
        None,
        None,
    )?;
    let mut outputs = vec![ink.clone()];
    if label {
        outputs.push(c.clone().fixed("label".into(), WHITE)?.on(
            ink.surface(),
            1.,
            Some(Wcag22Criterion::Sc143TextLargeScale),
            None,
        )?);
    }
    Ok((c.compile(outputs)?, ink))
}

#[test]
fn native_swatch_returns_the_drawn_image_and_its_admitted_frame() -> Result<(), LabColorsError> {
    for (pigment, backdrop, preferred, selected) in [(WHITE, BROWN, 0., 1.), (BROWN, WHITE, 1., 0.)]
    {
        let (program, ink) = program(pigment, preferred, false)?;
        let opacities = Arc::new(Mutex::new(Vec::new()));
        let renderer = |marked| {
            Box::new(Draw {
                program: program.clone(),
                ink: ink.clone(),
                opacities: opacities.clone(),
                marked,
            })
        };
        let scene = program.prefer_cleaner(context(backdrop), Scene, renderer(false))?;
        assert_eq!(scene.decision, "outside-model");
        assert!(scene.model.is_none());
        assert_eq!((scene.ordinary_rgb, scene.selected_rgb), (None, None));
        assert_eq!(scene.image.unwrap().rgba, [185, 122, 87, 255].repeat(2));
        assert_eq!(opacities.lock().unwrap().as_slice(), &[preferred]);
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
        assert_eq!(result.image.unwrap().rgba, vec![255; 8]);
        assert_eq!(result.frame.paint(ink.clone())?.unwrap().opacity, selected);
        let outside = program.prefer_cleaner(context(backdrop), IsolatedSwatch, renderer(true))?;
        assert_eq!(outside.decision, "outside-model");
        assert_eq!(outside.image.unwrap().rgba, [185, 122, 87, 255].repeat(2));
        assert_eq!(
            outside.frame.paint(ink.clone())?.unwrap().opacity,
            preferred
        );
        opacities.lock().unwrap().clear();
        let missing =
            program.prefer_cleaner(Default::default(), IsolatedSwatch, renderer(false))?;
        assert_eq!(missing.decision, "unavailable");
        assert!(missing.image.is_none());
        assert_eq!(missing.frame.missing_inputs(), vec!["paper"]);
        assert!(opacities.lock().unwrap().is_empty());
    }
    Ok(())
}

#[test]
fn native_swatch_draws_only_frames_that_keep_the_local_contrast() -> Result<(), LabColorsError> {
    let (program, ink) = program(WHITE, 0., true)?;
    let opacities = Arc::new(Mutex::new(Vec::new()));
    let result = program.prefer_cleaner(
        context(BROWN),
        IsolatedSwatch,
        Box::new(Draw {
            program: program.clone(),
            ink: ink.clone(),
            opacities: opacities.clone(),
            marked: false,
        }),
    )?;
    assert_eq!(result.decision, "no-alternative");
    assert_eq!(result.frame.paint(ink)?.unwrap().opacity, 0.);
    assert_eq!(result.selected_rgb, Some(BROWN));
    assert_eq!(opacities.lock().unwrap().as_slice(), &[0.]);
    Ok(())
}
