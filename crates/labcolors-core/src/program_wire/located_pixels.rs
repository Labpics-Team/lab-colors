//! Renderer-supplied visible pixels on one registered device grid.
use super::*;
use crate::observation::pixels::ProgramPixelInputV1;
use std::collections::{BTreeMap, HashSet};

use std::sync::Arc;
type Error = ProgramRuntimeErrorV1;

/// Immutable nonempty footprint on a particular renderer grid. A span includes
/// every covered pixel; byte masks treat any nonzero sample as covered.
#[derive(Clone)]
pub struct ProgramPixelAreaV1 {
    grid: Arc<ProgramPixelGridV1>,
    spans: Arc<Vec<std::ops::Range<u32>>>,
    axis: Option<Arc<ProgramPixelAxisV1>>,
}

impl ProgramPixelAreaV1 {
    pub fn grid(&self) -> &ProgramPixelGridV1 {
        &self.grid
    }

    pub(super) fn identity(&self) -> (usize, Option<usize>) {
        (
            Arc::as_ptr(&self.spans) as usize,
            self.axis.as_ref().map(|axis| Arc::as_ptr(axis) as usize),
        )
    }
    fn sample_count(&self) -> usize {
        self.spans.iter().map(|span| span.len()).sum()
    }
    /// Create an explicit correspondence in this footprint's declared order.
    pub fn correspondence(&self) -> Arc<ProgramPixelAxisV1> {
        Arc::new(ProgramPixelAxisV1 {
            grid: self.grid.clone(),
            count: self.sample_count(),
        })
    }
    pub fn on_axis(&self, axis: &Arc<ProgramPixelAxisV1>) -> Result<Self, Error> {
        if !Arc::ptr_eq(&self.grid, &axis.grid) || self.sample_count() != axis.count {
            return Err(Error::FieldCorrelationRequired);
        }
        Ok(Self {
            grid: self.grid.clone(),
            spans: self.spans.clone(),
            axis: Some(axis.clone()),
        })
    }
}

pub struct ProgramPixelAxisV1 {
    grid: Arc<ProgramPixelGridV1>,
    count: usize,
}

impl ProgramPixelGridV1 {
    /// Ordered signed device coordinates, packed x, y. Order is retained for correspondences.
    pub fn points(self: &Arc<Self>, xy: &[i32]) -> Result<ProgramPixelAreaV1, Error> {
        if xy.is_empty() || xy.len() % 2 != 0 || xy.len() / 2 > u32::MAX as usize {
            return Err(Error::Update);
        }
        let region = self.region();
        let mut spans = Vec::<std::ops::Range<u32>>::new();
        for point in xy.chunks_exact(2) {
            let x = u32::try_from(i64::from(point[0]) - i64::from(region.origin().x))
                .map_err(|_| Error::Update)?;
            let y = u32::try_from(i64::from(point[1]) - i64::from(region.origin().y))
                .map_err(|_| Error::Update)?;
            if x >= region.width() || y >= region.height() {
                return Err(Error::Update);
            }
            let at = y * region.width() + x;
            if let Some(last) = spans.last_mut().filter(|span| span.end == at) {
                last.end = at + 1;
            } else {
                spans.try_reserve(1).map_err(|_| Error::ResourceExhausted)?;
                spans.push(at..at + 1);
            }
        }
        Ok(ProgramPixelAreaV1 {
            grid: self.clone(),
            axis: None,
            spans: Arc::new(spans),
        })
    }

    pub fn rectangle(
        self: &Arc<Self>,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> Result<ProgramPixelAreaV1, Error> {
        let region = self.region();
        let left = u32::try_from(i64::from(x) - i64::from(region.origin().x))
            .map_err(|_| Error::Update)?;
        let top = u32::try_from(i64::from(y) - i64::from(region.origin().y))
            .map_err(|_| Error::Update)?;
        if width == 0
            || height == 0
            || left.checked_add(width).is_none_or(|n| n > region.width())
            || top.checked_add(height).is_none_or(|n| n > region.height())
        {
            return Err(Error::Update);
        }
        let mut spans = Vec::new();
        if width == region.width() {
            spans.push(top * width..(top + height) * width);
        } else {
            spans
                .try_reserve_exact(height as usize)
                .map_err(|_| Error::ResourceExhausted)?;
            for row in top..top + height {
                let start = row * region.width() + left;
                spans.push(start..start + width);
            }
        }
        Ok(ProgramPixelAreaV1 {
            grid: self.clone(),
            spans: Arc::new(spans),
            axis: None,
        })
    }

    pub fn mask(self: &Arc<Self>, bytes: &[u8]) -> Result<ProgramPixelAreaV1, Error> {
        if self.region().pixel_count() as usize != bytes.len() {
            return Err(Error::Update);
        }
        let mut spans = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == 0 {
                i += 1;
                continue;
            }
            let first = i;
            i += 1;
            while i < bytes.len() && bytes[i] != 0 {
                i += 1;
            }
            spans.try_reserve(1).map_err(|_| Error::ResourceExhausted)?;
            spans.push(first as u32..i as u32);
        }
        if spans.is_empty() {
            return Err(Error::Update);
        }
        Ok(ProgramPixelAreaV1 {
            grid: self.clone(),
            spans: Arc::new(spans),
            axis: None,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
struct SiteDomain {
    axis: usize,
    site: u32,
    first_pixels: Vec<u32>,
}
#[derive(Debug, PartialEq, Eq)]
struct SegmentAxis {
    axis: usize,
    stride: u32,
    count: u32,
    subset: Option<Vec<u32>>,
}
#[derive(Debug, PartialEq, Eq)]
struct Segment {
    start: u32,
    end: u32,
    axes: Vec<SegmentAxis>,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct LocatedPixels {
    occurrences: Arc<[(u32, u32)]>,
    region: ProgramObservedPixelRegionV1,
    sites: Vec<SiteDomain>,
    segments: Vec<Segment>,
    columns: Vec<Column>,
}
impl LocatedPixels {
    fn ordinal(&self, row: u32, site: usize) -> u32 {
        let segment = &self.segments[self.segments.partition_point(|segment| segment.end <= row)];
        let domain = &self.sites[site];
        let coordinate = if let Ok(i) = segment
            .axes
            .binary_search_by_key(&domain.axis, |entry| entry.axis)
        {
            let entry = &segment.axes[i];
            let local = (row - segment.start) / entry.stride % entry.count;
            entry
                .subset
                .as_ref()
                .map_or(local, |samples| samples[local as usize])
        } else {
            0
        };
        domain.first_pixels[coordinate as usize]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Column {
    Color { source: usize, site: usize },
    Coincidence { left: usize, right: usize },
}
impl Column {
    fn axes(self, sites: &[SiteDomain]) -> [usize; 2] {
        match self {
            Self::Color { site, .. } => [sites[site].axis; 2],
            Self::Coincidence { left, right } => [sites[left].axis, sites[right].axis],
        }
    }
    fn sample(self, inputs: &[ProgramPixelInputV1<'_>], ordinal: impl Fn(usize) -> u32) -> Srgb8 {
        match self {
            Self::Color { source, site } => inputs[source].at(ordinal(site)),
            Self::Coincidence { left, right } => {
                Srgb8::new([u8::from(ordinal(left) == ordinal(right)); 3])
            }
        }
    }
}
struct Cases<'a> {
    coverage: Arc<LocatedPixels>,
    inputs: &'a [ProgramPixelInputV1<'a>],
}
impl SchemaOrderedScenarioSourceV1 for Cases<'_> {
    fn scenario_count(&self) -> usize {
        self.coverage
            .segments
            .last()
            .map_or(0, |segment| segment.end as usize)
    }
    fn scenario_id(&self, row: usize) -> ScenarioId {
        ScenarioId::new(row as u32 + 1)
    }
    fn value_count(&self, _: usize) -> usize {
        self.coverage.columns.len()
    }
    fn value(&self, row: usize, column: usize) -> Srgb8 {
        let ordinal = |site| self.coverage.ordinal(row as u32, site);
        self.coverage.columns[column].sample(self.inputs, ordinal)
    }
}

fn sample_coverage(
    layout: &ProgramPlacementV1,
    grid: &ProgramPixelGridV1,
    inputs: &[ProgramPixelInputV1<'_>],
    areas: &[(u32, &ProgramPixelAreaV1)],
) -> Result<Arc<LocatedPixels>, Error> {
    if inputs.len() != layout.source_count {
        return Err(Error::Update);
    }
    if inputs
        .iter()
        .any(|&input| input.plane().is_some_and(|(g, _)| !std::ptr::eq(grid, g)))
    {
        return Err(Error::FieldCorrelationRequired);
    }
    let mut by_site = BTreeMap::<u32, Vec<usize>>::new();
    for binding in &layout.inputs {
        if let ProgramPlacementInputV1::Surface { source_index, site } = *binding {
            by_site.entry(site).or_default().push(source_index);
        }
    }
    let mut offered = BTreeMap::new();
    for &(site, area) in areas {
        if !std::ptr::eq(grid, &*area.grid) {
            return Err(Error::FieldCorrelationRequired);
        }
        if site == 0 || !by_site.contains_key(&site) || offered.insert(site, area).is_some() {
            return Err(Error::Update);
        }
    }
    let region = grid.region();
    let full = 0..region.pixel_count();
    let mut sites = Vec::with_capacity(by_site.len());
    let mut uses = Vec::with_capacity(by_site.len());
    let mut axes = BTreeMap::<usize, Vec<usize>>::new();
    let mut shared = BTreeMap::new();
    for (site, mut slots) in by_site {
        let index = sites.len();
        let (spans, shared_axis) = if site == 0 {
            (std::slice::from_ref(&full), None)
        } else {
            let area = offered.get(&site).ok_or(Error::Update)?;
            (
                area.spans.as_slice(),
                area.axis.as_ref().map(|axis| Arc::as_ptr(axis) as usize),
            )
        };
        let axis = shared_axis.map_or(index, |address| *shared.entry(address).or_insert(index));
        axes.entry(axis).or_default().push(index);
        slots.sort_unstable();
        slots.dedup();
        sites.push(SiteDomain {
            site,
            axis,
            first_pixels: Vec::new(),
        });
        uses.push((spans, slots));
    }
    let index = |site| {
        sites
            .binary_search_by_key(&site, |d| d.site)
            .map_err(|_| Error::InternalInvariant)
    };
    let mut columns = Vec::with_capacity(layout.inputs.len());
    // Within an ordered axis, a single bit distinguishes a shared pixel.
    // Across independent axes physical ordinals matter only when their
    // footprints may actually intersect.
    let mut paired = BTreeMap::<usize, Vec<(usize, usize)>>::new();
    let mut addressed = HashSet::new();
    for binding in &layout.inputs {
        columns.push(match *binding {
            ProgramPlacementInputV1::Surface { source_index, site } => Column::Color {
                source: source_index,
                site: index(site)?,
            },
            ProgramPlacementInputV1::SamePixel { left, right } => {
                let (left, right) = (index(left)?, index(right)?);
                let (a, b) = (sites[left].axis, sites[right].axis);
                let extent = |i: usize| {
                    uses[i].0.iter().fold((u32::MAX, 0u32), |(lo, hi), span| {
                        (lo.min(span.start), hi.max(span.end))
                    })
                };
                let (l, r) = (extent(left), extent(right));
                if l.0 < r.1 && r.0 < l.1 {
                    if a == b {
                        let members = &axes[&a];
                        let position = |i| {
                            members
                                .binary_search(&i)
                                .map_err(|_| Error::InternalInvariant)
                        };
                        paired
                            .entry(a)
                            .or_default()
                            .push((position(left)?, position(right)?));
                    } else {
                        addressed.extend([a, b]);
                    }
                }
                Column::Coincidence { left, right }
            }
        });
    }
    for (&axis, members) in &axes {
        let coincidences = paired.get(&axis).map(Vec::as_slice).unwrap_or(&[]);
        if addressed.contains(&axis) {
            for &i in members {
                let n = uses[i].0.iter().map(|span| span.len()).sum();
                sites[i]
                    .first_pixels
                    .try_reserve_exact(n)
                    .map_err(|_| Error::ResourceExhausted)?;
                sites[i]
                    .first_pixels
                    .extend(uses[i].0.iter().cloned().flatten());
            }
            continue;
        }
        if coincidences.is_empty()
            && members
                .iter()
                .all(|&i| uses[i].1.iter().all(|&slot| inputs[slot].plane().is_none()))
        {
            for &i in members {
                sites[i].first_pixels.push(uses[i].0[0].start);
            }
            continue;
        }
        if members.len() == 1 && uses[members[0]].1.len() == 1 {
            let i = members[0];
            let slot = uses[i].1[0];
            // One surface on one footprint is the common glyph/rectangle path.
            // Keep each distinct color inline; allocate no tuple per device pixel.
            let mut seen = HashSet::new();
            for ordinal in uses[i].0.iter().cloned().flatten() {
                let color = inputs[slot].at(ordinal);
                if !seen.contains(&color) {
                    seen.try_reserve(1).map_err(|_| Error::ResourceExhausted)?;
                    sites[i]
                        .first_pixels
                        .try_reserve(1)
                        .map_err(|_| Error::ResourceExhausted)?;
                    seen.insert(color);
                    sites[i].first_pixels.push(ordinal);
                }
            }
            continue;
        }
        let mut readers: Vec<_> = members
            .iter()
            .map(|&i| uses[i].0.iter().cloned().flatten())
            .collect();
        let mut seen = HashSet::<Vec<Srgb8>>::new();
        let mut colors = Vec::new();
        let mut ordinals = Vec::with_capacity(members.len());
        loop {
            colors.clear();
            ordinals.clear();
            for (&i, reader) in members.iter().zip(&mut readers) {
                if let Some(ordinal) = reader.next() {
                    ordinals.push(ordinal);
                    colors.extend(uses[i].1.iter().map(|&slot| inputs[slot].at(ordinal)));
                }
            }
            if ordinals.is_empty() {
                break;
            }
            if ordinals.len() != members.len() {
                return Err(Error::FieldCorrelationRequired);
            }
            for &(a, b) in coincidences {
                colors.push(Srgb8::new([u8::from(ordinals[a] == ordinals[b]); 3]));
            }
            if seen.contains(colors.as_slice()) {
                continue;
            }
            seen.try_reserve(1).map_err(|_| Error::ResourceExhausted)?;
            let mut key = Vec::new();
            key.try_reserve_exact(colors.len())
                .map_err(|_| Error::ResourceExhausted)?;
            key.extend_from_slice(&colors);
            seen.insert(key);
            for (&i, &ordinal) in members.iter().zip(&ordinals) {
                sites[i]
                    .first_pixels
                    .try_reserve(1)
                    .map_err(|_| Error::ResourceExhausted)?;
                sites[i].first_pixels.push(ordinal);
            }
        }
    }
    let mut segments = Vec::new();
    let mut start = 0u32;
    for group in &layout.groups {
        let mut count = 1u32;
        let mut participating = BTreeMap::<usize, Vec<Column>>::new();
        for &slot in group {
            let column = columns[slot];
            let [a, b] = column.axes(&sites);
            participating.entry(a).or_default().push(column);
            if a != b {
                participating.entry(b).or_default().push(column);
            }
        }
        let mut axes = Vec::new();
        axes.try_reserve_exact(participating.len())
            .map_err(|_| Error::ResourceExhausted)?;
        for (axis, selected) in participating {
            let size = sites[axis].first_pixels.len() as u32;
            let full = selected.iter().any(|column| {
                let [a, b] = column.axes(&sites);
                a != b
            }) || columns.iter().enumerate().all(|(index, column)| {
                !column.axes(&sites).contains(&axis) || group.binary_search(&index).is_ok()
            });
            let subset = if size <= 1 || full {
                None
            } else {
                let mut seen = HashSet::<Vec<Srgb8>>::new();
                let mut rows = Vec::new();
                let mut key = Vec::new();
                key.try_reserve_exact(selected.len())
                    .map_err(|_| Error::ResourceExhausted)?;
                for row in 0..size {
                    key.clear();
                    key.extend(selected.iter().map(|column| {
                        column.sample(inputs, |site| sites[site].first_pixels[row as usize])
                    }));
                    if !seen.contains(key.as_slice()) {
                        seen.try_reserve(1).map_err(|_| Error::ResourceExhausted)?;
                        let mut copy = Vec::new();
                        copy.try_reserve_exact(key.len())
                            .map_err(|_| Error::ResourceExhausted)?;
                        copy.extend_from_slice(&key);
                        seen.insert(copy);
                        rows.try_reserve(1).map_err(|_| Error::ResourceExhausted)?;
                        rows.push(row);
                    }
                }
                Some(rows)
            };
            let cardinality = subset.as_ref().map_or(size, |rows| rows.len() as u32);
            axes.push(SegmentAxis {
                axis,
                stride: count,
                count: cardinality,
                subset,
            });
            count = count
                .checked_mul(cardinality)
                .ok_or(Error::ResourceExhausted)?;
        }
        let end = start.checked_add(count).ok_or(Error::ResourceExhausted)?;
        segments.push(Segment { start, end, axes });
        start = end;
    }
    if segments.is_empty() {
        segments.push(Segment {
            start: 0,
            end: 1,
            axes: Vec::new(),
        });
    }
    Ok(Arc::new(LocatedPixels {
        occurrences: layout.occurrences.clone(),
        region,
        sites,
        segments,
        columns,
    }))
}

impl ProgramSessionV1 {
    /// Full local coverage. Separate sites vary independently. Occurrences assigned
    /// the same site read the same device pixel, including overlapping layers.
    pub(super) fn prepare_located_pixels(
        &mut self,
        revision: u64,
        grid: &ProgramPixelGridV1,
        inputs: &[ProgramPixelInputV1<'_>],
        areas: &[(u32, &ProgramPixelAreaV1)],
    ) -> Result<PreparedProgramUpdateV1<'_>, Error> {
        let layout = self.placement.as_ref().ok_or(Error::Update)?;
        let coverage = sample_coverage(layout, grid, inputs, areas)?;
        self.prepare_pixel_coverage(revision, inputs, coverage)
    }

    pub(super) fn prepare_pixel_coverage(
        &mut self,
        revision: u64,
        inputs: &[ProgramPixelInputV1<'_>],
        coverage: Arc<LocatedPixels>,
    ) -> Result<PreparedProgramUpdateV1<'_>, Error> {
        let cases = Cases {
            coverage: coverage.clone(),
            inputs,
        };
        let mut update = self.prepare_observed_source(revision, &cases)?;
        update.snapshot.located_pixels = Some(coverage);
        Ok(update)
    }
}

impl ProgramSnapshotV1 {
    pub fn placed_pixel_witness(
        &self,
        violation: usize,
        occurrence: u32,
    ) -> Option<ProgramPixelV1> {
        let coverage = self.located_pixels.as_ref()?;
        let index = coverage
            .occurrences
            .binary_search_by_key(&occurrence, |&(id, _)| id)
            .ok()?;
        let site = coverage.occurrences[index].1;
        self.located_pixel_witness(violation, site)
    }

    pub fn located_pixel_region(&self) -> Option<ProgramObservedPixelRegionV1> {
        self.located_pixels.as_ref().map(|capture| capture.region)
    }
    /// Device coordinate of one endpoint of a reported violation in its own area.
    fn located_pixel_witness(&self, violation: usize, site: u32) -> Option<ProgramPixelV1> {
        let coverage = self.located_pixels.as_ref()?;
        let case = self.violation_scenario_id(violation)?.checked_sub(1)?;
        if case >= coverage.segments.last()?.end {
            return None;
        }
        let slot = coverage
            .sites
            .binary_search_by_key(&site, |s| s.site)
            .ok()?;
        coverage.region.pixel(coverage.ordinal(case, slot) + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_orthogonal_relation_does_not_multiply_unrelated_corresponding_rasters()
    -> Result<(), Error> {
        let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 256, 256)?);
        let area = grid.rectangle(0, 0, 256, 256)?;
        let axis1 = area.correspondence();
        let axis2 = area.correspondence();
        let areas = [
            area.on_axis(&axis1)?,
            area.on_axis(&axis2)?,
            area.on_axis(&axis1)?,
            area.on_axis(&axis2)?,
        ];
        let footprints = [
            (1, &areas[0]),
            (2, &areas[1]),
            (3, &areas[2]),
            (4, &areas[3]),
        ];
        let plane = grid.own_rgba8(
            (0..65536_u32)
                .flat_map(|i| [i as u8, (i >> 8) as u8, 0, 255])
                .collect(),
        )?;
        let solid = ProgramPixelInputV1::solid(Srgb8::new([0; 3]));
        let inputs = [solid, solid, plane.input(), plane.input()];
        let layout = ProgramPlacementV1 {
            inputs: (0..4)
                .map(|i| ProgramPlacementInputV1::Surface {
                    source_index: i,
                    site: i as u32 + 1,
                })
                .collect(),
            source_count: 4,
            occurrences: Arc::from([]),
            groups: vec![vec![0, 1], vec![2], vec![3]],
        };
        let coverage = sample_coverage(&layout, &grid, &inputs, &footprints)?;
        assert_eq!(
            coverage
                .segments
                .iter()
                .map(|segment| segment.end - segment.start)
                .collect::<Vec<_>>(),
            [1, 65536, 65536]
        );
        Ok(())
    }

    #[test]
    fn fixed_hierarchy_samples_each_adjacent_pair_at_its_own_sites() -> Result<(), Error> {
        let mut graph = AuthoredColorGraph {
            roles: vec![],
            nodes: vec![AuthoredColorNode::Input {
                name: "paper".into(),
                reference: Some(Srgb8::new([255; 3])),
            }],
            relations: vec![AuthoredColorRelation::Hierarchy(vec![1, 2, 3, 4])],
        };
        for (i, v) in [0, 32, 64, 128].into_iter().enumerate() {
            graph.roles.push(AuthoredColorRole {
                name: i.to_string(),
                anchor: Srgb8::new([v; 3]),
                fixed: true,
                neutral: true,
            });
            graph.nodes.push(AuthoredColorNode::Use {
                role: i,
                backdrop: 0,
                opacity: 1.,
                contrast: None,
                tone: None,
            });
        }
        let encoded = graph.encode_with_occurrences(&[1, 2, 3, 4], true)?;
        let bytes = &encoded.composition.bytes;
        let ordinary = compile_color_program(bytes)?;
        let sites = encoded
            .occurrences
            .iter()
            .map(|&(i, id)| (id, i as u32))
            .collect::<Vec<_>>();
        let compiled = compile_program_at_sites(bytes, &ordinary.owner, &sites)?;
        let placement = compiled
            .placement
            .as_ref()
            .ok_or(Error::InternalInvariant)?;
        assert_eq!(placement.groups.len(), 3);
        assert!(placement.groups.iter().all(|group| group.len() == 2));
        let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 256, 1)?);
        let area = grid.rectangle(0, 0, 256, 1)?;
        let plane = grid.own_rgba8((0..=255).flat_map(|v| [v, v, v, 255]).collect())?;
        let coverage = sample_coverage(
            placement,
            &grid,
            &[plane.input()],
            &[(1, &area), (2, &area), (3, &area), (4, &area)],
        )?;
        assert_eq!(coverage.segments.last().map(|s| s.end), Some(3 * 256 * 256));
        Ok(())
    }
}
