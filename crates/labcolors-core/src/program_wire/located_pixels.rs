//! Renderer-supplied visible pixels on one registered device grid.
use super::*;
use crate::observation::pixels::ProgramPixelInputV1;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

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
    dependencies: Vec<bool>,
}
impl LocatedPixels {
    /// Check every occupied span of each read, including sites without explicit
    /// placement and materials projected to another occurrence's coordinates.
    pub(super) fn matches_inputs(
        &self,
        inputs: &[ProgramPixelInputV1<'_>],
        previous: &[crate::observation::pixels::CapturedInput],
        areas: &[(u32, &ProgramPixelAreaV1)],
    ) -> bool {
        self.columns
            .iter()
            .zip(&self.dependencies)
            .all(|(&column, &reads)| {
                let Column::Color { source, site } = column else {
                    // Equal addresses follow from the identical footprint and correspondence.
                    return true;
                };
                if !reads {
                    // The complete schema still contains the samples retained on this physical axis.
                    return inputs[source].shares_storage(&previous[source])
                        || self.sites[site].first_pixels.iter().all(|&ordinal| {
                            inputs[source].at(ordinal) == previous[source].at(ordinal)
                        });
                }
                let key = self.sites[site].site;
                if key == 0 {
                    let full = 0..self.region.pixel_count();
                    inputs[source].matches_spans(&previous[source], std::slice::from_ref(&full))
                } else {
                    let area = areas[(key - 1) as usize].1;
                    inputs[source].matches_spans(&previous[source], &area.spans)
                }
            })
    }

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
    verified: Option<crate::observation::RevisionBoundObservationV1>,
    coverage: Arc<LocatedPixels>,
    inputs: &'a [ProgramPixelInputV1<'a>],
}
impl SchemaOrderedScenarioSourceV1 for Cases<'_> {
    fn verified_observation(&self) -> Option<&crate::observation::RevisionBoundObservationV1> {
        self.verified.as_ref()
    }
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

/// Independent sites only observe a pixel's membership, its local input colors
/// and equality with the other chosen addresses. Any tuple on k sites uses at
/// most k distinct addresses from a class. Retaining that many actual pixels
/// lets one injectively rename the tuple while preserving every observation.
fn compact_independent_overlap(
    sites: &mut [SiteDomain],
    members: &[usize],
    uses: &[(&[std::ops::Range<u32>], Vec<usize>)],
    inputs: &[ProgramPixelInputV1<'_>],
) -> Result<(), Error> {
    let exhausted = |_| Error::ResourceExhausted;
    let mut events = Vec::new();
    for (i, &site) in members.iter().enumerate() {
        for span in uses[site].0 {
            events.try_reserve(2).map_err(exhausted)?;
            events.extend([(span.start, i, true), (span.end, i, false)]);
        }
    }
    events.sort_unstable();
    let mut depth = vec![0u32; members.len()];
    let mut covered = Vec::with_capacity(members.len());
    let mut classes = HashMap::<Vec<(usize, Srgb8)>, usize>::new();
    let mut key = Vec::new();
    let mut varying = Vec::new();
    let mut cursor = 0;
    while cursor < events.len() {
        let mut pixel = events[cursor].0;
        while let Some(&(_, i, entering)) = events.get(cursor).filter(|e| e.0 == pixel) {
            if entering {
                depth[i] += 1;
            } else {
                depth[i] -= 1;
            }
            cursor += 1;
        }
        let Some(&(end, _, _)) = events.get(cursor) else {
            break;
        };
        covered.clear();
        covered.extend(
            members
                .iter()
                .zip(&depth)
                .filter_map(|(&site, &n)| (n != 0).then_some(site)),
        );
        if covered.is_empty() {
            continue;
        }
        // A run with identical input colors shares one class. A source read by
        // several sites only needs one comparison per device pixel.
        varying.clear();
        for &site in &covered {
            varying.try_reserve(uses[site].1.len()).map_err(exhausted)?;
            varying.extend(
                uses[site]
                    .1
                    .iter()
                    .copied()
                    .filter(|&slot| inputs[slot].grid().is_some()),
            );
        }
        varying.sort_unstable();
        varying.dedup();
        while pixel < end {
            let mut next = end;
            if !varying.is_empty() {
                next = pixel + 1;
                while next < end
                    && varying
                        .iter()
                        .all(|&slot| inputs[slot].at(next) == inputs[slot].at(pixel))
                {
                    next += 1;
                }
            }
            key.clear();
            for &site in &covered {
                let slots = &uses[site].1;
                key.try_reserve(slots.len()).map_err(exhausted)?;
                key.extend(slots.iter().map(|&slot| (site, inputs[slot].at(pixel))));
            }
            let used = if let Some(count) = classes.get_mut(key.as_slice()) {
                count
            } else {
                let mut owned = Vec::new();
                owned.try_reserve_exact(key.len()).map_err(exhausted)?;
                owned.extend_from_slice(&key);
                classes.try_reserve(1).map_err(exhausted)?;
                classes.entry(owned).or_insert(0)
            };
            let take = (members.len() - *used).min((next - pixel) as usize);
            if take != 0 {
                for &site in &covered {
                    let kept = &mut sites[site].first_pixels;
                    kept.try_reserve(take).map_err(exhausted)?;
                    kept.extend(pixel..pixel + take as u32);
                }
                *used += take;
            }
            pixel = next;
        }
    }
    Ok(())
}

pub(super) fn sample_coverage(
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
        .any(|&input| input.grid().is_some_and(|g| !std::ptr::eq(grid, g)))
    {
        return Err(Error::FieldCorrelationRequired);
    }
    let mut dependencies = vec![false; layout.inputs.len()];
    for &slot in layout.groups.iter().flatten() {
        dependencies[slot] = true;
    }
    let mut by_site = BTreeMap::<u32, Vec<usize>>::new();
    for (&binding, &used) in layout.inputs.iter().zip(&dependencies) {
        if let ProgramPlacementInputV1::Surface { source_index, site } = binding {
            let slots = by_site.entry(site).or_default();
            if used {
                slots.push(source_index);
            }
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
    let mut addressed = BTreeMap::<usize, Vec<usize>>::new();
    for (&binding, &used) in layout.inputs.iter().zip(&dependencies) {
        columns.push(match binding {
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
                if used && l.0 < r.1 && r.0 < l.1 {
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
                        addressed.entry(a).or_default().push(b);
                        addressed.entry(b).or_default().push(a);
                    }
                }
                Column::Coincidence { left, right }
            }
        });
    }
    let mut remaining: BTreeSet<_> = addressed.keys().copied().collect();
    while let Some(first) = remaining.pop_first() {
        let mut members = vec![first];
        let mut i = 0;
        while i < members.len() {
            for &other in &addressed[&members[i]] {
                if remaining.remove(&other) {
                    members.push(other);
                }
            }
            i += 1;
        }
        // An explicit correspondence can couple an address to a second site's
        // different address. Keep such tuples intact in their renderer order.
        if members.iter().all(|axis| axes[axis].len() == 1) {
            compact_independent_overlap(&mut sites, &members, &uses, inputs)?;
        }
    }
    for (&axis, members) in &axes {
        if !sites[axis].first_pixels.is_empty() {
            continue;
        }
        let coincidences = paired.get(&axis).map(Vec::as_slice).unwrap_or(&[]);
        if addressed.contains_key(&axis) {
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
                .all(|&i| uses[i].1.iter().all(|&slot| inputs[slot].grid().is_none()))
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
            // Keep the first RGB in each bucket inline. Only colliding colors
            // need a hash set; a bucket hit always compares all three bytes.
            let mut buckets = [None; 256];
            let mut overflow = HashSet::new();
            for ordinal in uses[i].0.iter().cloned().flatten() {
                let color = inputs[slot].at(ordinal);
                let [r, g, b] = color.bytes();
                let bucket = usize::from(r ^ g.rotate_left(3) ^ b.rotate_left(5));
                match buckets[bucket] {
                    None => buckets[bucket] = Some(color),
                    Some(first) if first == color => continue,
                    Some(_) => {
                        if overflow.contains(&color) {
                            continue;
                        }
                        overflow
                            .try_reserve(1)
                            .map_err(|_| Error::ResourceExhausted)?;
                        overflow.insert(color);
                    }
                }
                sites[i]
                    .first_pixels
                    .try_reserve(1)
                    .map_err(|_| Error::ResourceExhausted)?;
                sites[i].first_pixels.push(ordinal);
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
        dependencies,
    }))
}

impl ProgramSessionV1 {
    pub(super) fn prepare_pixel_coverage(
        &mut self,
        revision: u64,
        inputs: &[ProgramPixelInputV1<'_>],
        coverage: Arc<LocatedPixels>,
        verified: Option<crate::observation::RevisionBoundObservationV1>,
        opacities: &[(u32, f64)],
        goal: ProgramResolutionGoalV1,
    ) -> Result<PreparedProgramUpdateV1<'_>, Error> {
        let cases = Cases {
            verified,
            coverage: coverage.clone(),
            inputs,
        };
        let layout = self.placement.as_ref().ok_or(Error::InternalInvariant)?;
        let mut update = if layout.material_sources.is_empty() {
            self.prepare_material_source_for(revision, &cases, opacities, goal)?
        } else {
            let mut initial = Vec::with_capacity(self.owner.material_ports().len());
            let mut scalars = opacities.iter().peekable();
            for &port in self.owner.material_ports() {
                let alpha = if layout
                    .pixel_materials
                    .binary_search_by_key(&port, |v| v.0)
                    .is_ok()
                {
                    0.0
                } else {
                    let (_, value) = scalars
                        .next_if(|(id, _)| *id == port.value())
                        .ok_or(Error::Update)?;
                    *value
                };
                initial.push(
                    crate::composition::AdmittedOpacityV1::new(alpha).map_err(|_| Error::Update)?,
                );
            }
            if scalars.next().is_some() {
                return Err(Error::Update);
            }
            let materials = crate::observation::ObservedOpacitiesV1::Pixels {
                initial: initial.into(),
                columns: layout.pixel_materials.clone(),
                source_ports: layout.material_sources.clone(),
            };
            self.prepare_admitted_source(
                revision,
                &MaterialScenario {
                    source: &cases,
                    materials,
                },
                goal,
            )?
        };
        if coverage.sites.len() == 1 && coverage.sites[0].site == 0 {
            update.snapshot.observed_pixel_region = Some(coverage.region);
        }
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
        self.located_pixels
            .as_ref()
            .filter(|_| self.observed_pixel_region.is_none())
            .map(|capture| capture.region)
    }
    /// Device coordinate of one endpoint of a reported violation in its own area.
    pub(super) fn located_pixel_witness(
        &self,
        violation: usize,
        site: u32,
    ) -> Option<ProgramPixelV1> {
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
    fn each_color_uses_its_first_point_in_the_renderers_order() -> Result<(), Error> {
        let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 8, 1)?);
        let area = grid.points(&[7, 0, 2, 0, 7, 0, 0, 0, 5, 0, 1, 0, 4, 0, 3, 0, 6, 0, 2, 0])?;
        let layout = ProgramPlacementV1 {
            inputs: vec![ProgramPlacementInputV1::Surface {
                source_index: 0,
                site: 1,
            }],
            source_count: 1,
            pixel_materials: Default::default(),
            material_sources: Default::default(),
            occurrences: Arc::from([]),
            groups: vec![vec![0]],
        };
        // A, B and C collide in the short index but occupy distinct scenarios.
        let a = [11, 11, 11, 255];
        let b = [218, 5, 6, 255];
        let c = [202, 7, 6, 255];
        let original = grid.own_rgba8([a, a, b, c, [44, 44, 44, 255], a, b, a].concat())?;
        let moved = original.patch_rgba8(7, 0, 1, 1, &b)?;
        let earlier = moved.patch_rgba8(2, 0, 1, 1, &c)?;
        let added = earlier.patch_rgba8(0, 0, 1, 1, &[55, 55, 55, 255])?;
        for (plane, expected) in [
            (&original, &[7, 2, 4, 3][..]),
            (&moved, &[7, 0, 4, 3]),
            (&earlier, &[7, 2, 0, 4]),
            (&added, &[7, 2, 0, 5, 4]),
        ] {
            let coverage = sample_coverage(&layout, &grid, &[plane.input()], &[(1, &area)])?;
            let witnesses: Vec<_> = (0..coverage.segments[0].end)
                .map(|row| coverage.ordinal(row, 0))
                .collect();
            assert_eq!(witnesses, expected);
        }
        Ok(())
    }

    #[test]
    fn only_the_occupied_dependency_can_require_all_pixels_of_a_source() -> Result<(), Error> {
        let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 3, 1)?);
        let glyph = grid.rectangle(1, 0, 1, 1)?;
        let layout = ProgramPlacementV1 {
            inputs: vec![
                ProgramPlacementInputV1::Surface {
                    source_index: 0,
                    site: 0,
                },
                ProgramPlacementInputV1::Surface {
                    source_index: 0,
                    site: 1,
                },
            ],
            source_count: 1,
            pixel_materials: Default::default(),
            material_sources: Default::default(),
            occurrences: Arc::from([]),
            groups: vec![vec![1]],
        };
        let original = grid.own_alpha8(vec![10, 20, 30])?;
        let areas = [(1, &glyph)];
        let coverage = sample_coverage(&layout, &grid, &[original.input()], &areas)?;
        assert_eq!(coverage.sites[0].first_pixels, [0]);
        let accepted = [original.input().capture()?];
        let outside = original.patch_alpha8(2, 0, 1, 1, &[80])?;
        assert!(coverage.matches_inputs(&[outside.input()], &accepted, &areas));
        // A schema value used only as the representative also stays physically genuine.
        let first = original.patch_alpha8(0, 0, 1, 1, &[80])?;
        assert!(!coverage.matches_inputs(&[first.input()], &accepted, &areas));
        let on_glyph = original.patch_alpha8(1, 0, 1, 1, &[80])?;
        assert!(!coverage.matches_inputs(&[on_glyph.input()], &accepted, &areas));
        Ok(())
    }

    #[test]
    fn overlapping_independent_sites_preserve_all_colors_and_address_equalities()
    -> Result<(), Error> {
        let grid = Arc::new(ProgramPixelGridV1::new(0, 0, 8, 1)?);
        let plane = grid.own_rgba8((0..8).flat_map(|i| [i / 4, i / 4, 0, 255]).collect())?;
        let other = grid.own_rgba8((0..8).flat_map(|i| [0, i / 6, i / 6, 255]).collect())?;
        let inputs = [plane.input(), other.input()];
        let outcomes = |sites: &[SiteDomain]| {
            let mut all = HashSet::new();
            for &a in &sites[0].first_pixels {
                for &b in &sites[1].first_pixels {
                    for &c in &sites[2].first_pixels {
                        all.insert((
                            inputs[0].at(a),
                            inputs[1].at(b),
                            inputs[0].at(c),
                            a == b,
                            b == c,
                            a == c,
                        ));
                    }
                }
            }
            all
        };
        for masks in [
            [255, 255, 255],
            [255, 255, 7],
            [255, 3, 2],
            [15, 240, 255],
            [254, 85, 170],
            [85, 127, 252],
            [1, 1, 1],
            [1, 2, 4],
        ] {
            let mut sites: Vec<_> = masks
                .iter()
                .enumerate()
                .map(|(axis, mask)| {
                    let first_pixels = (0..8)
                        .rev()
                        .filter(|i| mask & (1 << i) != 0)
                        .flat_map(|i| [i, i])
                        .collect();
                    SiteDomain {
                        axis,
                        site: axis as u32,
                        first_pixels,
                    }
                })
                .collect();
            let expected = outcomes(&sites);
            let spans: Vec<Vec<_>> = sites
                .iter_mut()
                .map(|site| {
                    std::mem::take(&mut site.first_pixels)
                        .into_iter()
                        .map(|p| p..p + 1)
                        .collect()
                })
                .collect();
            let uses: Vec<_> = spans
                .iter()
                .enumerate()
                .map(|(i, samples)| (samples.as_slice(), vec![usize::from(i == 1)]))
                .collect();
            compact_independent_overlap(&mut sites, &[0, 1, 2], &uses, &inputs)?;
            assert_eq!(outcomes(&sites), expected, "masks {masks:?}");
            if masks == [255; 3] {
                assert!(sites.iter().all(|site| site.first_pixels.len() < 8));
            }
        }
        Ok(())
    }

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
            pixel_materials: Default::default(),
            material_sources: Default::default(),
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
        let compiled = compile_program_at_sites(
            bytes,
            None,
            &ordinary.owner.shared_emission_relations(None)?,
            &sites,
            &[],
        )?;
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
