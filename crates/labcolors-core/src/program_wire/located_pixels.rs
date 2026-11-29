//! Renderer-supplied visible pixels on one registered device grid.
use super::*;
use crate::observation::pixels::ProgramPixelInputV1;
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
type Error = ProgramRuntimeErrorV1;

/// Immutable nonempty footprint on a particular renderer grid. A span includes
/// every covered pixel; byte masks treat any nonzero sample as covered.
#[derive(Clone)]
pub struct ProgramPixelAreaV1 {
    grid: Arc<ProgramPixelGridV1>,
    spans: Arc<Vec<std::ops::Range<u32>>>,
}

impl ProgramPixelAreaV1 {
    pub(super) fn identity(&self) -> usize {
        Arc::as_ptr(&self.spans) as usize
    }
}

impl ProgramPixelGridV1 {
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
        })
    }
}

#[derive(Clone, Copy)]
struct SiteTuple<'a> {
    ordinal: u32,
    inputs: &'a [ProgramPixelInputV1<'a>],
    source_slots: &'a [usize],
}
impl PartialEq for SiteTuple<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.source_slots
            .iter()
            .all(|&i| self.inputs[i].at(self.ordinal) == other.inputs[i].at(other.ordinal))
    }
}
impl Eq for SiteTuple<'_> {}
impl Hash for SiteTuple<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for &i in self.source_slots {
            state.write(&self.inputs[i].at(self.ordinal).bytes());
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct SiteDomain {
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
        let coordinate = if let Ok(i) = segment.axes.binary_search_by_key(&site, |&(axis, _)| axis)
        {
            (row - segment.start) / segment.axes[i].1 % domain.first_pixels.len() as u32
        } else {
            0
        };
        domain.first_pixels[coordinate as usize]
    }
}

struct Cases<'a> {
    coverage: Arc<LocatedPixels>,
    inputs: &'a [ProgramPixelInputV1<'a>],
    columns: Vec<(usize, usize)>,
}
impl SchemaOrderedScenarioSourceV1 for Cases<'_> {
    fn scenario_count(&self) -> usize {
        self.coverage.segments.last().unwrap().end as usize
    }
    fn scenario_id(&self, row: usize) -> ScenarioId {
        ScenarioId::new(row as u32 + 1)
    }
    fn value_count(&self, _: usize) -> usize {
        self.columns.len()
    }
    fn value(&self, row: usize, column: usize) -> Srgb8 {
        let (source, site) = self.columns[column];
        self.inputs[source].at(self.coverage.ordinal(row as u32, site))
    }
}

impl ProgramSessionV1 {
    /// Full local coverage. Separate sites vary independently. Occurrences assigned
    /// the same site read the same device pixel, including overlapping layers.
    pub fn prepare_located_pixels(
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
            by_site
                .entry(binding.site)
                .or_default()
                .push(binding.source_index);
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
        for (site, mut sources) in by_site {
            sources.sort_unstable();
            sources.dedup();
            let spans = if site == 0 {
                std::slice::from_ref(&full)
            } else {
                offered.get(&site).ok_or(Error::Update)?.spans.as_slice()
            };
            let mut seen = HashSet::new();
            let mut first_pixels = Vec::new();
            for ordinal in spans.iter().flat_map(|span| span.clone()) {
                let tuple = SiteTuple {
                    ordinal,
                    inputs,
                    source_slots: &sources,
                };
                if !seen.contains(&tuple) {
                    seen.try_reserve(1).map_err(|_| Error::ResourceExhausted)?;
                    seen.insert(tuple);
                    first_pixels
                        .try_reserve(1)
                        .map_err(|_| Error::ResourceExhausted)?;
                    first_pixels.push(ordinal);
                }
            }
            sites.push(SiteDomain { site, first_pixels });
        }
        let index = |site| {
            sites
                .binary_search_by_key(&site, |d| d.site)
                .map_err(|_| Error::InternalInvariant)
        };
        let mut columns = Vec::with_capacity(layout.inputs.len());
        for binding in &layout.inputs {
            columns.push((binding.source_index, index(binding.site)?));
        }
        let mut segments = Vec::new();
        let mut start = 0u32;
        for group in &layout.groups {
            let mut count = 1u32;
            let mut axes = Vec::with_capacity(group.len());
            for &site in group {
                let idx = index(site)?;
                axes.push((idx, count));
                count = count
                    .checked_mul(sites[idx].first_pixels.len() as u32)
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
        let site = coverage
            .occurrences
            .iter()
            .find_map(|&(id, site)| (id == occurrence).then_some(site))
            .unwrap_or(0);
        self.located_pixel_witness(violation, site)
    }

    pub fn located_pixel_region(&self) -> Option<ProgramObservedPixelRegionV1> {
        self.located_pixels.as_ref().map(|capture| capture.region)
    }
    /// Device coordinate of one endpoint of a reported violation in its own area.
    pub fn located_pixel_witness(&self, violation: usize, site: u32) -> Option<ProgramPixelV1> {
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
