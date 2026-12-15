//! Native access to Core's comparison of a renderer's opaque sRGB8 readbacks.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use labcolors_core::program_wire::{
    OpaqueRasterReference, ProgramRasterProposals, RasterOpacityDomains, RasterPreparation,
    RasterSelection, RasterTrial, SwatchRaster, raster_paint_proposal,
};

/// A renderer input prepared by the graph, or an explicit inability to prepare it.
#[derive(uniffi::Enum)]
pub enum MaterialRasterPreparation {
    Ready { input: u32 },
    NotReady,
    SearchLimit,
    ProposalLimit,
}

impl From<MaterialRasterPreparation> for RasterPreparation<u32> {
    fn from(value: MaterialRasterPreparation) -> Self {
        match value {
            MaterialRasterPreparation::Ready { input } => Self::Ready(input),
            MaterialRasterPreparation::NotReady => Self::NotReady,
            MaterialRasterPreparation::SearchLimit => Self::SearchLimit,
            MaterialRasterPreparation::ProposalLimit => Self::ProposalLimit,
        }
    }
}

#[uniffi::export(callback_interface)]
pub trait MaterialRasterProposals: Send + Sync {
    fn prepare(
        &self,
        action: String,
        opacities: HashMap<u32, f64>,
        slot: u32,
    ) -> Result<MaterialRasterPreparation, crate::LabColorsError>;
}

/// Full registered sRGB8 RGBA image, in row-major order.
#[derive(uniffi::Record)]
pub struct MaterialRasterImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl MaterialRasterImage {
    pub(crate) fn into_field(self, operation: &str) -> Result<SwatchRaster, crate::LabColorsError> {
        SwatchRaster::new(self.width, self.height, self.rgba)
            .ok_or_else(|| crate::LabColorsError::new("program_host_protocol", operation))
    }
}

impl From<SwatchRaster> for MaterialRasterImage {
    fn from(image: SwatchRaster) -> Self {
        Self {
            width: image.width(),
            height: image.height(),
            rgba: image.into_rgba(),
        }
    }
}

#[uniffi::export(callback_interface)]
pub trait ProgramFieldPreparer: Send + Sync {
    /// Return an immutable ready input key, reusing the ordinary key for an identical input.
    fn prepare(
        &self,
        opacities: HashMap<u32, f64>,
    ) -> Result<MaterialRasterPreparation, crate::LabColorsError>;
}

/// The physical occurrence and the nominal visible RGB required of a proposal.
#[derive(Clone, Copy, uniffi::Record)]
pub struct ProgramVisibleColor {
    pub occurrence: u32,
    pub rgb: crate::ProgramRgb8,
}

/// Straight source pigment of one occurrence, recorded in both ready frames.
#[derive(Clone, Copy, uniffi::Record)]
pub struct ProgramReferencePaint {
    pub authored: crate::ProgramRgb8,
    pub current: crate::ProgramRgb8,
}

#[uniffi::export(callback_interface)]
pub trait ProgramFieldCompositionPreparer: Send + Sync {
    /// Prepare the original graph at every supplied opacity and target pigment together.
    fn prepare(
        &self,
        opacities: HashMap<u32, f64>,
        pigments: HashMap<u32, crate::ProgramRgb8>,
        visible: Option<ProgramVisibleColor>,
    ) -> Result<MaterialRasterPreparation, crate::LabColorsError>;
}

#[uniffi::export(callback_interface)]
pub trait ProgramRestorationPreparer: Send + Sync {
    /// Resolve the independently pinned graph on the current physical inputs.
    fn prepare(
        &self,
        runtime: Arc<crate::ProgramRuntime>,
        opacities: HashMap<u32, f64>,
    ) -> Result<MaterialRasterPreparation, crate::LabColorsError>;
}

#[uniffi::export(callback_interface)]
pub trait ProgramFieldRenderer: Send + Sync {
    /// Draw the complete prepared field registered by this key.
    fn draw(&self, input: u32) -> Result<MaterialRasterImage, crate::LabColorsError>;
}

#[derive(uniffi::Record)]
pub struct ProgramFieldChoice {
    pub input: u32,
    pub decision: String,
    pub ordinary_rgb: Option<crate::ProgramRgb8>,
    pub selected_rgb: Option<crate::ProgramRgb8>,
    pub image: MaterialRasterImage,
}

#[uniffi::export(callback_interface)]
pub trait MaterialRasterRenderer: Send + Sync {
    /// None requests the reference. Zero denotes the ordinary input.
    fn draw(
        &self,
        input: Option<u32>,
        byte: u8,
    ) -> Result<MaterialRasterImage, crate::LabColorsError>;
}

/// The selected input is the actual immutable key compared by the renderer.
#[derive(uniffi::Record)]
pub struct MaterialRasterResult {
    pub action: String,
    pub field_relation: String,
    pub input: u32,
}

pub(crate) fn compare_material(
    domains: RasterOpacityDomains,
    has_paints: bool,
    same_view: bool,
    observed: HashMap<u32, f64>,
    prepare: &dyn MaterialRasterProposals,
    renderer: &dyn MaterialRasterRenderer,
) -> Result<MaterialRasterResult, crate::LabColorsError> {
    use labcolors_core::program_wire::{RasterAction, select_material_rasters};
    let observed: Vec<_> = observed.into_iter().collect();
    let (choice, input) = select_material_rasters(
        domains,
        has_paints,
        0u32,
        |choice, slot| {
            let ports = if choice.action() == RasterAction::TryOpacity {
                choice
                    .bind_opacity_trial(observed.clone())
                    .map_err(|e| crate::program::runtime_error(e, "compareMaterialRasters"))?
                    .into_iter()
                    .collect()
            } else {
                HashMap::new()
            };
            Ok(prepare
                .prepare(choice.action().as_str().into(), ports, slot as u32)?
                .into())
        },
        |key, byte, storage| {
            let frame = renderer.draw(key.copied(), byte)?;
            *storage = frame.rgba;
            Ok::<_, crate::LabColorsError>(Some((frame.width, frame.height)))
        },
    )?;
    Ok(MaterialRasterResult {
        action: choice.action().as_str().into(),
        field_relation: choice.field_relation(same_view).as_str().into(),
        input,
    })
}

#[derive(uniffi::Object)]
pub struct RasterReference {
    pub(crate) bitmap: OpaqueRasterReference,
    opacities: RasterOpacityDomains,
    pub(crate) restoration: Option<RegisteredRestoration>,
}

pub(crate) struct RegisteredRestoration {
    pub(crate) plan: ProgramRasterProposals,
    pub(crate) prepare: Box<dyn ProgramRestorationPreparer>,
    pub(crate) same_viewing_context: bool,
}

impl RasterReference {
    pub(crate) fn capture(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        opacities: RasterOpacityDomains,
    ) -> Option<Arc<Self>> {
        Some(Arc::new(Self {
            bitmap: OpaqueRasterReference::capture(width, height, rgba).ok()?,
            opacities,
            restoration: None,
        }))
    }

    pub(crate) fn registered(
        bitmap: OpaqueRasterReference,
        opacities: RasterOpacityDomains,
        restoration: RegisteredRestoration,
    ) -> Arc<Self> {
        Arc::new(Self {
            bitmap,
            opacities,
            restoration: Some(restoration),
        })
    }
}

/// Retains the complete row-major opaque sRGB RGBA8 image. Invalid readbacks have no reference.
#[uniffi::export]
pub fn capture_raster_reference(
    width: u32,
    height: u32,
    rgba: Vec<u8>,
) -> Option<Arc<RasterReference>> {
    RasterReference::capture(width, height, rgba, Default::default())
}

#[uniffi::export]
impl RasterReference {
    /// Compare the returned field with the original viewing conditions of this capture.
    pub fn field_relation(&self, image: MaterialRasterImage) -> String {
        self.bitmap
            .field_relation(
                image.width,
                image.height,
                &image.rgba,
                self.restoration
                    .as_ref()
                    .is_some_and(|capture| capture.same_viewing_context),
            )
            .as_str()
            .into()
    }

    /// Compare the ordinary frame and retain this reference for every subsequent trial.
    pub fn start(
        self: Arc<Self>,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        has_paints: bool,
    ) -> Arc<RasterChoice> {
        let selection =
            self.bitmap
                .start_selection(width, height, &rgba, has_paints, self.opacities.clone());
        Arc::new(RasterChoice {
            reference: self,
            selection: Mutex::new(selection),
        })
    }
}

#[derive(uniffi::Object)]
pub struct RasterChoice {
    reference: Arc<RasterReference>,
    selection: Mutex<RasterSelection>,
}

impl RasterChoice {
    fn selection(&self) -> MutexGuard<'_, RasterSelection> {
        // Only Core's finite transition is mutated under this lock. Renderer callbacks run outside it.
        self.selection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

#[uniffi::export]
impl RasterChoice {
    /// Merge the selected tuple with the renderer's independent observed ports.
    pub fn opacity_trial(
        &self,
        mut observed: std::collections::HashMap<u32, f64>,
    ) -> Result<std::collections::HashMap<u32, f64>, crate::LabColorsError> {
        let mut ports = crate::program::storage(observed.len(), "opacityTrial")?;
        ports.extend(observed.drain());
        let trial = self
            .selection()
            .bind_opacity_trial(ports)
            .map_err(|error| crate::program::runtime_error(error, "opacityTrial"))?;
        observed.try_reserve(trial.len()).map_err(|_| {
            crate::LabColorsError::new("program_resource_exhausted", "opacityTrial")
        })?;
        observed.extend(trial);
        Ok(observed)
    }

    pub fn action(&self) -> String {
        self.selection().action().as_str().into()
    }

    pub fn field_relation(&self, same_viewing_context: bool) -> String {
        self.selection()
            .field_relation(same_viewing_context)
            .as_str()
            .into()
    }

    pub fn inspect(&self, width: u32, height: u32, rgba: Vec<u8>) {
        let same = self.reference.bitmap.same_field(width, height, &rgba);
        self.selection().observe(same.into());
    }

    pub fn proposal_limit(&self) {
        self.selection().observe(RasterTrial::ProposalLimit);
    }

    pub fn refused(&self, search_limit: bool) {
        self.selection().observe(if search_limit {
            RasterTrial::SearchLimit
        } else {
            RasterTrial::NotReady
        });
    }
}

/// Invert one source-over use on the supplied backdrop. A reachable paint is packed as RGB24.
#[uniffi::export]
pub fn paint_proposal(desired: Vec<u8>, backdrop: Vec<u8>, alpha: f64) -> Option<u32> {
    let [r, g, b] =
        raster_paint_proposal(desired.try_into().ok()?, backdrop.try_into().ok()?, alpha)?;
    Some(u32::from_be_bytes([0, r, g, b]))
}
