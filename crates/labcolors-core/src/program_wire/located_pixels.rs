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
struct Segment {
    start: u32,
    end: u32,
    axes: Vec<(usize, u32)>,
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct LocatedPixels {
    occurrences: Arc<[(u32, u32)]>,
    region: ProgramObservedPixelRegionV1,
    sites: Vec<SiteDomain>,
    segments: Vec<Segment>,
}
impl LocatedPixels {
    fn ordinal(&self, row: u32, site: usize) -> u32 {
        let segment = &self.segments[self.segments.partition_point(|segment| segment.end <= row)];
        let domain = &self.sites[site];
        let coordinate = if let Ok(i) = segment
            .axes
            .binary_search_by_key(&domain.axis, |&(axis, _)| axis)
        {
            (row - segment.start) / segment.axes[i].1 % domain.first_pixels.len() as u32
        } else {
            0
        };
        domain.first_pixels[coordinate as usize]
    }
}

#[derive(Clone, Copy)]
enum Column {
    Color { source: usize, site: usize },
    Coincidence { left: usize, right: usize },
}
struct Cases<'a> {
    coverage: Arc<LocatedPixels>,
    inputs: &'a [ProgramPixelInputV1<'a>],
    columns: Vec<Column>,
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
        self.columns.len()
    }
    fn value(&self, row: usize, column: usize) -> Srgb8 {
        let ordinal = |site| self.coverage.ordinal(row as u32, site);
        match self.columns[column] {
            Column::Color { source, site } => self.inputs[source].at(ordinal(site)),
            Column::Coincidence { left, right } => {
                Srgb8::new([u8::from(ordinal(left) == ordinal(right)); 3])
            }
        }
    }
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
            let mut axes = Vec::with_capacity(group.len());
            for &site in group {
                axes.push((
                    sites[sites
                        .binary_search_by_key(&site, |d| d.site)
                        .map_err(|_| Error::InternalInvariant)?]
                    .axis,
                    0u32,
                ));
            }
            axes.sort_unstable();
            axes.dedup();
            for (axis, stride) in &mut axes {
                *stride = count;
                count = count
                    .checked_mul(sites[*axis].first_pixels.len() as u32)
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
        let coverage = Arc::new(LocatedPixels {
            occurrences: layout.occurrences.clone(),
            region,
            sites,
            segments,
        });
        let cases = Cases {
            coverage: coverage.clone(),
            inputs,
            columns,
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
