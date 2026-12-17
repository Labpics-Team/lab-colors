//! Неизменяемые страницы плоскости. Первый захват сохраняет входной буфер;
//! прямоугольная правка копирует только пересекающие его страницы.
use super::{ProgramObservedPixelRegionV1, ProgramRuntimeErrorV1, Srgb8, color_at};
use std::sync::Arc;

// Непрерывный отрезок построчного RGBA8. Смежные короткие строки могут делить страницу.
pub(super) const PAGE_PIXELS: usize = 256;
// Разные версии разделяют целые блоки неизменившихся страниц.
const PAGES_PER_BLOCK: usize = 128;
type PageBlock = Vec<Option<Arc<Vec<u8>>>>;

#[derive(Clone, Copy, Debug)]
pub(super) struct PixelRect {
    pub(super) x: usize,
    pub(super) y: usize,
    pub(super) width: usize,
    pub(super) height: usize,
}

impl PixelRect {
    pub(super) fn within(
        region: ProgramObservedPixelRegionV1,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        len: usize,
        stride: usize,
    ) -> Result<Self, ProgramRuntimeErrorV1> {
        let invalid = ProgramRuntimeErrorV1::Update;
        let x = u32::try_from(i64::from(x) - i64::from(region.origin().x)).map_err(|_| invalid)?;
        let y = u32::try_from(i64::from(y) - i64::from(region.origin().y)).map_err(|_| invalid)?;
        if width == 0
            || height == 0
            || x.checked_add(width).is_none_or(|end| end > region.width())
            || y.checked_add(height)
                .is_none_or(|end| end > region.height())
            || (width as usize)
                .checked_mul(height as usize)
                .and_then(|area| area.checked_mul(stride))
                != Some(len)
        {
            return Err(invalid);
        }
        Ok(Self {
            x: x as usize,
            y: y as usize,
            width: width as usize,
            height: height as usize,
        })
    }

    pub(super) fn rows(self, stride: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
        (self.y..self.y + self.height).map(move |row| {
            let start = row * stride + self.x;
            start..start + self.width
        })
    }
}

#[derive(Debug)]
pub(crate) struct PixelStorage {
    channels: usize,
    base: Arc<Vec<u8>>,
    blocks: Vec<Option<Arc<PageBlock>>>,
}

fn copy_slots<T>(
    slots: &[Option<Arc<T>>],
    count: usize,
) -> Result<Vec<Option<Arc<T>>>, ProgramRuntimeErrorV1> {
    let mut copy = Vec::new();
    copy.try_reserve_exact(count)
        .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
    copy.extend_from_slice(slots);
    copy.resize_with(count, || None);
    Ok(copy)
}

impl PixelStorage {
    pub(super) fn new(bytes: Vec<u8>, channels: usize) -> Self {
        Self {
            channels,
            base: Arc::new(bytes),
            blocks: Vec::new(),
        }
    }

    pub(super) fn page(&self, index: usize) -> &[u8] {
        let block = self
            .blocks
            .get(index / PAGES_PER_BLOCK)
            .and_then(Option::as_ref);
        if let Some(page) = block.and_then(|b| b[index % PAGES_PER_BLOCK].as_ref()) {
            page
        } else {
            let start = index * (PAGE_PIXELS * self.channels);
            &self.base[start
                ..start
                    .saturating_add(PAGE_PIXELS * self.channels)
                    .min(self.base.len())]
        }
    }

    pub(super) fn copy_bytes(&self) -> Result<Vec<u8>, ProgramRuntimeErrorV1> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(self.base.len())
            .map_err(|_| ProgramRuntimeErrorV1::ResourceExhausted)?;
        if self.blocks.is_empty() {
            bytes.extend_from_slice(&self.base);
        } else {
            let page_bytes = PAGE_PIXELS * self.channels;
            for (base, block) in self
                .base
                .chunks(PAGES_PER_BLOCK * page_bytes)
                .zip(&self.blocks)
            {
                if let Some(block) = block {
                    for (original, page) in base.chunks(page_bytes).zip(block.iter()) {
                        bytes.extend_from_slice(
                            page.as_deref().map(Vec::as_slice).unwrap_or(original),
                        );
                    }
                } else {
                    bytes.extend_from_slice(base);
                }
            }
        }
        Ok(bytes)
    }

    pub(super) fn at(&self, ordinal: u32) -> Srgb8 {
        if self.channels == 1 {
            let p = ordinal as usize;
            return Srgb8::new([self.page(p / PAGE_PIXELS)[p % PAGE_PIXELS]; 3]);
        }
        if self.blocks.is_empty() {
            return color_at(&self.base, ordinal);
        }
        let p = ordinal as usize;
        color_at(self.page(p / PAGE_PIXELS), (p % PAGE_PIXELS) as u32)
    }

    pub(super) fn matches_bytes(&self, bytes: &[u8]) -> bool {
        self.base.len() == bytes.len()
            && (if self.blocks.is_empty() {
                self.base.as_slice() == bytes
            } else {
                bytes
                    .chunks(PAGE_PIXELS * self.channels)
                    .enumerate()
                    .all(|(i, chunk)| chunk == self.page(i))
            })
    }

    pub(super) fn shares_base(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.base, &other.base)
    }

    // All pages reference either the original capture or an immutable replacement.
    // Pointer identity alone is sufficient to exclude every byte outside these pages.
    pub(super) fn shares_page(&self, other: &Self, page: usize) -> bool {
        std::ptr::eq(self.page(page), other.page(page))
    }

    pub(super) fn matches_span(&self, old: &Self, span: std::ops::Range<u32>) -> bool {
        let mut at = span.start as usize;
        let end = span.end as usize;
        if self.blocks.is_empty() && old.blocks.is_empty() {
            let bytes = self.channels * at..self.channels * end;
            return self.base[bytes.clone()] == old.base[bytes];
        }
        while at < end {
            let page = at / PAGE_PIXELS;
            let next = end.min((page + 1) * PAGE_PIXELS);
            if !self.shares_page(old, page) {
                let start = at % PAGE_PIXELS * self.channels;
                let bytes = start..start + (next - at) * self.channels;
                if self.page(page)[bytes.clone()] != old.page(page)[bytes] {
                    return false;
                }
            }
            at = next;
        }
        true
    }

    pub(super) fn patch(
        self: &Arc<Self>,
        stride: usize,
        rect: PixelRect,
        bytes: &[u8],
    ) -> Result<Arc<Self>, ProgramRuntimeErrorV1> {
        let exhausted = |_| ProgramRuntimeErrorV1::ResourceExhausted;
        let mut blocks = Vec::new();
        let page_count = self.base.len().div_ceil(PAGE_PIXELS * self.channels);
        let mut edited_block = None;
        let mut source = bytes;
        for row in rect.rows(stride) {
            let mut cursor = row.start;
            while cursor < row.end {
                let index = cursor / PAGE_PIXELS;
                let offset = (cursor % PAGE_PIXELS) * self.channels;
                let len = (row.end - cursor).min(PAGE_PIXELS - cursor % PAGE_PIXELS);
                let (replacement, rest) = source.split_at(len * self.channels);
                source = rest;
                let original = self.page(index);
                if original[offset..offset + len * self.channels] != *replacement {
                    if blocks.is_empty() {
                        blocks = copy_slots(&self.blocks, page_count.div_ceil(PAGES_PER_BLOCK))?;
                    }
                    let block_index = index / PAGES_PER_BLOCK;
                    let slot = &mut blocks[block_index];
                    if edited_block != Some(block_index) {
                        let count =
                            (page_count - block_index * PAGES_PER_BLOCK).min(PAGES_PER_BLOCK);
                        let old = slot.as_deref().map(Vec::as_slice).unwrap_or_default();
                        *slot = Some(Arc::new(copy_slots(old, count)?));
                        edited_block = Some(block_index);
                    }
                    let block =
                        Arc::get_mut(slot.as_mut().expect("changed block")).expect("private block");
                    let page = &mut block[index % PAGES_PER_BLOCK];
                    if page.as_mut().and_then(Arc::get_mut).is_none() {
                        let mut copy = Vec::new();
                        copy.try_reserve_exact(original.len()).map_err(exhausted)?;
                        copy.extend_from_slice(original);
                        *page = Some(Arc::new(copy));
                    }
                    Arc::get_mut(page.as_mut().expect("changed page")).expect("private page")
                        [offset..offset + len * self.channels]
                        .copy_from_slice(replacement);
                }
                cursor += len;
            }
        }
        if blocks.is_empty() {
            return Ok(self.clone());
        }
        Ok(Arc::new(Self {
            base: self.base.clone(),
            channels: self.channels,
            blocks,
        }))
    }
}

impl PartialEq for PixelStorage {
    fn eq(&self, other: &Self) -> bool {
        self.channels == other.channels
            && self.base.len() == other.base.len()
            && (0..self.base.len().div_ceil(PAGE_PIXELS * self.channels)).all(|i| {
                let (a, b) = (self.page(i), other.page(i));
                std::ptr::eq(a, b) || a == b
            })
    }
}
impl Eq for PixelStorage {}
