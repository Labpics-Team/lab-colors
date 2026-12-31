use super::tests::{compile_assignment, program, update};
use super::*;
use crate::color_intent::{AuthoredChroma, ColorIdentityDomainV1, IdentityOptionsV1};
use crate::lcs_occurrence::{
    AdaptingLuminanceCdM2, AppearanceContextSchemaReleaseId, BackgroundLuminanceRatio,
    IEC_SRGB_D65_XYZ_FRAME_V1, SurroundProfileId,
};
use crate::observation::{
    ObservationPayloadInput, ObservedScenarioSetInput, ScenarioId, ScenarioInput,
    SurfaceInputBinding,
};

const LOWER: [[u8; 3]; 2] = [[90, 110, 130], [115, 125, 135]];
const UPPER: [[u8; 3]; 2] = [[93, 113, 133], [118, 128, 138]];
const ANCHORS: [[u8; 3]; 2] = [[121, 132, 143], [121, 132, 143]];

const REQUIRED: [u8; 3] = [119, 126, 135];

fn color_target(index: usize) -> Result<Target, String> {
    let anchor = Srgb8::new(ANCHORS[index]);
    let mut declaration = ComputedTargetV1::color(
        anchor,
        2.0,
        ColorUseIntentV1 {
            identity: ColorIdentityDomainV1::new(
                anchor,
                false,
                IdentityOptionsV1 {
                    hue_deviation: Some(180.0),
                    chroma: Some(AuthoredChroma::Absolute([0.0, 1.0])),
                    lightness: None,
                },
            )
            .map_err(|error| format!("target {index} identity: {error:?}"))?,
            appearance: Some(OccurrenceId::new(5 + index as u32 * 10)),
            tone: None,
        },
    );
    // A test-sized domain checks complete search against enumeration. The
    // production color constructor deliberately leaves full RGB freedom.
    declaration.domain = SourceDomainV1::Cube {
        lower: LOWER[index],
        upper: UPPER[index],
    };
    declaration.preference = index as u64;
    Ok(Target::new(
        TargetId::new(10 + index as u32 * 10),
        TargetIntentV1::Computed(declaration),
    ))
}

fn context() -> Result<AppearanceContextId, String> {
    Ok(AppearanceContextId::from_inputs(
        AppearanceContextSchemaReleaseId::Ciecam16ViewingInputsV1,
        IEC_SRGB_D65_XYZ_FRAME_V1,
        AdaptingLuminanceCdM2::try_new(64.0)
            .map_err(|error| format!("adapting luminance: {error:?}"))?,
        BackgroundLuminanceRatio::try_new(0.2)
            .map_err(|error| format!("background luminance: {error:?}"))?,
        SurroundProfileId::AverageV1,
    ))
}

fn coupled(reverse: bool) -> Result<Program<CoreProgramEvaluatorsV1>, String> {
    let mut declaration = program(
        color_target(0)?,
        CoreProgramConstraintInvocationV1::ExactSrgb8(Srgb8::new(REQUIRED)),
        CoreProgramEvaluatorsV1,
    );
    declaration.targets.push(color_target(1)?);
    declaration.opacities = vec![OpacityInput::new(OpacityInputId::new(30), 0.5)];
    declaration.paints = vec![
        Paint::Solid {
            id: PaintId::new(3),
            target: TargetId::new(10),
        },
        Paint::Opacity {
            id: PaintId::new(40),
            source: PaintId::new(3),
            opacity: OpacityInputId::new(30),
        },
        Paint::Solid {
            id: PaintId::new(13),
            target: TargetId::new(20),
        },
        Paint::Opacity {
            id: PaintId::new(41),
            source: PaintId::new(13),
            opacity: OpacityInputId::new(30),
        },
    ];
    declaration.surfaces.push(Surface::FromOccurrence {
        id: SurfaceId::new(14),
        occurrence: OccurrenceId::new(5),
    });
    declaration.occurrences = vec![
        Occurrence::new(
            OccurrenceId::new(5),
            PaintId::new(40),
            SurfaceId::new(4),
            CompositionProfile::EncodedSrgb8SourceOverV1,
            context()?,
        ),
        Occurrence::new(
            OccurrenceId::new(15),
            PaintId::new(41),
            SurfaceId::new(14),
            CompositionProfile::EncodedSrgb8SourceOverV1,
            context()?,
        ),
    ];
    declaration.constraints = ConstraintSet::new(
        vec![ConstraintInvocation::visible_unary_hard(
            ConstraintId::new(6),
            OccurrenceId::new(15),
            CoreProgramConstraintInvocationV1::ExactSrgb8(Srgb8::new(REQUIRED)),
        )],
        vec![],
    );
    declaration.outputs = vec![
        OutputBinding::new(OutputSlotId::new(7), PaintId::new(40)),
        OutputBinding::new(OutputSlotId::new(17), PaintId::new(41)),
    ];
    if reverse {
        declaration.targets.reverse();
        declaration.paints.reverse();
        declaration.surfaces.reverse();
        declaration.occurrences.reverse();
        declaration.outputs.reverse();
    }
    Ok(declaration)
}

#[test]
fn contextual_search_preserves_a_raw_computed_domain_when_its_anchor_is_outside()
-> Result<(), String> {
    let mut declaration = coupled(false)?;
    declaration.targets[0] = tests::target(10, 150, 0, 3, 0);
    let TargetIntentV1::Computed(child) = &mut declaration.targets[1].intent else {
        panic!()
    };
    child.domain = SourceDomainV1::Cube {
        lower: ANCHORS[1],
        upper: ANCHORS[1],
    };
    declaration.constraints = ConstraintSet::new(vec![], vec![]);
    let owner =
        compile_assignment(declaration, 4096).map_err(|error| format!("compile: {error:?}"))?;
    let mut session = owner
        .instantiate(ObservationStreamId::new(8))
        .map_err(|error| format!("instantiate: {error:?}"))?;
    session
        .prepare_update(update(1, 255))
        .map_err(|error| format!("update: {error:?}"))?
        .commit();
    let result = session
        .state()
        .current_verified()
        .ok_or("the bounded contextual tuple must be ready")?
        .computed_for_test();
    assert_eq!(result.values[0], Srgb8::new([3; 3]));
    assert_eq!(result.values[1], Srgb8::new(ANCHORS[1]));
    assert_eq!(result.search.completion, CompletionV1::Complete);
    Ok(())
}
