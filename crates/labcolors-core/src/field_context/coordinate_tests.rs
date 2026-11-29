use super::*;
use crate::program_wire::ProgramDeclaredFieldV1;
use std::collections::BTreeSet;

// Solve 2(a + t(b-a)) = 2k+1 independently in integer arithmetic. Inspect each
// boundary and each arithmetic midpoint, rounding by crossed byte thresholds.
type Fraction = (i64, i64);
fn oracle(start: &[[u8; 3]], end: &[[u8; 3]]) -> BTreeSet<Vec<[u8; 3]>> {
    let mut cuts: Vec<Fraction> = vec![(0, 1), (1, 1)];
    for (a, b) in start.iter().flatten().zip(end.iter().flatten()) {
        for level in 0..255 {
            let mut n = 2 * level + 1 - 2 * i64::from(*a);
            let mut d = 2 * (i64::from(*b) - i64::from(*a));
            if d < 0 {
                n = -n;
                d = -d;
            }
            if 0 < n && n < d {
                cuts.push((n, d));
            }
        }
    }
    cuts.sort_by(|(a, b), (c, d)| (a * d).cmp(&(c * b)));
    cuts.dedup_by(|(a, b), (c, d)| *a * *d == *b * *c);
    let midpoints = cuts.windows(2).map(|pair| {
        let [(a, b), (c, d)] = [pair[0], pair[1]];
        (a * d + c * b, 2 * b * d)
    });
    cuts.iter()
        .copied()
        .chain(midpoints)
        .map(|(n, d)| {
            start
                .iter()
                .zip(end)
                .map(|(a, b)| {
                    std::array::from_fn(|i| {
                        let value = i64::from(a[i]) * (d - n) + i64::from(b[i]) * n;
                        (0..255)
                            .take_while(|k| (2 * k + 1) * d <= 2 * value)
                            .count() as u8
                    })
                })
                .collect()
        })
        .collect()
}

#[test]
fn aligned_noncontiguous_fields_cover_joint_ties_each_half_open_interval_and_reversal() {
    let a = [[5, 3, 51], [7, 12, 115]];
    let b = [[8, 21, 117], [4, 7, 64]];
    let expected: BTreeSet<_> = oracle(&a, &b);
    let mut domain = DeclaredFieldV1::empty();
    let mut scratch = FieldPartitionScratch::default();
    for (start, end) in [(a, b), (b, a)] {
        // Field 1 follows an unrelated axis in between 0 and 2 in schema order.
        // The second segment retraces the first, so every nominal tuple repeats.
        let colors: Vec<_> = [
            start[0], end[0], start[0], [9; 3], [10; 3], start[1], end[1], start[1],
        ]
        .into_iter()
        .flatten()
        .collect();
        let source = ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
            &[0; 12],
            &[0, 1, 2],
            &[0, 1, 0],
            &[0, 3, 5, 8],
            &[0.0, 0.375, 1.0, 0.0, 1.0, 0.0, 0.375, 1.0],
            &colors,
        )
        .expect("two fields share their stop grid; input one is independent");
        domain
            .materialize(&source, &mut scratch)
            .expect("valid field");
        assert!(domain.matches(&source));
        let reports: Vec<_> = domain.view().fields().collect();
        assert_eq!(
            reports
                .iter()
                .map(|r| r.coordinate_input_index())
                .collect::<Vec<_>>(),
            [0, 1, 0]
        );
        assert_eq!(
            reports.iter().map(|r| r.case_offset()).collect::<Vec<_>>(),
            [0, expected.len(), 0]
        );
        assert_eq!(domain.physical_case_count(), expected.len() + 2);
        let mut actual = BTreeSet::new();
        for i in 0..expected.len() {
            let left = reports[0].witness(i).expect("left member");
            let right = reports[2].witness(i).expect("right member");
            assert_eq!(left.segment_index, right.segment_index);
            assert_eq!(left.local.representative(), right.local.representative());
            let (left, right) = (left.local.nominal(), right.local.nominal());
            let values = domain.values(i).expect("whole physical row");
            assert_eq!(values[0], ColorSignal::from_srgb8(Srgb8::new(left)));
            assert_eq!(values[1], ColorSignal::from_srgb8(Srgb8::new([9; 3])));
            assert_eq!(values[2], ColorSignal::from_srgb8(Srgb8::new(right)));
            assert_eq!(values[3], ColorSignal::from_srgb8(Srgb8::new([0; 3])));
            assert!(actual.insert(vec![left, right]));
        }
        assert_eq!(actual, expected);
        let independent = ProgramDeclaredFieldV1::from_independent_gradients_rgb8(
            &[0; 12],
            &[0, 1, 2],
            &[0, 3, 5, 8],
            &[0.0, 0.375, 1.0, 0.0, 1.0, 0.0, 0.375, 1.0],
            &colors,
        )
        .expect("same marginal descriptors on separate coordinates");
        assert!(!domain.matches(&independent));
    }
}

#[test]
fn opposite_one_byte_transitions_include_a_tuple_reachable_only_at_one_half() {
    let colors = [[0; 3], [1; 3], [1; 3], [0; 3]].concat();
    let source = ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
        &[0; 6],
        &[0, 1],
        &[0, 0],
        &[0, 2, 4],
        &[0.0, 1.0, 0.0, 1.0],
        &colors,
    )
    .expect("one shared affine segment");
    let mut domain = DeclaredFieldV1::empty();
    domain
        .materialize(&source, &mut FieldPartitionScratch::default())
        .expect("admitted");
    let reports: Vec<_> = domain.view().fields().collect();
    let rows: Vec<_> = (0..domain.physical_case_count())
        .map(|i| {
            reports
                .iter()
                .map(|r| r.witness(i).expect("aligned").local.nominal()[0])
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(rows, [[0, 1], [1, 1], [1, 0]]);
    let crossing = reports[0]
        .witness(1)
        .expect("isolated crossing")
        .local
        .representative();
    assert_eq!((crossing.numerator(), crossing.denominator()), (1, 2));
}

#[test]
fn mismatched_grids_and_invalid_coordinate_sources_are_rejected() {
    let source = ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
        &[0; 6],
        &[0, 1],
        &[0, 0],
        &[0, 3, 6],
        &[0.0, 0.25, 1.0, 0.0, 0.75, 1.0],
        &[0; 18],
    )
    .expect("two well-shaped continuous declarations");
    assert_eq!(
        DeclaredFieldV1::empty().materialize(&source, &mut FieldPartitionScratch::default()),
        Err(ObservationError::FieldCoordinatePartitionUnsupported)
    );
    assert!(
        ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
            &[0; 9],
            &[0, 1, 2],
            &[0, 0, 1],
            &[0, 2, 4, 6],
            &[0.0, 1.0, 0.0, 1.0, 0.0, 1.0],
            &[0; 18]
        )
        .is_err(),
        "the coordinate must name its first member directly"
    );
    for coordinates in [&[0][..], &[0, 2], &[1, 1], &[0, 3], &[0, 1, 1]] {
        assert!(
            ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
                &[0; 6],
                &[0, 1],
                coordinates,
                &[0, 2, 4],
                &[0.0, 1.0, 0.0, 1.0],
                &[0; 12],
            )
            .is_err()
        );
    }
}
