//! Внешний Rust-потребитель тех же функций, которые экспортирует UniFFI.
use labcolors::*;
use std::sync::{Arc, Mutex, Weak};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn fixtures() -> serde_json::Value {
    serde_json::from_str(include_str!("../../../conformance/program-runtime-v1.json"))
        .expect("committed Program fixtures must be valid JSON")
}
fn wire(name: &str) -> Vec<u8> {
    let fixtures = fixtures();
    let hex = fixtures[name]
        .as_str()
        .expect("named wire fixture must be a hex string");
    wire_bytes(hex)
}
fn wire_bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0, "wire fixture must contain whole bytes");
    (0..hex.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&hex[i..i + 2], 16).expect("wire fixture must use hexadecimal bytes")
        })
        .collect()
}
fn code(error: LabColorsError) -> String {
    let LabColorsError::Refused { code, .. } = error;
    code
}
fn expect_error<T>(result: Result<T, LabColorsError>, expected: &str) {
    match result {
        Ok(_) => panic!("expected {expected}"),
        Err(error) => assert_eq!(code(error), expected),
    }
}

#[test]
fn historical_wire_keeps_its_fixed_source_and_finite_selection() -> TestResult {
    let sample = |runtime: &ProgramRuntime| {
        let frame = runtime.update_observed(1, vec![1], vec![255; 3], 1)?;
        assert_eq!(frame.state(), "ready");
        frame.output_rgb(0)
    };
    for (format, expected) in [("fixed", [20; 3]), ("adaptive", [0; 3])] {
        let runtime = compile_program_wire(wire(format), 1)?;
        let trial = runtime
            .composition_trial(Default::default())?
            .ok_or("missing trial")?;
        assert_eq!(sample(&trial)?, expected);
        let change = runtime.with_anchors(vec![21], vec![24, 35, 46]);
        if format == "fixed" {
            let edited = change?.ok_or("missing fixed edit")?;
            assert_eq!(sample(&edited)?, [24, 35, 46]);
        } else {
            expect_error(change, "program_update");
        }
        assert_eq!(sample(&runtime)?, expected);
    }
    Ok(())
}

#[test]
fn portable_history_and_owned_snapshots_survive_thread_migration() -> TestResult {
    fn send_sync<T: Send + Sync>() {}
    send_sync::<ProgramRuntime>();
    send_sync::<ProgramAttachment>();
    send_sync::<ProgramSnapshot>();
    let runtime = compile_program_wire(wire("adaptive"), 1)?;
    let first = runtime.update_observed(1, vec![1], vec![255; 3], 1)?;
    assert_eq!(first.state(), "ready");
    assert_eq!(first.snapshot_version(), 1);
    assert_eq!(first.revision(), 1);
    assert_eq!(first.reason(), None);
    assert_eq!(first.optimality(), None);
    assert_eq!(first.assessment_report()?, None);
    assert_eq!(first.diagnostics()?, None);
    assert_eq!(first.output_rgb(0)?, [0; 3]);
    let worker = runtime.clone();
    let second = std::thread::spawn(move || worker.update_observed(2, vec![1], vec![0; 3], 1))
        .join()
        .expect("migrated runtime must not panic")?;
    assert_eq!(second.output_rgb(0)?, [255; 3]);
    assert_eq!(first.output_rgb(0)?, [0; 3]);
    assert_eq!(first.output_slot(0)?, 91);
    assert_eq!(first.output_opacity(0)?, 1.0);
    let first_table = first.copy_output_table()?;
    assert_eq!(first_table, [91.0, 0.0, 0.0, 0.0, 1.0]);
    assert_eq!(
        second.copy_output_table()?,
        [91.0, 255.0, 255.0, 255.0, 1.0]
    );
    expect_error(first.output_rgb(1), "invalid_output_index");
    for row in fixtures()["history"]
        .as_array()
        .expect("history must be an array")
        .iter()
        .skip(2)
    {
        let revision = row["revision"]
            .as_u64()
            .expect("fixture revision must be UInt64");
        let snapshot = if let Some(reason) = row["unknownReason"].as_u64() {
            runtime.update_unknown(revision, u32::try_from(reason)?)?
        } else {
            let backgrounds = row["backgrounds"]
                .as_array()
                .expect("observed step must declare backgrounds");
            let ids = (1..=u32::try_from(backgrounds.len())?).collect();
            let mut bytes = Vec::new();
            for background in backgrounds {
                for channel in background
                    .as_array()
                    .expect("background fixture must contain RGB channels")
                {
                    bytes.push(u8::try_from(
                        channel.as_u64().expect("fixture channel must be unsigned"),
                    )?);
                }
            }
            runtime.update_observed(revision, ids, bytes, 1)?
        };
        assert_eq!(
            snapshot.state(),
            row["state"]
                .as_str()
                .expect("fixture state must be a string")
        );
        if let Some(rgb) = row.get("rgb") {
            let expected: [u8; 3] = serde_json::from_value(rgb.clone())?;
            assert_eq!(snapshot.output_rgb(0)?, expected);
        }
        let rgb = snapshot.output_rgb(0)?;
        assert_eq!(
            snapshot.copy_output_table()?,
            [
                91.0,
                f64::from(rgb[0]),
                f64::from(rgb[1]),
                f64::from(rgb[2]),
                1.0
            ]
        );
    }
    drop(runtime);
    assert_eq!(first.copy_output_table()?, first_table);
    drop(first);
    assert_eq!(first_table, [91.0, 0.0, 0.0, 0.0, 1.0]);
    Ok(())
}

fn expected_output_row(row: &serde_json::Value) -> [f64; 5] {
    let slot = u32::try_from(row["slot"].as_u64().expect("fixture slot is unsigned"))
        .expect("fixture slot fits u32");
    let [red, green, blue]: [u8; 3] =
        serde_json::from_value(row["rgb"].clone()).expect("fixture RGB is three bytes");
    [
        f64::from(slot),
        f64::from(red),
        f64::from(green),
        f64::from(blue),
        row["opacity"].as_f64().expect("fixture opacity is f64"),
    ]
}

struct AcceptOutput;
impl ProgramPointSinkHost for AcceptOutput {
    fn try_install(
        &self,
        _: ProgramPointSinkIntent,
    ) -> Result<bool, ProgramPointSinkCallbackError> {
        Ok(true)
    }
}

#[test]
fn output_tables_preserve_exact_fields_and_independent_native_ownership() -> TestResult {
    let fixtures = fixtures();
    let declaration = &fixtures["outputTable"];
    let rows = declaration["rows"].as_array().expect("output fixture rows");
    let runtime = compile_program_wire(
        wire_bytes(declaration["wire"].as_str().expect("multi-output wire")),
        1,
    )?;
    let waiting = runtime.update_unknown(1, 7)?;
    assert_eq!(waiting.state(), "waiting");
    assert!(waiting.copy_output_table()?.is_empty());
    let snapshot = runtime.update_observed(2, vec![1], vec![255; 3], 1)?;
    assert_eq!(snapshot.state(), "ready");
    let (table, events) = test_support::measured_allocator_events(|| snapshot.copy_output_table());
    let table = table?;
    assert_eq!(events.alloc, 1, "all outputs share one owned table buffer");
    assert_eq!(events.realloc, 0);
    assert_eq!(table.len(), rows.len() * 5);
    assert_eq!(snapshot.output_count(), rows.len() as u64);
    for (index, fields) in table.chunks_exact(5).enumerate() {
        let index = u32::try_from(index)?;
        let slot = snapshot.output_slot(index)?;
        let rgb = snapshot.output_rgb(index)?;
        assert_eq!(
            fields,
            [
                f64::from(slot),
                f64::from(rgb[0]),
                f64::from(rgb[1]),
                f64::from(rgb[2]),
                snapshot.output_opacity(index)?
            ]
        );
        let expected = rows
            .iter()
            .map(expected_output_row)
            .find(|row| row[0] == fields[0])
            .expect("table contains only declared slots");
        assert_eq!(fields, expected);
        assert_eq!(fields[4].to_bits(), expected[4].to_bits());
    }
    let mut changed = snapshot.copy_output_table()?;
    assert_ne!(changed.as_ptr(), table.as_ptr());
    changed.fill(-1.0);
    assert_eq!(snapshot.copy_output_table()?, table);
    drop(runtime);
    assert_eq!(snapshot.copy_output_table()?, table);
    drop(snapshot);
    assert!(table.iter().all(|value| value.is_finite()));

    for row in rows {
        let expected = expected_output_row(row);
        let slot = u32::try_from(row["slot"].as_u64().expect("fixture slot"))?;
        let attachment = attach_program_wire(
            wire_bytes(row["wire"].as_str().expect("single-output wire")),
            1,
            slot,
            501,
            71,
            61,
            Box::new(AcceptOutput),
        )?;
        let waiting = attachment.update_unknown(1, 7)?;
        assert_eq!(waiting.state(), "waiting");
        assert!(waiting.copy_output_table()?.is_empty());
        let snapshot = attachment.update_observed(2, vec![1], vec![255; 3], 1)?;
        let table = snapshot.copy_output_table()?;
        assert_eq!(table, expected);
        assert_eq!(table[0], f64::from(snapshot.output_slot(0)?));
        assert_eq!(
            &table[1..4],
            snapshot
                .output_rgb(0)?
                .into_iter()
                .map(f64::from)
                .collect::<Vec<_>>()
        );
        assert_eq!(table[4].to_bits(), snapshot.output_opacity(0)?.to_bits());
        let mut changed = snapshot.copy_output_table()?;
        assert_ne!(changed.as_ptr(), table.as_ptr());
        changed.fill(-1.0);
        assert_eq!(snapshot.copy_output_table()?, table);
        let stale = attachment.update_unknown(3, 8)?;
        assert_eq!(stale.state(), "stale");
        assert_eq!(stale.copy_output_table()?, table);
        attachment.dispose(true)?;
        drop(attachment);
        assert_eq!(snapshot.copy_output_table()?, table);
        drop(snapshot);
        assert_eq!(table, expected);
    }
    Ok(())
}

#[test]
fn attached_output_tables_preserve_ready_failed_stale_history() -> TestResult {
    let attachment =
        attach_program_wire(wire("adaptive"), 1, 91, 501, 71, 61, Box::new(AcceptOutput))?;
    let first = attachment.update_observed(1, vec![1], vec![255; 3], 1)?;
    let first_table = first.copy_output_table()?;
    assert_eq!(first_table, [91.0, 0.0, 0.0, 0.0, 1.0]);
    let second = attachment.update_observed(2, vec![1], vec![0; 3], 1)?;
    let second_table = second.copy_output_table()?;
    assert_eq!(second_table, [91.0, 255.0, 255.0, 255.0, 1.0]);
    let failed = attachment.update_observed(3, vec![1, 2], vec![0, 0, 0, 255, 255, 255], 1)?;
    assert_eq!(failed.state(), "failed");
    assert_eq!(failed.copy_output_table()?, second_table);
    let stale = attachment.update_unknown(4, 7)?;
    assert_eq!(stale.state(), "stale");
    assert_eq!(stale.copy_output_table()?, second_table);
    let recovered = attachment.update_observed(5, vec![1], vec![255; 3], 1)?;
    assert_eq!(recovered.state(), "ready");
    assert_eq!(recovered.copy_output_table()?, first_table);
    attachment.dispose(true)?;
    drop(attachment);
    assert_eq!(first.copy_output_table()?, first_table);
    assert_eq!(second.copy_output_table()?, second_table);
    drop((first, second, failed, stale, recovered));
    assert_eq!(first_table, [91.0, 0.0, 0.0, 0.0, 1.0]);
    assert_eq!(second_table, [91.0, 255.0, 255.0, 255.0, 1.0]);
    Ok(())
}

#[test]
fn malformed_conflicting_and_old_observations_do_not_consume_a_revision() -> TestResult {
    let runtime = compile_program_wire(wire("adaptive"), 1)?;
    let LabColorsError::Refused { code, operation } = runtime
        .update_observed(1, vec![1], vec![255; 2], 1)
        .err()
        .expect("incomplete RGB input must be refused");
    assert_eq!(
        (code.as_str(), operation.as_str()),
        ("program_update", "updateObserved"),
    );
    assert_eq!(
        runtime
            .update_observed(1, vec![1], vec![255; 3], 1)?
            .state(),
        "ready"
    );
    assert_eq!(
        runtime
            .update_observed(1, vec![1], vec![255; 3], 1)?
            .state(),
        "ready"
    );
    expect_error(
        runtime.update_observed(1, vec![1], vec![0; 3], 1),
        "program_update",
    );
    assert_eq!(
        runtime
            .update_observed(2, vec![1], vec![0; 3], 1)?
            .output_rgb(0)?,
        [255; 3]
    );
    expect_error(runtime.update_unknown(1, 7), "program_update");
    expect_error(compile_program_wire(vec![0; 80], 1), "program_wire");
    Ok(())
}

#[derive(Default)]
struct HostState {
    reject: bool,
    fail: bool,
    reenter: bool,
    sequence: u64,
    installed: Option<Vec<u8>>,
    calls: usize,
}
struct Host {
    state: Arc<Mutex<HostState>>,
    owner: Arc<Mutex<Weak<ProgramAttachment>>>,
}
impl ProgramPointSinkHost for Host {
    fn try_install(
        &self,
        intent: ProgramPointSinkIntent,
    ) -> Result<bool, ProgramPointSinkCallbackError> {
        let mut state = self
            .state
            .lock()
            .expect("test host lock must not be poisoned");
        state.calls += 1;
        if state.reenter {
            let owner = self
                .owner
                .lock()
                .expect("test owner lock must not be poisoned")
                .upgrade()
                .expect("test attachment must remain alive during callback");
            expect_error(owner.update_unknown(99, 7), "program_attachment_busy");
            expect_error(
                owner.update_observed(99, vec![1], vec![0; 2], 1),
                "program_attachment_busy",
            );
            expect_error(owner.materialization_authority(), "program_attachment_busy");
            expect_error(owner.dispose(false), "program_attachment_busy");
        }
        assert_eq!(intent.expected_sequence, state.sequence);
        if state.fail {
            return Err(ProgramPointSinkCallbackError::InvocationFailed);
        }
        if state.reject {
            return Ok(false);
        }
        if intent.operation != ProgramPointSinkOperation::ConfirmExact {
            assert_eq!(intent.desired_sequence, intent.expected_sequence + 1);
        }
        state.sequence = intent.desired_sequence;
        state.installed = intent.point.map(|point| point.source);
        Ok(true)
    }
}

#[test]
fn host_rejection_reentry_authority_and_dispose_preserve_one_committed_head() -> TestResult {
    let state = Arc::new(Mutex::new(HostState::default()));
    let owner = Arc::new(Mutex::new(Weak::new()));
    let attachment = attach_program_wire(
        wire("adaptive"),
        1,
        91,
        501,
        71,
        61,
        Box::new(Host {
            state: state.clone(),
            owner: owner.clone(),
        }),
    )?;
    *owner.lock().expect("test owner lock must not be poisoned") = Arc::downgrade(&attachment);
    let LabColorsError::Refused { code, operation } = attachment
        .update_observed(1, vec![1], vec![255; 2], 1)
        .err()
        .expect("incomplete RGB input must be refused before calling the host");
    assert_eq!(
        (code.as_str(), operation.as_str()),
        ("program_attachment_update", "attachmentUpdateObserved"),
    );
    assert_eq!(
        state
            .lock()
            .expect("test host lock must not be poisoned")
            .calls,
        0,
    );
    state
        .lock()
        .expect("test host lock must not be poisoned")
        .reenter = true;
    let first = attachment.update_observed(1, vec![1], vec![255; 3], 1)?;
    let render = first
        .render()
        .expect("ready attached snapshot must expose its installed render");
    let authority = attachment.materialization_authority()?;
    assert_eq!(authority.terminal_composite_rgb(), [0; 3]);
    assert_eq!(authority.renderer_provenance()?, "unverified");
    assert_eq!(render.sink_output(), 501);
    assert_eq!(render.content_identity(), authority.content_identity());
    assert_eq!(render.context_identity(), authority.context_identity());
    state
        .lock()
        .expect("test host lock must not be poisoned")
        .fail = true;
    expect_error(
        attachment.update_observed(2, vec![1], vec![0; 3], 1),
        "program_attachment_host_protocol",
    );
    assert_eq!(attachment.materialization_authority()?.revision(), 1);
    {
        let mut host = state.lock().expect("test host lock must not be poisoned");
        assert_eq!(host.installed, Some(vec![0; 3]));
        host.fail = false;
        host.reject = true;
    }
    expect_error(
        attachment.update_observed(2, vec![1], vec![0; 3], 1),
        "program_attachment_host_rejected",
    );
    assert_eq!(attachment.materialization_authority()?.revision(), 1);
    {
        let mut host = state.lock().expect("test host lock must not be poisoned");
        assert_eq!(host.installed, Some(vec![0; 3]));
        host.reject = false;
    }
    assert_eq!(
        attachment
            .update_observed(2, vec![1], vec![0; 3], 1)?
            .output_rgb(0)?,
        [255; 3]
    );
    expect_error(
        attachment.materialization_authority_for(
            render.revision(),
            render.content_identity(),
            render.binding_epoch(),
        ),
        "program_materialization_stale_revision",
    );
    assert_eq!(authority.terminal_composite_rgb(), [0; 3]);
    expect_error(
        attachment.dispose(false),
        "program_attachment_revoke_unconfirmed",
    );
    assert_eq!(attachment.materialization_authority()?.revision(), 2);
    state
        .lock()
        .expect("test host lock must not be poisoned")
        .installed = None;
    attachment.dispose(true)?;
    expect_error(
        attachment.update_unknown(3, 7),
        "program_attachment_already_disposed",
    );
    expect_error(
        attachment.dispose(true),
        "program_attachment_already_disposed",
    );
    assert!(
        state
            .lock()
            .expect("test host lock must not be poisoned")
            .calls
            >= 4
    );
    Ok(())
}

#[test]
fn metadata_is_projected_from_core_and_untrusted_envelopes_remain_untrusted() {
    let got = numerical_capability_manifest();
    let reference = labcolors_core::numerical_capability_manifest_v2();
    assert_eq!(got.schema_version, reference.schema_version);
    assert_eq!(got.checksum, reference.checksum.hex());
    assert_eq!(got.sites.len(), reference.sites.len());
    expect_error(
        decode_certificate_envelope(vec![0; 20]),
        "certificate_invalid_magic",
    );
}

// Один allocator-observer для Core и внешнего native consumer; в библиотеку он не входит.
#[path = "../../labcolors-core/src/test_support.rs"]
mod test_support;

#[test]
fn observed_native_call_has_no_per_scenario_allocations() -> TestResult {
    use test_support::{AllocatorEvents, measured_allocations, measured_allocator_events};
    // Положительный контроль: наблюдатель видит настоящий heap, а не только realloc.
    let (control, count) = measured_allocations(|| Vec::<u8>::with_capacity(64));
    assert_eq!(count, 1);
    drop(control);
    for rows in [1_u32, 8, 32] {
        let runtime = compile_program_wire(wire("adaptive"), 1)?;
        for revision in 1..=4 {
            runtime.update_observed(
                revision,
                (1..=rows).collect(),
                vec![255; rows as usize * 3],
                1,
            )?;
        }
        let mut snapshots = Vec::with_capacity(4);
        for revision in [5, 5, 6, 7] {
            let ids = (1..=rows).collect();
            let bytes = vec![255; rows as usize * 3];
            let (result, events) =
                measured_allocator_events(|| runtime.update_observed(revision, ids, bytes, 1));
            let snapshot = result?;
            // Один UniFFI Arc содержит output inline. Оба входных Vec освобождаются при возврате.
            assert_eq!(
                events,
                AllocatorEvents {
                    alloc: 1,
                    realloc: 0,
                    dealloc: 2
                },
                "rows={rows}"
            );
            assert_eq!(snapshot.output_rgb(0)?, [0; 3]);
            snapshots.push(snapshot);
        }
        let (result, events) = measured_allocator_events(|| {
            runtime.update_observed(8, (1..=rows).collect(), vec![255; rows as usize * 3], 1)
        });
        snapshots.push(result?);
        // Полная Rust-сторона, включая создание двух входов: 3, а не 1.
        assert_eq!(
            events,
            AllocatorEvents {
                alloc: 3,
                realloc: 0,
                dealloc: 2
            }
        );
        drop(runtime);
        for snapshot in snapshots {
            assert_eq!(snapshot.output_rgb(0)?, [0; 3]);
        }
    }
    Ok(())
}

#[test]
fn attachment_counts_its_owned_callback_rgb_separately_from_the_result() -> TestResult {
    struct Accept;
    impl ProgramPointSinkHost for Accept {
        fn try_install(
            &self,
            intent: ProgramPointSinkIntent,
        ) -> Result<bool, ProgramPointSinkCallbackError> {
            if let Some(point) = intent.point {
                assert_eq!(point.source.len(), 3);
            }
            Ok(true)
        }
    }
    let attachment = attach_program_wire(wire("adaptive"), 1, 91, 501, 71, 61, Box::new(Accept))?;
    for revision in 1..=6 {
        attachment.update_observed(
            revision,
            vec![1],
            vec![if revision % 2 == 0 { 0 } else { 255 }; 3],
            1,
        )?;
    }
    for revision in 7..=10 {
        let ids = vec![1];
        let rgb = vec![if revision % 2 == 0 { 0 } else { 255 }; 3];
        let (result, events) = test_support::measured_allocator_events(|| {
            attachment.update_observed(revision, ids, rgb, 1)
        });
        let snapshot = result?;
        // Arc snapshot и owned RGB команды; callback сам не выделяет память.
        assert_eq!(
            events,
            test_support::AllocatorEvents {
                alloc: 2,
                realloc: 0,
                dealloc: 3
            }
        );
        assert_eq!(
            snapshot.output_rgb(0)?,
            if revision % 2 == 0 { [255; 3] } else { [0; 3] }
        );
    }
    Ok(())
}
