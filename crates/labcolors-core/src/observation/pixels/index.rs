//! Индекс реально совмещённых кортежей. Локальная страница хранит первый
//! адрес каждого своего кортежа; общий индекс указывает первый адрес во всей сетке.
use super::{
    CapturedInput, PAGE_PIXELS, PixelCapture, PixelRect, PixelTuple, ProgramRuntimeErrorV1,
};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

type Error = ProgramRuntimeErrorV1;
type Page = Arc<Vec<u8>>;

// A repeated strip contributes no new global tuple. Exact comparison handles hash collisions.
#[derive(Clone, Copy)]
struct PageKey<'a> {
    inputs: &'a [CapturedInput],
    index: usize,
}
impl PartialEq for PageKey<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.inputs
            .iter()
            .all(|input| input.equal_pages(self.index, other.index))
    }
}
impl Eq for PageKey<'_> {}
impl Hash for PageKey<'_> {
    fn hash<H: Hasher>(&self, hash: &mut H) {
        for input in self.inputs {
            if let CapturedInput::Plane(plane) = input {
                plane.page(self.index).hash(hash);
            }
        }
    }
}

impl PixelTuple<'_> {
    fn compare(self, other: Self) -> Ordering {
        self.inputs
            .iter()
            .zip(other.inputs)
            .map(|(a, b)| a.at(self.ordinal).cmp(&b.at(other.ordinal)))
            .find(|order| !order.is_eq())
            .unwrap_or_else(|| self.inputs.len().cmp(&other.inputs.len()))
    }
}

fn key(inputs: &[CapturedInput], ordinal: u32) -> PixelTuple<'_> {
    PixelTuple { inputs, ordinal }
}

fn local_page(inputs: &[CapturedInput], page: usize, count: usize) -> Result<Page, Error> {
    let base = page * PAGE_PIXELS;
    let mut offsets = [0u8; PAGE_PIXELS];
    let mut len = 1;
    for offset in 1..(count - base).min(PAGE_PIXELS) {
        let ordinal = (base + offset) as u32;
        if key(inputs, ordinal) != key(inputs, ordinal - 1) {
            offsets[len] = offset as u8;
            len += 1;
        }
    }
    let offsets = &mut offsets[..len];
    offsets.sort_unstable_by(|&a, &b| {
        key(inputs, base as u32 + u32::from(a))
            .compare(key(inputs, base as u32 + u32::from(b)))
            .then(a.cmp(&b))
    });
    let mut representatives = Vec::new();
    let mut last = None;
    for &mut offset in offsets {
        let tuple = key(inputs, base as u32 + u32::from(offset));
        if last != Some(tuple) {
            representatives
                .try_reserve(1)
                .map_err(|_| Error::ResourceExhausted)?;
            representatives.push(offset);
            last = Some(tuple);
        }
    }
    Ok(Arc::new(representatives))
}

#[derive(Debug)]
pub(super) struct TupleIndex {
    pages: Vec<Page>,
    pub(super) first: Vec<u32>,
    // Ordinals in the new canonical projection that did not exist in its direct parent.
    pub(super) added: Option<Vec<usize>>,
}

impl TupleIndex {
    pub(super) fn build(inputs: &[CapturedInput], count: usize) -> Result<Self, Error> {
        let num_pages = count.div_ceil(PAGE_PIXELS);
        let mut pages: Vec<Page> = Vec::new();
        pages
            .try_reserve_exact(num_pages)
            .map_err(|_| Error::ResourceExhausted)?;
        let mut tuples = HashSet::new();
        let mut strips = HashMap::new();
        for page in 0..num_pages {
            let page_key = PageKey {
                inputs,
                index: page,
            };
            if let Some(&existing) = strips.get(&page_key) {
                let saved: &Page = &pages[existing];
                pages.push(saved.clone());
                continue;
            }
            let local = local_page(inputs, page, count)?;
            Self::collect_page(&mut tuples, inputs, page, &local)?;
            strips
                .try_reserve(1)
                .map_err(|_| Error::ResourceExhausted)?;
            strips.insert(page_key, page);
            pages.push(local);
        }
        Ok(Self {
            pages,
            first: Self::ordered(tuples)?,
            added: None,
        })
    }

    fn collect_page<'a>(
        tuples: &mut HashSet<PixelTuple<'a>>,
        inputs: &'a [CapturedInput],
        page: usize,
        local: &[u8],
    ) -> Result<(), Error> {
        for &offset in local {
            tuples
                .try_reserve(1)
                .map_err(|_| Error::ResourceExhausted)?;
            tuples.insert(key(
                inputs,
                (page * PAGE_PIXELS + usize::from(offset)) as u32,
            ));
        }
        Ok(())
    }

    fn ordered(tuples: HashSet<PixelTuple<'_>>) -> Result<Vec<u32>, Error> {
        let mut ordered = Vec::new();
        ordered
            .try_reserve_exact(tuples.len())
            .map_err(|_| Error::ResourceExhausted)?;
        if let Some(tuple) = tuples.iter().next().copied() {
            ordered.extend(tuples.into_iter().map(|t| t.ordinal));
            ordered.sort_unstable_by(|&a, &b| key(tuple.inputs, a).compare(key(tuple.inputs, b)));
        }
        Ok(ordered)
    }

    pub(super) fn patch(
        previous: &PixelCapture,
        inputs: &[CapturedInput],
        rectangles: &[PixelRect],
    ) -> Result<Self, Error> {
        let old = &previous.index;
        let stride = previous.region.width() as usize;
        let count = previous.region.pixel_count() as usize;
        let mut pages = Vec::new();
        pages
            .try_reserve_exact(old.pages.len())
            .map_err(|_| Error::ResourceExhausted)?;
        pages.extend(old.pages.iter().cloned());
        let mut affected = HashMap::new();
        let mut rebuild = false;
        for rect in rectangles {
            for row in rect.rows(stride) {
                for p in row.start / PAGE_PIXELS..=(row.end - 1) / PAGE_PIXELS {
                    if Arc::ptr_eq(&pages[p], &old.pages[p]) {
                        pages[p] = local_page(inputs, p, count)?;
                    }
                }
                if rebuild {
                    continue;
                }
                for ordinal in row {
                    let ordinal = ordinal as u32;
                    let before = key(&previous.inputs, ordinal);
                    let after = key(inputs, ordinal);
                    if before == after {
                        continue;
                    }
                    affected
                        .try_reserve(2)
                        .map_err(|_| Error::ResourceExhausted)?;
                    affected.entry(before).or_insert(None);
                    let added = affected.entry(after).or_insert(None);
                    *added = Some(added.map_or(ordinal, |earlier: u32| earlier.min(ordinal)));
                    // Each removed first witness can require a search of every page.
                    // Beyond one page of different keys a single global pass is cheaper.
                    if affected.len() > PAGE_PIXELS {
                        rebuild = true;
                        break;
                    }
                }
            }
        }
        if rebuild {
            let mut tuples = HashSet::new();
            for (p, local) in pages.iter().enumerate() {
                Self::collect_page(&mut tuples, inputs, p, local)?;
            }
            return Ok(Self {
                pages,
                first: Self::ordered(tuples)?,
                added: None,
            });
        }
        let mut changes = Vec::new();
        changes
            .try_reserve_exact(affected.len())
            .map_err(|_| Error::ResourceExhausted)?;
        for (tuple, added) in affected {
            let position = old
                .first
                .binary_search_by(|&p| key(&previous.inputs, p).compare(tuple));
            let (at, removed, first) = match position {
                Ok(at) => {
                    let before = old.first[at];
                    let first = if key(inputs, before) == tuple {
                        Some(added.unwrap_or(before).min(before))
                    } else {
                        // Previous earlier pixels can only newly acquire this tuple inside the patch.
                        let mut best = added;
                        for (p, local) in
                            pages.iter().enumerate().skip(before as usize / PAGE_PIXELS)
                        {
                            let base = (p * PAGE_PIXELS) as u32;
                            if best.is_some_and(|known| known <= base) {
                                break;
                            }
                            if let Ok(i) = local.binary_search_by(|&offset| {
                                key(inputs, base + u32::from(offset)).compare(tuple)
                            }) {
                                let located = base + u32::from(local[i]);
                                best = Some(best.unwrap_or(located).min(located));
                                break;
                            }
                        }
                        best
                    };
                    if first == Some(before) {
                        continue;
                    }
                    (at, true, first)
                }
                Err(at) => (at, false, added),
            };
            changes.push((at, removed, first, tuple));
        }
        // Distinct new keys may be inserted into the same gap in the old canonical order.
        changes.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.3.compare(b.3)));
        let mut first = Vec::new();
        first
            .try_reserve_exact(old.first.len().saturating_add(changes.len()))
            .map_err(|_| Error::ResourceExhausted)?;
        let mut added = Vec::new();
        added
            .try_reserve_exact(changes.len())
            .map_err(|_| Error::ResourceExhausted)?;
        let mut cursor = 0;
        for (at, removed, replacement, _) in changes {
            first.extend_from_slice(&old.first[cursor..at]);
            if !removed && replacement.is_some() {
                added.push(first.len());
            }
            first.extend(replacement);
            cursor = at + usize::from(removed);
        }
        first.extend_from_slice(&old.first[cursor..]);
        Ok(Self {
            pages,
            first,
            added: Some(added),
        })
    }
}
