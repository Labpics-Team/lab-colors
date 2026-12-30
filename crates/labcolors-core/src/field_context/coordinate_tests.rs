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
fn invalid_coordinate_sources_are_rejected() {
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

// Use independent integer global time in eighths. For each native segment solve
// 2 * value == 2k+1 directly; then evaluate the original lines at every
// event and arithmetic midpoint, including the public certificate's addresses.
#[test]
fn unequal_grids_match_the_exact_original_lines_and_replay_every_joint_color() {
    let grids: [&[i64]; 3] = [&[0, 8], &[0, 2, 5, 8], &[0, 3, 5, 8]];
    let colors: [&[[u8; 3]]; 3] = [
        &[[0, 4, 3], [3, 0, 1]],
        &[[2, 0, 1], [0, 2, 1], [3, 0, 4], [0, 2, 1]],
        &[[4, 0, 3], [1, 3, 0], [1, 3, 0], [4, 0, 3]],
    ];
    let mut cuts: Vec<Fraction> = vec![];
    for (grid, colors) in grids.iter().zip(colors) {
        for (times, pair) in grid.windows(2).zip(colors.windows(2)) {
            let (t, next) = (times[0], times[1]);
            cuts.push((t, 1));
            cuts.push((next, 1));
            for channel in 0..3 {
                let a = i64::from(pair[0][channel]);
                let b = i64::from(pair[1][channel]);
                for k in a.min(b)..a.max(b) {
                    let d = 2 * (b - a);
                    let n = t * d + (next - t) * (2 * k + 1 - 2 * a);
                    cuts.push((n * d.signum(), d.abs()));
                }
            }
        }
    }
    let compare = |(a, b): &Fraction, (c, d): &Fraction| (a * d).cmp(&(c * b));
    cuts.sort_by(compare);
    cuts.dedup_by(|left, right| compare(left, right).is_eq());
    let midpoint = |(a, b): Fraction, (c, d): Fraction| (a * d + c * b, 2 * b * d);
    let evaluate = |(n, d): Fraction| -> Vec<[u8; 3]> {
        grids
            .iter()
            .zip(colors)
            .map(|(grid, colors)| {
                let s = grid[1..].partition_point(|&x| x * d < n);
                let w = (grid[s + 1] - grid[s]) * d;
                let u = n - grid[s] * d;
                std::array::from_fn(|c| {
                    let value = i64::from(colors[s][c]) * (w - u) + i64::from(colors[s + 1][c]) * u;
                    ((2 * value + w) / (2 * w)) as u8
                })
            })
            .collect()
    };
    let expected: BTreeSet<_> = cuts
        .iter()
        .copied()
        .chain(cuts.windows(2).map(|pair| midpoint(pair[0], pair[1])))
        .map(evaluate)
        .collect();
    let positions: Vec<_> = grids
        .iter()
        .flat_map(|grid| grid.iter().map(|&n| n as f64 / 8.0))
        .collect();
    let rgb: Vec<_> = colors
        .iter()
        .flat_map(|rows| rows.iter().flatten().copied())
        .collect();
    let source = ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
        &[0; 9],
        &[0, 1, 2],
        &[0, 0, 0],
        &[0, 2, 6, 10],
        &positions,
        &rgb,
    )
    .expect("one axis with three original grids");
    let mut domain = DeclaredFieldV1::empty();
    domain
        .materialize(&source, &mut FieldPartitionScratch::default())
        .expect("all grids are admitted");
    let fields: Vec<_> = domain.view().fields().collect();
    let regions = fields[0].shared_regions();
    assert!(fields[1].shared_regions().is_empty() && fields[2].shared_regions().is_empty());
    assert_eq!(regions.len(), expected.len());
    assert_eq!(fields[0].cell_count(), 2 * cuts.len() - 1);
    let address = |event: ProgramGradientEventV1| {
        let grid = grids[event.input_index];
        let t = grid[event.segment_index];
        let next = grid[event.segment_index + 1];
        let d = i64::from(event.denominator);
        (t * d + (next - t) * i64::from(event.numerator), d)
    };
    let mut found = BTreeSet::new();
    for (i, region) in regions.iter().enumerate() {
        let at = match *region {
            ProgramGradientRegionV1::At(event) => address(event),
            ProgramGradientRegionV1::Between { lower, upper } => {
                let a = address(lower);
                let b = address(upper);
                assert!(compare(&a, &b).is_lt());
                assert!(
                    cuts.iter()
                        .all(|p| !compare(&a, p).is_lt() || !compare(p, &b).is_lt())
                );
                midpoint(a, b)
            }
        };
        let row: Vec<_> = fields
            .iter()
            .map(|field| field.witness(i).expect("aligned case").local.nominal())
            .collect();
        assert_eq!(row, evaluate(at));
        assert!(found.insert(row));
    }
    assert_eq!(found, expected);
}

#[test]
fn constant_members_keep_their_shared_stop_boundaries_and_one_color_tuple() {
    let colors = [[12; 12], [34; 12]].concat();
    let source = ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
        &[0; 6],
        &[0, 1],
        &[0, 0],
        &[0, 4, 8],
        &[0.0, 0.25, 0.5, 1.0, 0.0, 0.5, 0.75, 1.0],
        &colors,
    )
    .expect("two distinct grids with one shared interior stop");
    let mut domain = DeclaredFieldV1::empty();
    domain
        .materialize(&source, &mut FieldPartitionScratch::default())
        .expect("constant gradients");
    assert_eq!(domain.physical_case_count(), 1);
    assert!(domain.view().fields().all(|field| field.cell_count() == 9));
}

#[test]
fn distinct_grids_keep_a_shared_crossing_below_the_first_positive_binary64() {
    let min = f64::from_bits(1);
    let positions = [0.0, min, 1.0, 0.0, min, 0.5, 1.0];
    let rgb = [[0; 3], [1; 3], [1; 3], [1; 3], [0; 3], [0; 3], [0; 3]].concat();
    let source = ProgramDeclaredFieldV1::from_coordinate_gradients_rgb8(
        &[0; 6],
        &[0, 1],
        &[0, 0],
        &[0, 3, 7],
        &positions,
        &rgb,
    )
    .expect("opposite transitions in the first subnormal interval");
    let mut domain = DeclaredFieldV1::empty();
    domain
        .materialize(&source, &mut FieldPartitionScratch::default())
        .expect("subnormal stops");
    let fields: Vec<_> = domain.view().fields().collect();
    assert_eq!(fields[0].shared_regions().len(), 3);
    assert_eq!(
        fields[0].shared_regions()[1],
        ProgramGradientRegionV1::At(ProgramGradientEventV1 {
            input_index: 0,
            segment_index: 0,
            numerator: 1,
            denominator: 2,
        })
    );
    assert_eq!(fields[0].witness(1).expect("point").local.nominal(), [1; 3]);
    assert_eq!(fields[1].witness(1).expect("point").local.nominal(), [1; 3]);
}
