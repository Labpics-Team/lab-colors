use labcolors::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

type TestResult = Result<(), Box<dyn std::error::Error>>;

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
    assert!(c.compile(vec![foreign]).is_err());
    assert!(program.resolve(HashMap::new()).is_err());
    let capture = Arc::new(Mutex::new(None));
    assert!(!program.resolve_with(context(0, 255), Box::new(Reject(capture.clone())))?);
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
    Ok(())
}
