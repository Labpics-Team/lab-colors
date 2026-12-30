//! Приватный point render-граф.
//!
//! Граф владеет только физической топологией. Paint материализуется без
//! подложки; Occurrence — единственное место, где Paint применяется к Surface;
//! `surfaceFrom` лишь даёт видимому результату occurrence новую Surface-
//! идентичность. Клиентский словарь, recipe-роли и perception-утверждения сюда
//! не входят.
//!
//! Единственная операция композиции — source-over из [`crate::composition`].
//! Закрытый numeric kernel выбирает continuous-значения либо RGB8 с точными
//! сертификатами; compiled проход и порядок операций общие. `Opacity` только
//! умножает straight alpha уже материализованного Paint и никогда не композитит
//! промежуточный результат.
//!
//! Code-owned adapter представлен sealed borrowed IR и исполняется тем же
//! evaluator-ом, что результат декларативной компиляции. Структурное равенство
//! статического IR результату compiler-а закреплено proof-тестом. Compiler входит
//! в production Core: любой внутренний lowerer собирает тот же нейтральный
//! Paint/Surface/Occurrence DAG, не добавляя в физику словарь клиента.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "production physical-graph compiler lands before its Core lowerer consumer"
    )
)]

use std::collections::BTreeSet;
use std::sync::Arc;

mod certified;
mod continuous;
mod execution_cone;
mod numeric_kernel;
pub(crate) use execution_cone::{
    AppearanceConeCompilerV1, ChangedAppearanceInputsV1, CompiledAppearanceConeV1,
};
use execution_cone::{AppearanceConeWorkspaceV1, AppearanceExecutionOrderV1};
use numeric_kernel::{AppearanceNumericKernel, ByteAppearanceKernel};
pub(crate) use numeric_kernel::{
    ContinuousColorAdmissionErrorV1, ContinuousPointPaintValueV1, ContinuousSrgbV1,
};

use crate::Srgb8;
pub(crate) use crate::composition::CompositionProfileV1;

/// Непрозрачный handle атомарного Paint-входа. Число — только идентичность.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PaintInputId(u32);

impl PaintInputId {
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }
}

/// Непрозрачный handle наблюдаемого point-входа поверхности.
///
/// Он намеренно не взаимозаменяем с [`PaintInputId`]: authored Paint и
/// runtime backdrop имеют разные lifecycle и admission contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SurfaceInputPortId(u32);

impl SurfaceInputPortId {
    /// Construct one client-owned opaque surface-input identity.
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Exact transport value. It has identity semantics only.
    pub(crate) const fn value(self) -> u32 {
        self.0
    }
}

/// Непрозрачный handle входа straight alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OpacityInputId(u32);

impl OpacityInputId {
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub(crate) const fn value(self) -> u32 {
        self.0
    }
}

/// Непрозрачный handle Paint-программы.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PaintId(u32);

impl PaintId {
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub(crate) const fn value(self) -> u32 {
        self.0
    }
}

/// Непрозрачный handle наблюдаемой поверхности.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SurfaceId(u32);

impl SurfaceId {
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    pub(crate) const fn value(self) -> u32 {
        self.0
    }
}

/// Непрозрачный handle применения Paint к Surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OccurrenceId(u32);

impl OccurrenceId {
    /// Construct one client-owned opaque occurrence identity.
    pub(crate) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Exact transport value. It has identity semantics only.
    pub(crate) const fn value(self) -> u32 {
        self.0
    }
}

/// Структурная identity статической физической программы. Она описывает
/// topology/opcode/profile, а не числовые handles декларации или client ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PhysicalProgramIdentityV1 {
    InputOpacityOverSurfaceEncodedSrgb8V1,
}

/// Routing внутри одной compiled point-программы отделён от физического
/// source-over proof. Эти code-owned handles не являются client-authored ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProgramOccurrenceBindingV1 {
    occurrence: OccurrenceId,
    subject: PaintId,
    backdrop_surface: SurfaceId,
}

impl ProgramOccurrenceBindingV1 {
    pub(crate) const fn occurrence(self) -> OccurrenceId {
        self.occurrence
    }

    pub(crate) const fn subject(self) -> PaintId {
        self.subject
    }

    pub(crate) const fn backdrop_surface(self) -> SurfaceId {
        self.backdrop_surface
    }
}

/// Paint-конструкторы point-домена. Ни один вариант не знает Surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaintSpec {
    /// Атомарное encoded-sRGB8 + straight-alpha значение Paint-входа.
    Input { id: PaintId, input: PaintInputId },
    /// Модуляция straight alpha существующего Paint.
    ///
    /// Связанный scalar является множителем, а не абсолютным новым alpha.
    /// Рёбра задают порядок операций: узел вычисляет одно binary64-произведение
    /// alpha источника и связанного scalar. Перегруппировка создаёт другую
    /// численную программу; алгебраическая ассоциативность f64 не заявляется.
    /// Композиции на этом шаге нет.
    Opacity {
        id: PaintId,
        source: PaintId,
        opacity: OpacityInputId,
    },
}

impl PaintSpec {
    fn id(&self) -> PaintId {
        match self {
            Self::Input { id, .. } | Self::Opacity { id, .. } => *id,
        }
    }
}

/// Surface либо приходит извне как point-вход, либо является видимым
/// результатом объявленного occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SurfaceSpec {
    Input {
        id: SurfaceId,
        port: SurfaceInputPortId,
    },
    FromOccurrence {
        id: SurfaceId,
        occurrence: OccurrenceId,
    },
}

impl SurfaceSpec {
    fn id(&self) -> SurfaceId {
        match self {
            Self::Input { id, .. } | Self::FromOccurrence { id, .. } => *id,
        }
    }
}

/// Единственная canonical application Paint к backdrop Surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OccurrenceSpec {
    pub(crate) id: OccurrenceId,
    pub(crate) subject: PaintId,
    pub(crate) against: SurfaceId,
    pub(crate) profile: CompositionProfileV1,
}

/// Ошибки атомарной AOT-компиляции физической декларации.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CompileError {
    ResourceExhausted,
    DuplicatePaintInput {
        input: PaintInputId,
    },
    DuplicateOpacityInput {
        input: OpacityInputId,
    },
    DuplicateSurfaceInputPort {
        input: SurfaceInputPortId,
    },
    DuplicatePaint {
        paint: PaintId,
    },
    DuplicateSurface {
        surface: SurfaceId,
    },
    DuplicateOccurrence {
        occurrence: OccurrenceId,
    },
    MissingPaintInput {
        paint: PaintId,
        input: PaintInputId,
    },
    MissingPaintSource {
        paint: PaintId,
        source: PaintId,
    },
    MissingPaintOpacityInput {
        paint: PaintId,
        input: OpacityInputId,
    },
    MissingSurfaceInputPort {
        surface: SurfaceId,
        input: SurfaceInputPortId,
    },
    MissingSurfaceOccurrence {
        surface: SurfaceId,
        occurrence: OccurrenceId,
    },
    MissingOccurrencePaint {
        occurrence: OccurrenceId,
        paint: PaintId,
    },
    MissingOccurrenceBackdrop {
        occurrence: OccurrenceId,
        surface: SurfaceId,
    },
    /// Только реальные участники циклов, без зависимых от них узлов.
    PaintCycle {
        paints: Vec<PaintId>,
    },
    /// Только реальные участники циклов, разложенные по typed ID-пространствам.
    RenderCycle {
        surfaces: Vec<SurfaceId>,
        occurrences: Vec<OccurrenceId>,
    },
}

/// Ошибки admission runtime bindings. Исполнение начинается только после
/// полной проверки, поэтому частичного результата нет.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BindingError {
    DuplicatePaintInputBinding {
        input: PaintInputId,
    },
    DuplicateOpacityBinding {
        input: OpacityInputId,
    },
    DuplicateSurfaceInputBinding {
        input: SurfaceInputPortId,
    },
    MissingPaintInputBinding {
        input: PaintInputId,
    },
    MissingOpacityBinding {
        input: OpacityInputId,
    },
    MissingSurfaceInputBinding {
        input: SurfaceInputPortId,
    },
    UnexpectedPaintInputBinding {
        input: PaintInputId,
    },
    UnexpectedOpacityBinding {
        input: OpacityInputId,
    },
    UnexpectedSurfaceInputBinding {
        input: SurfaceInputPortId,
    },
    OpacityOutOfDomain {
        input: OpacityInputId,
        reason: crate::composition::OpacityAdmissionErrorV1,
    },
    /// Bindings were admitted against a different exact typed input schema.
    IncompatibleAdmittedBindings,
    /// Scratch belongs to a different physical graph shape. Reusing storage is
    /// allowed only when every typed output domain has the same cardinality.
    IncompatibleWorkspace,
    /// The physical subset belongs to another compiled graph generation.
    IncompatibleEvaluationCone,
    /// A fallible allocation needed to prepare bindings, scratch or an owned
    /// result could not be satisfied. No numeric policy limit is implied.
    ResourceExhausted,
}

/// Единственный отказ sealed point-adapter-а: невалидная authored alpha.
/// Topology/bindings не представлены во входном типе и потому не могут дать
/// runtime-ошибку.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointOpacityError {
    message: String,
}

impl PointOpacityError {
    pub(crate) fn message(&self) -> &str {
        &self.message
    }
}

/// Плоские декларации до атомарной компиляции. Порядок списков смысла не несёт.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AppearanceGraphSpec {
    paint_inputs: Vec<PaintInputId>,
    surface_input_ports: Vec<SurfaceInputPortId>,
    opacity_inputs: Vec<OpacityInputId>,
    paints: Vec<PaintSpec>,
    surfaces: Vec<SurfaceSpec>,
    occurrences: Vec<OccurrenceSpec>,
}

impl AppearanceGraphSpec {
    pub(crate) fn new(
        paint_inputs: Vec<PaintInputId>,
        surface_input_ports: Vec<SurfaceInputPortId>,
        opacity_inputs: Vec<OpacityInputId>,
        paints: Vec<PaintSpec>,
        surfaces: Vec<SurfaceSpec>,
        occurrences: Vec<OccurrenceSpec>,
    ) -> Self {
        Self {
            paint_inputs,
            surface_input_ports,
            opacity_inputs,
            paints,
            surfaces,
            occurrences,
        }
    }

    /// Канонизировать декларации, проверить каждое typed-ребро и построить два
    /// детерминированных topo: Paint DAG и совместный Surface/Occurrence DAG.
    pub(crate) fn compile(self) -> Result<CompiledAppearanceGraph, CompileError> {
        let Self {
            mut paint_inputs,
            mut surface_input_ports,
            mut opacity_inputs,
            mut paints,
            mut surfaces,
            mut occurrences,
        } = self;

        paint_inputs.sort_unstable();
        if let Some(duplicate) = adjacent_duplicate(&paint_inputs) {
            return Err(CompileError::DuplicatePaintInput { input: duplicate });
        }

        surface_input_ports.sort_unstable();
        if let Some(duplicate) = adjacent_duplicate(&surface_input_ports) {
            return Err(CompileError::DuplicateSurfaceInputPort { input: duplicate });
        }

        opacity_inputs.sort_unstable();
        if let Some(duplicate) = adjacent_duplicate(&opacity_inputs) {
            return Err(CompileError::DuplicateOpacityInput { input: duplicate });
        }

        paints.sort_unstable_by_key(PaintSpec::id);
        if let Some(duplicate) = paints
            .windows(2)
            .find(|window| window[0].id() == window[1].id())
        {
            return Err(CompileError::DuplicatePaint {
                paint: duplicate[0].id(),
            });
        }

        surfaces.sort_unstable_by_key(SurfaceSpec::id);
        if let Some(duplicate) = surfaces
            .windows(2)
            .find(|window| window[0].id() == window[1].id())
        {
            return Err(CompileError::DuplicateSurface {
                surface: duplicate[0].id(),
            });
        }

        occurrences.sort_unstable_by_key(|occurrence| occurrence.id);
        if let Some(duplicate) = occurrences
            .windows(2)
            .find(|window| window[0].id == window[1].id)
        {
            return Err(CompileError::DuplicateOccurrence {
                occurrence: duplicate[0].id,
            });
        }

        let has_paint_input = |id: PaintInputId| paint_inputs.binary_search(&id).is_ok();
        let has_surface_input =
            |id: SurfaceInputPortId| surface_input_ports.binary_search(&id).is_ok();
        let has_opacity = |id: OpacityInputId| opacity_inputs.binary_search(&id).is_ok();
        let paint_index = |id: PaintId| paints.binary_search_by_key(&id, PaintSpec::id).ok();
        let surface_index =
            |id: SurfaceId| surfaces.binary_search_by_key(&id, SurfaceSpec::id).ok();
        let occurrence_index = |id: OccurrenceId| {
            occurrences
                .binary_search_by_key(&id, |occurrence| occurrence.id)
                .ok()
        };

        for paint in &paints {
            match *paint {
                PaintSpec::Input { id, input } => {
                    if !has_paint_input(input) {
                        return Err(CompileError::MissingPaintInput { paint: id, input });
                    }
                }
                PaintSpec::Opacity {
                    id,
                    source,
                    opacity,
                } => {
                    if paint_index(source).is_none() {
                        return Err(CompileError::MissingPaintSource { paint: id, source });
                    }
                    if !has_opacity(opacity) {
                        return Err(CompileError::MissingPaintOpacityInput {
                            paint: id,
                            input: opacity,
                        });
                    }
                }
            }
        }

        for surface in &surfaces {
            match *surface {
                SurfaceSpec::Input { id, port } => {
                    if !has_surface_input(port) {
                        return Err(CompileError::MissingSurfaceInputPort {
                            surface: id,
                            input: port,
                        });
                    }
                }
                SurfaceSpec::FromOccurrence { id, occurrence } => {
                    if occurrence_index(occurrence).is_none() {
                        return Err(CompileError::MissingSurfaceOccurrence {
                            surface: id,
                            occurrence,
                        });
                    }
                }
            }
        }

        for occurrence in &occurrences {
            if paint_index(occurrence.subject).is_none() {
                return Err(CompileError::MissingOccurrencePaint {
                    occurrence: occurrence.id,
                    paint: occurrence.subject,
                });
            }
            if surface_index(occurrence.against).is_none() {
                return Err(CompileError::MissingOccurrenceBackdrop {
                    occurrence: occurrence.id,
                    surface: occurrence.against,
                });
            }
        }

        let paint_dependencies: Vec<Option<usize>> = paints
            .iter()
            .map(|paint| match *paint {
                PaintSpec::Input { .. } => None,
                PaintSpec::Opacity { source, .. } => paint_index(source),
            })
            .collect();
        let paint_keys: Vec<PaintId> = paints.iter().map(PaintSpec::id).collect();
        let paint_topo =
            canonical_functional_topology(&paint_keys, &paint_dependencies).map_err(|members| {
                CompileError::PaintCycle {
                    paints: members.into_iter().map(|index| paint_keys[index]).collect(),
                }
            })?;

        let surface_count = surfaces.len();
        let mut render_keys: Vec<RenderKey> = surfaces
            .iter()
            .map(|surface| RenderKey::Surface(surface.id()))
            .collect();
        render_keys.extend(
            occurrences
                .iter()
                .map(|occurrence| RenderKey::Occurrence(occurrence.id)),
        );
        let mut render_dependencies: Vec<Option<usize>> = surfaces
            .iter()
            .map(|surface| match *surface {
                SurfaceSpec::Input { .. } => None,
                SurfaceSpec::FromOccurrence { occurrence, .. } => {
                    occurrence_index(occurrence).map(|index| surface_count + index)
                }
            })
            .collect();
        render_dependencies.extend(
            occurrences
                .iter()
                .map(|occurrence| surface_index(occurrence.against)),
        );
        let render_topo_indices = canonical_functional_topology(&render_keys, &render_dependencies)
            .map_err(|members| {
                let mut cyclic_surfaces = Vec::new();
                let mut cyclic_occurrences = Vec::new();
                for index in members {
                    if index < surface_count {
                        cyclic_surfaces.push(surfaces[index].id());
                    } else {
                        cyclic_occurrences.push(occurrences[index - surface_count].id);
                    }
                }
                cyclic_surfaces.sort_unstable();
                cyclic_occurrences.sort_unstable();
                CompileError::RenderCycle {
                    surfaces: cyclic_surfaces,
                    occurrences: cyclic_occurrences,
                }
            })?;
        let render_topo: Vec<_> = render_topo_indices
            .into_iter()
            .map(|index| {
                if index < surface_count {
                    RenderNode::Surface(index)
                } else {
                    RenderNode::Occurrence(index - surface_count)
                }
            })
            .collect();

        let mut compiled_paints = Vec::with_capacity(paints.len());
        for paint in &paints {
            compiled_paints.push(match *paint {
                PaintSpec::Input { id, input } => CompiledPaintSpec::Input {
                    id,
                    input_index: paint_inputs
                        .binary_search(&input)
                        .map_err(|_| CompileError::MissingPaintInput { paint: id, input })?,
                },
                PaintSpec::Opacity {
                    id,
                    source,
                    opacity,
                } => CompiledPaintSpec::Opacity {
                    id,
                    source: paint_index(source)
                        .ok_or(CompileError::MissingPaintSource { paint: id, source })?,
                    opacity_index: opacity_inputs.binary_search(&opacity).map_err(|_| {
                        CompileError::MissingPaintOpacityInput {
                            paint: id,
                            input: opacity,
                        }
                    })?,
                },
            });
        }
        let mut compiled_surfaces = Vec::with_capacity(surfaces.len());
        for surface in &surfaces {
            compiled_surfaces.push(match *surface {
                SurfaceSpec::Input { id, port } => CompiledSurfaceSpec::Input {
                    id,
                    port_index: surface_input_ports.binary_search(&port).map_err(|_| {
                        CompileError::MissingSurfaceInputPort {
                            surface: id,
                            input: port,
                        }
                    })?,
                },
                SurfaceSpec::FromOccurrence { id, occurrence } => {
                    CompiledSurfaceSpec::FromOccurrence {
                        id,
                        occurrence: occurrence_index(occurrence).ok_or(
                            CompileError::MissingSurfaceOccurrence {
                                surface: id,
                                occurrence,
                            },
                        )?,
                    }
                }
            });
        }
        // Collapse the validated opacity chains once. A repeated application
        // reads the same pigment input regardless of the number of coats.
        let mut paint_roots = paint_dependencies;
        for &paint in &paint_topo {
            if let Some(parent) = paint_roots[paint] {
                paint_roots[paint] = Some(paint_roots[parent].unwrap_or(parent));
            }
        }
        let mut compiled_occurrences: Vec<_> = occurrences
            .iter()
            .map(|occurrence| {
                let subject = paint_index(occurrence.subject)
                    .unwrap_or_else(|| unreachable!("paint links were validated"));
                let PaintSpec::Input {
                    input: source_input,
                    ..
                } = paints[paint_roots[subject].unwrap_or(subject)]
                else {
                    unreachable!("a validated paint chain begins at an input")
                };
                CompiledOccurrenceSpec {
                    id: occurrence.id,
                    subject_id: occurrence.subject,
                    subject,
                    source_input,
                    against_id: occurrence.against,
                    against: surface_index(occurrence.against)
                        .unwrap_or_else(|| unreachable!("surface links were validated")),
                    profile: occurrence.profile,
                    raster_precision: false,
                    consumed_downstream: false,
                }
            })
            .collect();
        // Терминальность — свойство неизменяемого графа. Один проход
        // закрепляет её для всех будущих presentation roots.
        for index in 0..compiled_occurrences.len() {
            let against = compiled_occurrences[index].against;
            if let CompiledSurfaceSpec::FromOccurrence { occurrence, .. } =
                compiled_surfaces[against]
            {
                compiled_occurrences[occurrence].consumed_downstream = true;
            }
        }

        let execution_order = AppearanceExecutionOrderV1::new(
            &paint_topo,
            &render_topo,
            AppearanceWorkspaceShape {
                paints: compiled_paints.len(),
                surfaces: compiled_surfaces.len(),
                occurrences: compiled_occurrences.len(),
            },
            &compiled_surfaces,
            &compiled_occurrences,
        )
        .map_err(|_| CompileError::ResourceExhausted)?;
        let mut graph = CompiledAppearanceGraph {
            instance: Arc::new(()),
            paint_inputs,
            surface_input_ports,
            opacity_inputs,
            paints: compiled_paints,
            surfaces: compiled_surfaces,
            occurrences: compiled_occurrences,
            paint_topo,
            render_topo,
            rgb_box_endpoints: false,
            execution_order,
        };
        graph.rgb_box_endpoints = graph.calculate_rgb_box_endpoint_support();
        Ok(graph)
    }
}

fn adjacent_duplicate<T: Copy + Eq>(sorted: &[T]) -> Option<T> {
    sorted
        .windows(2)
        .find(|window| window[0] == window[1])
        .map(|window| window[0])
}

/// Topo для functional dependency graph: каждый узел имеет не более одной
/// зависимости. При цикле возвращает только его реальные узлы, а не весь
/// заблокированный Kahn-остаток.
fn canonical_functional_topology<K: Copy + Ord>(
    keys: &[K],
    dependencies: &[Option<usize>],
) -> Result<Vec<usize>, Vec<usize>> {
    debug_assert_eq!(keys.len(), dependencies.len());
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); keys.len()];
    let mut pending: Vec<usize> = vec![0; keys.len()];
    for (node, dependency) in dependencies.iter().enumerate() {
        if let Some(dependency) = dependency {
            dependents[*dependency].push(node);
            pending[node] = 1;
        }
    }
    let mut ready: BTreeSet<(K, usize)> = keys
        .iter()
        .copied()
        .enumerate()
        .filter(|(index, _)| pending[*index] == 0)
        .map(|(index, key)| (key, index))
        .collect();
    let mut topo = Vec::with_capacity(keys.len());
    while let Some((_, node)) = ready.pop_first() {
        topo.push(node);
        for &dependent in &dependents[node] {
            pending[dependent] -= 1;
            if pending[dependent] == 0 {
                ready.insert((keys[dependent], dependent));
            }
        }
    }
    if topo.len() == keys.len() {
        Ok(topo)
    } else {
        Err(functional_cycle_members(dependencies))
    }
}

/// Итеративный functional-cycle detector: O(V), без риска переполнить стек на
/// большом входе и без ложного включения деревьев, ведущих в цикл.
fn functional_cycle_members(dependencies: &[Option<usize>]) -> Vec<usize> {
    const UNSEEN: u8 = 0;
    const ACTIVE: u8 = 1;
    const DONE: u8 = 2;

    let mut state = vec![UNSEEN; dependencies.len()];
    let mut position = vec![usize::MAX; dependencies.len()];
    let mut cycles = Vec::new();
    for start in 0..dependencies.len() {
        if state[start] != UNSEEN {
            continue;
        }
        let mut path = Vec::new();
        let mut current = Some(start);
        while let Some(node) = current {
            match state[node] {
                UNSEEN => {
                    state[node] = ACTIVE;
                    position[node] = path.len();
                    path.push(node);
                    current = dependencies[node];
                }
                ACTIVE => {
                    let cycle_start = position[node];
                    if cycle_start != usize::MAX {
                        cycles.extend_from_slice(&path[cycle_start..]);
                    }
                    break;
                }
                DONE => break,
                _ => unreachable!("cycle detector has a closed state set"),
            }
        }
        for node in path {
            state[node] = DONE;
            position[node] = usize::MAX;
        }
    }
    cycles.sort_unstable();
    cycles.dedup();
    cycles
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum RenderKey {
    Surface(SurfaceId),
    Occurrence(OccurrenceId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RenderNode {
    Surface(usize),
    Occurrence(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CompiledPaintSpec {
    Input {
        id: PaintId,
        input_index: usize,
    },
    Opacity {
        id: PaintId,
        source: usize,
        opacity_index: usize,
    },
}

impl CompiledPaintSpec {
    const fn id(&self) -> PaintId {
        match self {
            Self::Input { id, .. } | Self::Opacity { id, .. } => *id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CompiledSurfaceSpec {
    Input { id: SurfaceId, port_index: usize },
    FromOccurrence { id: SurfaceId, occurrence: usize },
}

impl CompiledSurfaceSpec {
    fn id(&self) -> SurfaceId {
        match self {
            Self::Input { id, .. } | Self::FromOccurrence { id, .. } => *id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompiledOccurrenceSpec {
    id: OccurrenceId,
    subject_id: PaintId,
    subject: usize,
    source_input: PaintInputId,
    against_id: SurfaceId,
    against: usize,
    profile: CompositionProfileV1,
    raster_precision: bool,
    consumed_downstream: bool,
}

/// Cold-bound canonical Paint position for allocation-free repeated lookup.
///
/// Both fields are private to this module: callers can obtain a slot only from
/// a compiled graph and cannot forge a raw ordinal. The retained nominal ID is
/// checked again by every evaluation view before the ordinal is dereferenced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CompiledPaintSlotV1 {
    index: usize,
    id: PaintId,
}

impl CompiledPaintSlotV1 {
    pub(crate) const fn id(self) -> PaintId {
        self.id
    }
}

/// Cold-bound canonical Paint-input position used by finite Program targets.
/// The nominal ID is retained and rechecked on every overwrite. This rejects
/// stale or mismatched index/ID pairs, but does not claim graph-instance
/// identity when two graphs have the same canonical input at that position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CompiledPaintInputSlotV1 {
    index: usize,
    id: PaintInputId,
}

/// Cold-bound canonical Occurrence position for allocation-free repeated
/// lookup. As with [`CompiledPaintSlotV1`], construction remains sealed inside
/// the compiled appearance graph and every use revalidates the exact ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct CompiledOccurrenceSlotV1 {
    index: usize,
    id: OccurrenceId,
}

/// Версионированное правило контрфактического отсутствия для одной
/// моделируемой целевой точки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointOccurrenceAbsenceReleaseV1 {
    /// Заменить результат целевого `Occurrence` его уже вычисленной подложкой,
    /// затем повторить все неизменённые downstream-`Occurrence` и квантование.
    BypassOwnBackdropV1,
}

/// Созданное компилятором полномочие терминального корня. Один `OccurrenceId`
/// не разрешает утверждать финальный моделируемый результат.
#[derive(Debug, Clone)]
pub(crate) struct CompiledPointPresentationRootV1 {
    graph_instance: Arc<()>,
    terminal: CompiledOccurrenceSlotV1,
}

impl CompiledPointPresentationRootV1 {
    pub(crate) const fn terminal(&self) -> OccurrenceId {
        self.terminal.id
    }
}

/// Однозначный путь предков от цели к корню, доказанный на холодной границе
/// компилятора.
#[derive(Debug, Clone)]
pub(crate) struct CompiledPointPresentationPathV1 {
    graph_instance: Arc<()>,
    target: OccurrenceId,
    root: OccurrenceId,
    occurrences: Box<[CompiledOccurrenceSlotV1]>,
}

impl CompiledPointPresentationPathV1 {
    pub(crate) const fn target(&self) -> OccurrenceId {
        self.target
    }

    pub(crate) const fn root(&self) -> OccurrenceId {
        self.root
    }

    pub(crate) const fn len(&self) -> usize {
        self.occurrences.len()
    }

    pub(crate) fn belongs_to(&self, graph: &CompiledAppearanceGraph) -> bool {
        Arc::ptr_eq(&self.graph_instance, &graph.instance)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointPresentationPathErrorV1 {
    MissingRoot,
    MissingTarget,
    RootConsumedDownstream,
    TargetOutsideRootAncestry,
    IncompatibleRoot,
    ResourceExhausted,
    InternalInvariant,
}

/// Типизированный отказ до начала точного контрфакта точки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointOccurrenceAbsenceReplayErrorV1 {
    /// В плоском буфере вызывающей стороны нет места для полного пересчёта.
    InsufficientCapacity,
    /// Результат вычисления и созданный компилятором путь принадлежат разным графам.
    IncompatibleEvaluation,
}

/// Канонический compiled IR с индексными ссылками: после проверки bindings
/// исполнение самих Paint/Surface/Occurrence узлов линейно по их числу.
///
/// Graph намеренно не реализует `Clone` и value equality: его instance-token
/// является compiler-owned authority, а не частью сравнимого содержимого.
#[derive(Debug)]
pub(crate) struct CompiledAppearanceGraph {
    instance: Arc<()>,
    paint_inputs: Vec<PaintInputId>,
    surface_input_ports: Vec<SurfaceInputPortId>,
    opacity_inputs: Vec<OpacityInputId>,
    paints: Vec<CompiledPaintSpec>,
    surfaces: Vec<CompiledSurfaceSpec>,
    occurrences: Vec<CompiledOccurrenceSpec>,
    paint_topo: Vec<usize>,
    render_topo: Vec<RenderNode>,
    rgb_box_endpoints: bool,
    execution_order: AppearanceExecutionOrderV1,
}

pub(crate) mod raster_paints;

/// Borrowed runtime-представление уже проверенного compiled IR. Оно отделяет
/// исполнение от compiler-а, а статическим внутренним adapter-ам — исполнять
/// заранее доказанную топологию без повторной компиляции.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompiledInputSchema<'a> {
    paint_inputs: &'a [PaintInputId],
    surface_input_ports: &'a [SurfaceInputPortId],
    opacity_inputs: &'a [OpacityInputId],
}

impl<'a> CompiledInputSchema<'a> {
    const fn new(
        paint_inputs: &'a [PaintInputId],
        surface_input_ports: &'a [SurfaceInputPortId],
        opacity_inputs: &'a [OpacityInputId],
    ) -> Self {
        Self {
            paint_inputs,
            surface_input_ports,
            opacity_inputs,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CompiledAppearanceProgram<'a> {
    paint_inputs: &'a [PaintInputId],
    surface_input_ports: &'a [SurfaceInputPortId],
    opacity_inputs: &'a [OpacityInputId],
    paints: &'a [CompiledPaintSpec],
    surfaces: &'a [CompiledSurfaceSpec],
    occurrences: &'a [CompiledOccurrenceSpec],
    paint_topo: &'a [usize],
    render_topo: &'a [RenderNode],
}

impl<'a> CompiledAppearanceProgram<'a> {
    fn backdrop_indices(self, slot: CompiledOccurrenceSlotV1) -> impl Iterator<Item = usize> + 'a {
        let start = self
            .occurrences
            .get(slot.index)
            .filter(|occurrence| occurrence.id == slot.id)
            .map(|_| slot.index);
        std::iter::successors(start, move |&index| {
            match self.surfaces[self.occurrences[index].against] {
                CompiledSurfaceSpec::Input { .. } => None,
                CompiledSurfaceSpec::FromOccurrence { occurrence, .. } => Some(occurrence),
            }
        })
        .skip(1)
    }

    /// Создаёт view только из IR, уже доказанно эквивалентного результату
    /// `AppearanceGraphSpec::compile`. Static adapter обязан защищать это
    /// равенство characterization-тестом.
    const fn from_validated_parts(
        inputs: CompiledInputSchema<'a>,
        paints: &'a [CompiledPaintSpec],
        surfaces: &'a [CompiledSurfaceSpec],
        occurrences: &'a [CompiledOccurrenceSpec],
        paint_topo: &'a [usize],
        render_topo: &'a [RenderNode],
    ) -> Self {
        Self {
            paint_inputs: inputs.paint_inputs,
            surface_input_ports: inputs.surface_input_ports,
            opacity_inputs: inputs.opacity_inputs,
            paints,
            surfaces,
            occurrences,
            paint_topo,
            render_topo,
        }
    }
}

const POINT_PAINT_INPUT: PaintInputId = PaintInputId::new(0);
const POINT_CONTEXT: SurfaceInputPortId = SurfaceInputPortId::new(0);
const POINT_OPACITY: OpacityInputId = OpacityInputId::new(0);
const POINT_SOLID_PAINT: PaintId = PaintId::new(0);
const POINT_OPACITY_PAINT: PaintId = PaintId::new(1);
const POINT_CONTEXT_SURFACE: SurfaceId = SurfaceId::new(0);
const POINT_DERIVED_SURFACE: SurfaceId = SurfaceId::new(1);
const POINT_OCCURRENCE: OccurrenceId = OccurrenceId::new(0);

const POINT_PAINT_INPUTS: [PaintInputId; 1] = [POINT_PAINT_INPUT];
const POINT_SURFACE_INPUT_PORTS: [SurfaceInputPortId; 1] = [POINT_CONTEXT];
const POINT_OPACITY_INPUTS: [OpacityInputId; 1] = [POINT_OPACITY];
const POINT_PAINTS: [CompiledPaintSpec; 2] = [
    CompiledPaintSpec::Input {
        id: POINT_SOLID_PAINT,
        input_index: 0,
    },
    CompiledPaintSpec::Opacity {
        id: POINT_OPACITY_PAINT,
        source: 0,
        opacity_index: 0,
    },
];
const POINT_SURFACES: [CompiledSurfaceSpec; 2] = [
    CompiledSurfaceSpec::Input {
        id: POINT_CONTEXT_SURFACE,
        port_index: 0,
    },
    CompiledSurfaceSpec::FromOccurrence {
        id: POINT_DERIVED_SURFACE,
        occurrence: 0,
    },
];
const POINT_OCCURRENCES: [CompiledOccurrenceSpec; 1] = [CompiledOccurrenceSpec {
    id: POINT_OCCURRENCE,
    subject_id: POINT_OPACITY_PAINT,
    subject: 1,
    source_input: POINT_PAINT_INPUT,
    against_id: POINT_CONTEXT_SURFACE,
    against: 0,
    profile: CompositionProfileV1::EncodedSrgb8SourceOverV1,
    raster_precision: false,
    consumed_downstream: false,
}];
const POINT_PAINT_TOPO: [usize; 2] = [0, 1];
const POINT_RENDER_TOPO: [RenderNode; 3] = [
    RenderNode::Surface(0),
    RenderNode::Occurrence(0),
    RenderNode::Surface(1),
];
const POINT_OPACITY_OVER_SURFACE_V1: CompiledAppearanceProgram<'static> =
    CompiledAppearanceProgram::from_validated_parts(
        CompiledInputSchema::new(
            &POINT_PAINT_INPUTS,
            &POINT_SURFACE_INPUT_PORTS,
            &POINT_OPACITY_INPUTS,
        ),
        &POINT_PAINTS,
        &POINT_SURFACES,
        &POINT_OCCURRENCES,
        &POINT_PAINT_TOPO,
        &POINT_RENDER_TOPO,
    );

/// Sealed adapter минимального point-program. Он принимает только физические
/// значения; topology и индексные ссылки нельзя собрать за пределами модуля.
pub(crate) struct PointOpacityOverSurfaceV1;

impl PointOpacityOverSurfaceV1 {
    pub(crate) const fn physical_identity() -> PhysicalProgramIdentityV1 {
        PhysicalProgramIdentityV1::InputOpacityOverSurfaceEncodedSrgb8V1
    }

    pub(crate) const fn composition_profile() -> CompositionProfileV1 {
        CompositionProfileV1::EncodedSrgb8SourceOverV1
    }

    pub(crate) fn evaluate(
        source: [u8; 3],
        opacity: f64,
        backdrop: [u8; 3],
    ) -> Result<ResolvedOccurrence, PointOpacityError> {
        let opacity =
            crate::composition::AdmittedOpacityV1::new(opacity).map_err(|_| PointOpacityError {
                message: format!("alpha вне конечного [0,1]: {opacity}"),
            })?;
        Ok(Self::evaluate_value(source, opacity, backdrop))
    }

    /// Исполнение после typed admission alpha. Этим входом final recheck
    /// исключает невозможную повторную numeric validation и stringly error.
    pub(crate) fn evaluate_admitted(
        source: [u8; 3],
        opacity: crate::composition::AdmittedOpacityV1,
        backdrop: [u8; 3],
    ) -> ResolvedOccurrence {
        Self::evaluate_value(source, opacity, backdrop)
    }

    fn evaluate_value(
        source: [u8; 3],
        opacity: crate::composition::AdmittedOpacityV1,
        backdrop: [u8; 3],
    ) -> ResolvedOccurrence {
        let mut paints = [None; 2];
        let mut surfaces = [None; 2];
        let mut occurrences = [None; 1];
        POINT_OPACITY_OVER_SURFACE_V1.execute_into::<ByteAppearanceKernel, _, _, _>(
            |input_index| {
                debug_assert_eq!(input_index, 0);
                EncodedPointPaintValueV1::opaque(Srgb8::new(source))
            },
            |port_index| {
                debug_assert_eq!(port_index, 0);
                Srgb8::new(backdrop)
            },
            |opacity_index| {
                debug_assert_eq!(opacity_index, 0);
                opacity
            },
            &mut paints,
            &mut surfaces,
            &mut occurrences,
        );
        occurrences[0].unwrap_or_else(|| unreachable!())
    }
}

#[cfg(test)]
pub(crate) fn point_opacity_over_surface_declarative_spec() -> AppearanceGraphSpec {
    AppearanceGraphSpec::new(
        POINT_PAINT_INPUTS.to_vec(),
        POINT_SURFACE_INPUT_PORTS.to_vec(),
        POINT_OPACITY_INPUTS.to_vec(),
        vec![
            PaintSpec::Input {
                id: POINT_SOLID_PAINT,
                input: POINT_PAINT_INPUT,
            },
            PaintSpec::Opacity {
                id: POINT_OPACITY_PAINT,
                source: POINT_SOLID_PAINT,
                opacity: POINT_OPACITY,
            },
        ],
        vec![
            SurfaceSpec::Input {
                id: POINT_CONTEXT_SURFACE,
                port: POINT_CONTEXT,
            },
            SurfaceSpec::FromOccurrence {
                id: POINT_DERIVED_SURFACE,
                occurrence: POINT_OCCURRENCE,
            },
        ],
        vec![OccurrenceSpec {
            id: POINT_OCCURRENCE,
            subject: POINT_OPACITY_PAINT,
            against: POINT_CONTEXT_SURFACE,
            profile: CompositionProfileV1::EncodedSrgb8SourceOverV1,
        }],
    )
}

#[cfg(test)]
pub(crate) fn point_program_matches(compiled: &CompiledAppearanceGraph) -> bool {
    compiled.matches_program(POINT_OPACITY_OVER_SURFACE_V1)
}

/// Runtime bindings одного атомарного evaluate.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AppearanceBindings {
    paint_inputs: Vec<(PaintInputId, EncodedPointPaintValueV1)>,
    surfaces: Vec<(SurfaceInputPortId, Srgb8)>,
    opacities: Vec<(OpacityInputId, f64)>,
}

impl AppearanceBindings {
    pub(crate) fn new(
        mut paint_inputs: Vec<(PaintInputId, EncodedPointPaintValueV1)>,
        mut surfaces: Vec<(SurfaceInputPortId, Srgb8)>,
        mut opacities: Vec<(OpacityInputId, f64)>,
    ) -> Self {
        paint_inputs.sort_unstable_by_key(|(id, _)| *id);
        surfaces.sort_unstable_by_key(|(id, _)| *id);
        opacities.sort_unstable_by_key(|(id, _)| *id);
        Self {
            paint_inputs,
            surfaces,
            opacities,
        }
    }
}

/// Один раз полностью проверенные runtime bindings в typed physical domain.
///
/// IDs остаются рядом со значениями: это позволяет fail-closed отвергнуть
/// случайное применение bindings к другому compiled input schema. Значения
/// alpha уже представлены [`crate::composition::AdmittedOpacityV1`], поэтому
/// steady-state evaluate не повторяет numeric admission.
#[derive(Debug)]
pub(crate) struct AdmittedAppearanceBindings {
    graph_instance: Option<Arc<()>>,
    paint_inputs: Vec<(PaintInputId, EncodedPointPaintValueV1)>,
    surfaces: Vec<(SurfaceInputPortId, Srgb8)>,
    opacities: Vec<(OpacityInputId, crate::composition::AdmittedOpacityV1)>,
}

impl PartialEq for AdmittedAppearanceBindings {
    fn eq(&self, other: &Self) -> bool {
        self.paint_inputs == other.paint_inputs
            && self.surfaces == other.surfaces
            && self.opacities == other.opacities
    }
}

impl Eq for AdmittedAppearanceBindings {}

impl AdmittedAppearanceBindings {
    /// Fallibly duplicate one fully admitted value for an independent Session.
    ///
    /// An ordinary [`Clone`] can abort the process on allocation failure. The
    /// runtime attachment boundary uses this method so resource exhaustion is
    /// returned before a partially prepared Session can escape.
    pub(crate) fn try_clone_v1(&self) -> Result<Self, BindingError> {
        fn copy_vec<T: Copy>(source: &[T]) -> Result<Vec<T>, BindingError> {
            let mut copied = Vec::new();
            copied
                .try_reserve_exact(source.len())
                .map_err(|_| BindingError::ResourceExhausted)?;
            copied.extend_from_slice(source);
            Ok(copied)
        }

        Ok(Self {
            graph_instance: self.graph_instance.clone(),
            paint_inputs: copy_vec(&self.paint_inputs)?,
            surfaces: copy_vec(&self.surfaces)?,
            opacities: copy_vec(&self.opacities)?,
        })
    }

    /// Overwrite the complete canonical Surface-input slice from one borrowed
    /// value source.
    ///
    /// The exact typed schema is checked in full before `value_at` can run or
    /// any admitted value can change. After that O(N) preflight, `value_at` is
    /// called exactly once per canonical input and every destination value is
    /// overwritten exactly once. Neither pass needs lookup or allocation.
    #[cfg(test)]
    pub(crate) fn overwrite_surface_inputs_canonical(
        &mut self,
        expected_inputs: impl IntoIterator<Item = SurfaceInputPortId>,
        mut value_at: impl FnMut(usize) -> Srgb8,
    ) -> Result<(), BindingError> {
        self.validate_surface_input_schema(expected_inputs)?;

        for (index, (_, value)) in self.surfaces.iter_mut().enumerate() {
            *value = value_at(index);
        }
        Ok(())
    }

    fn validate_surface_input_schema(
        &self,
        expected_inputs: impl IntoIterator<Item = SurfaceInputPortId>,
    ) -> Result<(), BindingError> {
        if !expected_inputs
            .into_iter()
            .eq(self.surfaces.iter().map(|(input, _)| *input))
        {
            return Err(BindingError::IncompatibleAdmittedBindings);
        }
        Ok(())
    }

    /// Overwrite one prebound finite-target input without lookup or allocation.
    /// The canonical index and nominal ID must both match before mutation.
    pub(crate) fn overwrite_paint_input_at(
        &mut self,
        slot: CompiledPaintInputSlotV1,
        value: EncodedPointPaintValueV1,
    ) -> Result<(), BindingError> {
        let Some((bound, destination)) = self.paint_inputs.get_mut(slot.index) else {
            return Err(BindingError::IncompatibleAdmittedBindings);
        };
        if *bound != slot.id {
            return Err(BindingError::IncompatibleAdmittedBindings);
        }
        *destination = value;
        Ok(())
    }

    /// Canonical position of a prebound target in this admitted binding set.
    pub(crate) fn paint_input_index(&self, slot: CompiledPaintInputSlotV1) -> Option<usize> {
        self.paint_input_at(slot).map(|_| slot.index)
    }

    /// Читает одно заранее связанное значение Target без поиска и аллокации.
    ///
    /// Slot минтит тот же compiled graph, которому принадлежат bindings.
    /// Проверка ordinal и номинального ID не даёт evidence прочитать значение
    /// через slot чужого поколения.
    pub(crate) fn paint_input_at(
        &self,
        slot: CompiledPaintInputSlotV1,
    ) -> Option<EncodedPointPaintValueV1> {
        let (bound, value) = self.paint_inputs.get(slot.index)?;
        (*bound == slot.id).then_some(*value)
    }

    /// Borrow atomic admitted Paint inputs in the compiled canonical order.
    /// Numeric interpretations may lift these values without repeating source
    /// selection or splitting the declared (RGB, alpha) pair.
    pub(crate) fn paint_inputs_canonical(&self) -> &[(PaintInputId, EncodedPointPaintValueV1)] {
        &self.paint_inputs
    }

    /// Borrow the admitted Surface-input slice in its exact canonical order.
    pub(crate) fn surface_inputs_canonical(
        &self,
    ) -> impl ExactSizeIterator<Item = (SurfaceInputPortId, Srgb8)> + '_ {
        self.surfaces.iter().copied()
    }

    pub(crate) fn set_opacity(
        &mut self,
        input: OpacityInputId,
        value: crate::composition::AdmittedOpacityV1,
    ) -> Result<(), BindingError> {
        let index = self
            .opacities
            .binary_search_by_key(&input, |(bound, _)| *bound)
            .map_err(|_| BindingError::UnexpectedOpacityBinding { input })?;
        self.opacities[index].1 = value;
        Ok(())
    }

    pub(crate) fn opacity_bits(&self, input: OpacityInputId) -> Option<u64> {
        self.opacities
            .binary_search_by_key(&input, |(bound, _)| *bound)
            .ok()
            .map(|index| self.opacities[index].1.bits())
    }

    fn matches_schema(&self, schema: CompiledInputSchema<'_>) -> bool {
        schema.paint_inputs.len() == self.paint_inputs.len()
            && schema.surface_input_ports.len() == self.surfaces.len()
            && schema.opacity_inputs.len() == self.opacities.len()
            && schema
                .paint_inputs
                .iter()
                .zip(&self.paint_inputs)
                .all(|(declared, (bound, _))| declared == bound)
            && schema
                .surface_input_ports
                .iter()
                .zip(&self.surfaces)
                .all(|(declared, (bound, _))| declared == bound)
            && schema
                .opacity_inputs
                .iter()
                .zip(&self.opacities)
                .all(|(declared, (bound, _))| declared == bound)
    }
}

/// ID-free атомарное значение encoded point Paint.
///
/// Источник и straight alpha изменяются только вместе: это не позволяет solver-у
/// создать не объявленную клиентом декартову комбинацию двух независимых осей.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PointPaintValueV1<C> {
    source: C,
    opacity: crate::composition::AdmittedOpacityV1,
}

pub(crate) type EncodedPointPaintValueV1 = PointPaintValueV1<Srgb8>;

impl<C: Copy> PointPaintValueV1<C> {
    pub(crate) const fn from_admitted(
        source: C,
        opacity: crate::composition::AdmittedOpacityV1,
    ) -> Self {
        Self { source, opacity }
    }

    pub(crate) const fn opaque(source: C) -> Self {
        Self::from_admitted(source, crate::composition::AdmittedOpacityV1::OPAQUE)
    }

    pub(crate) const fn source(self) -> C {
        self.source
    }

    pub(crate) const fn opacity(self) -> crate::composition::AdmittedOpacityV1 {
        self.opacity
    }

    pub(crate) const fn opacity_bits(self) -> u64 {
        self.opacity.bits()
    }
}

/// Материализованный encoded point Paint вне зависимости от стадии владения.
///
/// Graph materialization и downstream recheck разделяют это одно физическое
/// значение. Тип alpha делает повторную admission перед каждым occurrence
/// невозможной; его биты без потерь переходят в certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PointPaintV1<C> {
    id: PaintId,
    source: C,
    opacity: crate::composition::AdmittedOpacityV1,
}

pub(crate) type EncodedPointPaintV1 = PointPaintV1<Srgb8>;

impl<C: Copy> PointPaintV1<C> {
    fn with_material(self, id: PaintId, alpha: crate::composition::AdmittedOpacityV1) -> Self {
        let value = self.value();
        Self::from_value(
            id,
            PointPaintValueV1::from_admitted(value.source(), value.opacity().multiply(alpha)),
        )
    }

    pub(crate) const fn from_value(id: PaintId, value: PointPaintValueV1<C>) -> Self {
        Self {
            id,
            source: value.source(),
            opacity: value.opacity(),
        }
    }

    pub(crate) const fn id(self) -> PaintId {
        self.id
    }

    pub(crate) const fn source(self) -> C {
        self.source
    }

    pub(crate) const fn opacity(self) -> crate::composition::AdmittedOpacityV1 {
        self.opacity
    }

    pub(crate) const fn opacity_bits(self) -> u64 {
        self.opacity.bits()
    }

    pub(crate) const fn value(self) -> PointPaintValueV1<C> {
        PointPaintValueV1::from_admitted(self.source, self.opacity)
    }
}

/// Replayable exact point-composite certificate. Он доказывает только
/// заявленную математическую операцию, не readability и не browser pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SourceOverCertificateV1 {
    profile: CompositionProfileV1,
    subject_rgb: [u8; 3],
    subject_opacity: crate::composition::AdmittedOpacityV1,
    backdrop_rgb: [u8; 3],
    output_rgb: [u8; 3],
}

impl SourceOverCertificateV1 {
    pub(crate) fn compose(
        profile: CompositionProfileV1,
        subject_rgb: [u8; 3],
        subject_opacity: crate::composition::AdmittedOpacityV1,
        backdrop_rgb: [u8; 3],
    ) -> Self {
        Self {
            profile,
            subject_rgb,
            subject_opacity,
            backdrop_rgb,
            output_rgb: profile.composite(subject_rgb, subject_opacity, backdrop_rgb),
        }
    }

    /// Replay the exact code-owned composition law certified by this value.
    #[cfg(test)]
    pub(crate) fn replay(&self) -> [u8; 3] {
        self.profile
            .composite(self.subject_rgb, self.subject_opacity, self.backdrop_rgb)
    }

    pub(crate) const fn profile(&self) -> CompositionProfileV1 {
        self.profile
    }

    pub(crate) const fn subject_rgb(&self) -> [u8; 3] {
        self.subject_rgb
    }

    pub(crate) const fn subject_opacity_bits(&self) -> u64 {
        self.subject_opacity.bits()
    }

    pub(crate) const fn subject_opacity(&self) -> crate::composition::AdmittedOpacityV1 {
        self.subject_opacity
    }

    pub(crate) const fn backdrop_rgb(&self) -> [u8; 3] {
        self.backdrop_rgb
    }

    pub(crate) const fn output_rgb(&self) -> [u8; 3] {
        self.output_rgb
    }
}

/// Точный финальный домен точки одного смоделированного `Occurrence` после
/// полного пересчёта оставшегося пути представления к корню.
///
/// `Empty` означает отсутствие вклада `Occurrence` в байты именно выбранного
/// корня этого пересчёта. Это ничего не утверждает о других терминальных корнях
/// и не является положительным свидетельством о восприятии или качестве.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExactFinalOwnedPointDomainV1 {
    Empty,
    Singleton { visible: [u8; 3] },
}

impl ExactFinalOwnedPointDomainV1 {
    fn from_roots(normal: [u8; 3], counterfactual: [u8; 3]) -> Self {
        if normal == counterfactual {
            Self::Empty
        } else {
            Self::Singleton { visible: normal }
        }
    }
}

/// Один точный шаг версионированной интервенции отсутствия.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointOccurrenceAbsenceStepV1 {
    Removed {
        occurrence: OccurrenceId,
        normal: SourceOverCertificateV1,
    },
    Propagated {
        occurrence: OccurrenceId,
        normal: SourceOverCertificateV1,
        counterfactual: SourceOverCertificateV1,
    },
}

impl PointOccurrenceAbsenceStepV1 {
    pub(crate) const fn occurrence(&self) -> OccurrenceId {
        match self {
            Self::Removed { occurrence, .. } | Self::Propagated { occurrence, .. } => *occurrence,
        }
    }

    pub(crate) const fn normal(&self) -> SourceOverCertificateV1 {
        match self {
            Self::Removed { normal, .. } | Self::Propagated { normal, .. } => *normal,
        }
    }

    pub(crate) const fn counterfactual_output(&self) -> [u8; 3] {
        match self {
            Self::Removed { normal, .. } => normal.backdrop_rgb(),
            Self::Propagated { counterfactual, .. } => counterfactual.output_rgb(),
        }
    }
}

/// Нейтральная сводка непустой истории пересчёта. В отличие от Replay она не
/// выдаёт право на происхождение шагов: authority остаётся у вычисления либо
/// у владеющего ими revision-bound отчёта.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PointOccurrenceAbsenceSummaryV1 {
    target: OccurrenceId,
    root: OccurrenceId,
    normal_root: [u8; 3],
    counterfactual_root: [u8; 3],
}

impl PointOccurrenceAbsenceSummaryV1 {
    pub(crate) fn from_nonempty_steps(steps: &[PointOccurrenceAbsenceStepV1]) -> Option<Self> {
        let first = steps.first()?;
        let last = steps.last()?;
        let normal = match last {
            PointOccurrenceAbsenceStepV1::Removed { normal, .. }
            | PointOccurrenceAbsenceStepV1::Propagated { normal, .. } => normal,
        };
        // Сводке нужны только две координаты и конечные байты. Полные
        // сертификаты остаются в единственной владеющей replay arena.
        Some(Self {
            target: first.occurrence(),
            root: last.occurrence(),
            normal_root: normal.output_rgb(),
            counterfactual_root: last.counterfactual_output(),
        })
    }

    pub(crate) const fn target(self) -> OccurrenceId {
        self.target
    }

    pub(crate) const fn root(self) -> OccurrenceId {
        self.root
    }

    pub(crate) const fn normal_root(self) -> [u8; 3] {
        self.normal_root
    }

    pub(crate) const fn counterfactual_root(self) -> [u8; 3] {
        self.counterfactual_root
    }

    pub(crate) fn domain(self) -> ExactFinalOwnedPointDomainV1 {
        ExactFinalOwnedPointDomainV1::from_roots(self.normal_root(), self.counterfactual_root())
    }
}

/// Заимствованный результат одного точного контрфактического пересчёта.
///
/// Результат связывает версию интервенции и профили композиции шагов, но сам по
/// себе не связывает ревизию, идентичность `Program` или сценарий и потому не
/// является причинным сертификатом.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointOccurrenceAbsenceReplayV1<'steps> {
    release: PointOccurrenceAbsenceReleaseV1,
    /// Срез непуст по построению: compiler-minted path всегда содержит хотя бы
    /// корень, а другого конструктора результата в модуле нет.
    steps: &'steps [PointOccurrenceAbsenceStepV1],
}

impl PointOccurrenceAbsenceReplayV1<'_> {
    pub(crate) fn summary(&self) -> PointOccurrenceAbsenceSummaryV1 {
        PointOccurrenceAbsenceSummaryV1::from_nonempty_steps(self.steps)
            .unwrap_or_else(|| unreachable!("созданный компилятором пересчёт непуст"))
    }

    pub(crate) fn target(&self) -> OccurrenceId {
        self.summary().target()
    }

    pub(crate) fn root(&self) -> OccurrenceId {
        self.summary().root()
    }

    pub(crate) const fn release(&self) -> PointOccurrenceAbsenceReleaseV1 {
        self.release
    }

    pub(crate) fn normal_root(&self) -> [u8; 3] {
        self.summary().normal_root()
    }

    pub(crate) fn counterfactual_root(&self) -> [u8; 3] {
        self.summary().counterfactual_root()
    }

    pub(crate) fn domain(&self) -> ExactFinalOwnedPointDomainV1 {
        self.summary().domain()
    }

    pub(crate) const fn steps(&self) -> &[PointOccurrenceAbsenceStepV1] {
        self.steps
    }
}

/// Разрешённое применение Paint к Surface. Сертификат структурно принадлежит
/// occurrence; `surfaceFrom` второго сертификата не создаёт. Видимый результат
/// и подложка хранятся только в сертификате: физические байты и evidence не
/// могут разойтись между двумя независимо записываемыми копиями.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ResolvedOccurrence {
    // Nonzero raster uncertainty belongs to the nearest layer that actually
    // contributes paint. Transparent descendants inherit that same pixel.
    emission_origin: OccurrenceId,
    id: OccurrenceId,
    subject: PaintId,
    against: SurfaceId,
    certificate: SourceOverCertificateV1,
    emission: crate::emission::PointEmissionV1,
}

impl ResolvedOccurrence {
    pub(crate) const fn emission_origin(&self) -> OccurrenceId {
        self.emission_origin
    }

    pub(crate) fn same_emission(&self, other: &Self) -> bool {
        self.emission_origin == other.emission_origin
    }

    pub(crate) fn comparison_radii(&self, other: &Self) -> [u8; 2] {
        if self.same_emission(other) {
            [0; 2]
        } else {
            [self.emission.visible_radius, other.emission.visible_radius]
        }
    }

    #[cfg(test)]
    pub(crate) fn id(&self) -> OccurrenceId {
        self.id
    }

    #[cfg(test)]
    pub(crate) fn subject(&self) -> PaintId {
        self.subject
    }

    #[cfg(test)]
    pub(crate) fn against(&self) -> SurfaceId {
        self.against
    }

    #[cfg(test)]
    pub(crate) fn backdrop(&self) -> [u8; 3] {
        self.certificate.backdrop_rgb()
    }

    pub(crate) fn visible(&self) -> [u8; 3] {
        self.certificate.output_rgb()
    }

    pub(crate) fn modeled_srgb8_point(&self) -> ModeledSrgb8PointOccurrence {
        ModeledSrgb8PointOccurrence {
            visible: self.certificate.output_rgb(),
            backdrop: self.certificate.backdrop_rgb(),
        }
    }

    pub(crate) fn visible_point_binding(&self) -> VisiblePointBindingV1 {
        VisiblePointBindingV1 {
            program_occurrence: self.program_occurrence_binding(),
            occurrence: self.certificate,
        }
    }

    pub(crate) const fn program_occurrence_binding(&self) -> ProgramOccurrenceBindingV1 {
        ProgramOccurrenceBindingV1 {
            occurrence: self.id,
            subject: self.subject,
            backdrop_surface: self.against,
        }
    }

    pub(crate) fn certificate(&self) -> &SourceOverCertificateV1 {
        &self.certificate
    }

    pub(crate) const fn emission(&self) -> crate::emission::PointEmissionV1 {
        self.emission
    }
}

/// Owned point-target для evaluator-ов финального видимого результата.
/// Ссылки на occurrence/certificate здесь нет: evaluator структурно не может
/// подменить скомпозитированный stimulus authored source-цветом.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModeledSrgb8PointOccurrence {
    visible: [u8; 3],
    backdrop: [u8; 3],
}

impl ModeledSrgb8PointOccurrence {
    pub(crate) fn visible(self) -> [u8; 3] {
        self.visible
    }

    pub(crate) fn backdrop(self) -> [u8; 3] {
        self.backdrop
    }
}

/// Physical identity modeled point-occurrence, связанная с exact source-over
/// proof. Assessment не может пережить смену Paint/Surface/alpha лишь потому,
/// что финальные байты случайно совпали.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VisiblePointBindingV1 {
    program_occurrence: ProgramOccurrenceBindingV1,
    occurrence: SourceOverCertificateV1,
}

impl VisiblePointBindingV1 {
    pub(crate) const fn program_occurrence(self) -> ProgramOccurrenceBindingV1 {
        self.program_occurrence
    }

    pub(crate) const fn occurrence(self) -> SourceOverCertificateV1 {
        self.occurrence
    }

    pub(crate) const fn occurrence_ref(&self) -> &SourceOverCertificateV1 {
        &self.occurrence
    }
}

/// Полный атомарный результат evaluate в каноническом typed-ID порядке.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AppearanceEvaluation {
    paints: Vec<EncodedPointPaintV1>,
    surfaces: Vec<(SurfaceId, Srgb8)>,
    occurrences: Vec<ResolvedOccurrence>,
}

impl AppearanceEvaluation {
    pub(crate) fn paint(&self, id: PaintId) -> Option<&EncodedPointPaintV1> {
        self.paints
            .binary_search_by_key(&id, |paint| paint.id)
            .ok()
            .map(|index| &self.paints[index])
    }

    pub(crate) fn surface_rgb(&self, id: SurfaceId) -> Option<[u8; 3]> {
        self.surfaces
            .binary_search_by_key(&id, |(surface, _)| *surface)
            .ok()
            .map(|index| self.surfaces[index].1.bytes())
    }

    pub(crate) fn occurrence(&self, id: OccurrenceId) -> Option<&ResolvedOccurrence> {
        self.occurrences
            .binary_search_by_key(&id, |occurrence| occurrence.id)
            .ok()
            .map(|index| &self.occurrences[index])
    }
}

/// Reusable scratch для одного compiled physical graph.
///
/// После первого fallible sizing каждый pass перезаписывает все slots своей
/// области; scoped view скрывает остальные. Capacity и backing allocations
/// остаются неизменными.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AppearanceWorkspaceShape {
    paints: usize,
    surfaces: usize,
    occurrences: usize,
}

impl AppearanceWorkspaceShape {
    const fn of(program: CompiledAppearanceProgram<'_>) -> Self {
        Self {
            paints: program.paints.len(),
            surfaces: program.surfaces.len(),
            occurrences: program.occurrences.len(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct AppearanceWorkspace<K: AppearanceNumericKernel = ByteAppearanceKernel> {
    shape: AppearanceWorkspaceShape,
    paints: Vec<Option<PointPaintV1<K::Color>>>,
    surfaces: Vec<Option<K::Color>>,
    occurrences: Vec<Option<K::Occurrence>>,
    cone: AppearanceConeWorkspaceV1,
}

pub(crate) type ContinuousAppearanceWorkspace =
    AppearanceWorkspace<numeric_kernel::ContinuousAppearanceKernel>;

pub(crate) type CertifiedAppearanceWorkspace =
    AppearanceWorkspace<numeric_kernel::CertifiedAppearanceKernel>;

impl<K: AppearanceNumericKernel> AppearanceWorkspace<K> {
    fn for_program(program: CompiledAppearanceProgram<'_>) -> Result<Self, BindingError> {
        let shape = AppearanceWorkspaceShape::of(program);
        let mut workspace = Self {
            shape,
            paints: Vec::new(),
            surfaces: Vec::new(),
            occurrences: Vec::new(),
            cone: AppearanceConeWorkspaceV1::new(shape)?,
        };
        initialise_workspace_slots(&mut workspace.paints, shape.paints)?;
        initialise_workspace_slots(&mut workspace.surfaces, shape.surfaces)?;
        initialise_workspace_slots(&mut workspace.occurrences, shape.occurrences)?;
        Ok(workspace)
    }

    fn validate_shape(&self, program: CompiledAppearanceProgram<'_>) -> Result<(), BindingError> {
        if self.shape != AppearanceWorkspaceShape::of(program) {
            return Err(BindingError::IncompatibleWorkspace);
        }
        // Полный topo и замкнутый scoped topo перезаписывают каждый включённый
        // slot до его чтения зависимыми узлами и не имеют частичного выхода.
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn storage_signature(&self) -> [(usize, usize); 3] {
        [
            (self.paints.as_ptr() as usize, self.paints.capacity()),
            (self.surfaces.as_ptr() as usize, self.surfaces.capacity()),
            (
                self.occurrences.as_ptr() as usize,
                self.occurrences.capacity(),
            ),
        ]
    }
}

fn initialise_workspace_slots<T: Clone>(
    slots: &mut Vec<Option<T>>,
    required_len: usize,
) -> Result<(), BindingError> {
    slots
        .try_reserve_exact(required_len)
        .map_err(|_| BindingError::ResourceExhausted)?;
    slots.resize(required_len, None);
    Ok(())
}

/// Один Paint pass для нескольких физических случаев одного input schema.
///
/// Заимствование bindings запрещает смену Paint и opacity до конца pass, а
/// exclusive workspace сохраняет материализованные Paint. Surface values
/// поступают из текущего case; старые значения в bindings не участвуют в render.
#[derive(Debug)]
pub(crate) struct PreparedAppearancePaints<'program, 'bindings, 'workspace> {
    graph_instance: &'program Arc<()>,
    program: CompiledAppearanceProgram<'program>,
    _bindings: &'bindings AdmittedAppearanceBindings,
    workspace: &'workspace mut AppearanceWorkspace,
    scope: Option<&'program CompiledAppearanceConeV1>,
}

impl<'program> PreparedAppearancePaints<'program, '_, '_> {
    /// Read the physical material before evaluating any backdrop or raster case.
    pub(crate) fn paint_opacity(
        &self,
        slot: CompiledPaintSlotV1,
    ) -> Option<crate::composition::AdmittedOpacityV1> {
        if self.scope.is_some() && !self.workspace.cone.paint_seen.get(slot.index).copied()? {
            return None;
        }
        let paint = self.workspace.paints.get(slot.index)?.as_ref()?;
        (paint.id == slot.id).then_some(paint.opacity())
    }

    pub(crate) fn evaluate_physical_case(
        &mut self,
        values: crate::observation::PhysicalValuesV1<'_>,
    ) -> AppearanceEvaluationView<'program, '_> {
        self.program.apply_material_case(
            self.scope,
            self._bindings,
            self.workspace,
            values.material,
        );
        self.evaluate_surface_inputs_canonical(|index| values[index].srgb8())
    }

    /// Свежий render полной либо замкнутой scoped области по canonical
    /// Surface-схеме. Каждый case перезаписывает все включённые render slots.
    pub(crate) fn evaluate_surface_inputs_canonical(
        &mut self,
        value_at: impl Fn(usize) -> Srgb8,
    ) -> AppearanceEvaluationView<'program, '_> {
        let order = if self.scope.is_some() {
            self.workspace.cone.render.as_slice()
        } else {
            self.program.render_topo
        };
        self.program
            .execute_render_in_order::<ByteAppearanceKernel, _>(
                order,
                value_at,
                &self.workspace.paints,
                &mut self.workspace.surfaces,
                &mut self.workspace.occurrences,
            );
        AppearanceEvaluationView {
            graph_instance: self.graph_instance,
            program: self.program,
            workspace: self.workspace,
            scope: self.scope,
        }
    }
}

/// Borrowed allocation-free result of one workspace evaluation.
///
/// The mutable workspace borrow prevents another evaluate from invalidating
/// these values while a consumer is still reading them.
#[derive(Debug)]
pub(crate) struct AppearanceEvaluationView<'program, 'workspace> {
    graph_instance: &'program Arc<()>,
    program: CompiledAppearanceProgram<'program>,
    workspace: &'workspace AppearanceWorkspace,
    scope: Option<&'program CompiledAppearanceConeV1>,
}

/// A single paint application with the already evaluated backdrop held fixed.
/// Its projections carry numeric values only; they cannot certify a program frame.
#[derive(Clone, Copy)]
pub(crate) struct PaintOnBackdrop<'graph> {
    spec: &'graph CompiledOccurrenceSpec,
    opacity: crate::composition::AdmittedOpacityV1,
    backdrop: Srgb8,
    parent: Option<ResolvedOccurrence>,
}

impl PaintOnBackdrop<'_> {
    pub(crate) fn project(
        self,
        source: Srgb8,
    ) -> (
        ModeledSrgb8PointOccurrence,
        crate::emission::PointEmissionV1,
    ) {
        let value = ByteAppearanceKernel::compose(
            self.spec,
            EncodedPointPaintV1::from_value(
                self.spec.subject_id,
                EncodedPointPaintValueV1::from_admitted(source, self.opacity),
            ),
            self.backdrop,
            self.parent,
        );
        (value.modeled_srgb8_point(), value.emission())
    }
}

impl<'graph> AppearanceEvaluationView<'graph, '_> {
    pub(crate) fn paint_on_backdrop(
        &self,
        slot: CompiledOccurrenceSlotV1,
    ) -> Option<PaintOnBackdrop<'graph>> {
        let point = self.occurrence_at(slot)?.certificate();
        let spec = &self.program.occurrences[slot.index];
        let parent = match self.program.surfaces[spec.against] {
            CompiledSurfaceSpec::Input { .. } => None,
            CompiledSurfaceSpec::FromOccurrence { occurrence, .. } => {
                Some(self.workspace.occurrences[occurrence]?)
            }
        };
        Some(PaintOnBackdrop {
            spec,
            opacity: point.subject_opacity(),
            backdrop: Srgb8::new(point.backdrop_rgb()),
            parent,
        })
    }
}

impl AppearanceEvaluationView<'_, '_> {
    /// Actual coats underneath this occurrence, ending at the first opaque
    /// application. The caller can charge for transparent coats it skips.
    pub(crate) fn backdrop_paints(
        &self,
        slot: CompiledOccurrenceSlotV1,
    ) -> impl Iterator<Item = (PaintInputId, crate::composition::AdmittedOpacityV1)> + '_ {
        let mut opaque = false;
        self.program.backdrop_indices(slot).map_while(move |index| {
            if opaque {
                return None;
            }
            let spec = &self.program.occurrences[index];
            let sample = self.occurrence_at(CompiledOccurrenceSlotV1 { id: spec.id, index })?;
            let alpha = sample.certificate().subject_opacity();
            opaque = alpha.value() == 1.0;
            Some((spec.source_input, alpha))
        })
    }

    pub(crate) fn paint(&self, id: PaintId) -> Option<&EncodedPointPaintV1> {
        let index = self
            .program
            .paints
            .binary_search_by_key(&id, CompiledPaintSpec::id)
            .ok()?;
        if self.scope.is_some() && !self.workspace.cone.paint_seen[index] {
            return None;
        }
        self.workspace.paints[index].as_ref()
    }

    /// Resolve a compiler-minted Paint slot in constant time.
    ///
    /// A slot from a graph whose canonical ordinal names another Paint is
    /// rejected before returning workspace data. No fallback ID lookup occurs.
    pub(crate) fn paint_at(&self, slot: CompiledPaintSlotV1) -> Option<&EncodedPointPaintV1> {
        if self.scope.is_some()
            && self
                .workspace
                .cone
                .paint_seen
                .get(slot.index)
                .is_none_or(|seen| !*seen)
        {
            return None;
        }
        let spec = self.program.paints.get(slot.index)?;
        if spec.id() != slot.id {
            return None;
        }
        let paint = self.workspace.paints.get(slot.index)?.as_ref()?;
        (paint.id == slot.id).then_some(paint)
    }

    pub(crate) fn surface_rgb(&self, id: SurfaceId) -> Option<[u8; 3]> {
        let index = self
            .program
            .surfaces
            .binary_search_by_key(&id, CompiledSurfaceSpec::id)
            .ok()?;
        if self.scope.is_some() && !self.workspace.cone.surface_seen[index] {
            return None;
        }
        self.workspace.surfaces[index].map(Srgb8::bytes)
    }

    pub(crate) fn occurrence(&self, id: OccurrenceId) -> Option<&ResolvedOccurrence> {
        let index = self
            .program
            .occurrences
            .binary_search_by_key(&id, |occurrence| occurrence.id)
            .ok()?;
        if self.scope.is_some() && !self.workspace.cone.occurrence_seen[index] {
            return None;
        }
        self.workspace.occurrences[index].as_ref()
    }

    /// Resolve a compiler-minted Occurrence slot in constant time, retaining
    /// exact nominal identity as the fail-closed cross-graph check.
    pub(crate) fn occurrence_at(
        &self,
        slot: CompiledOccurrenceSlotV1,
    ) -> Option<&ResolvedOccurrence> {
        if self.scope.is_some()
            && self
                .workspace
                .cone
                .occurrence_seen
                .get(slot.index)
                .is_none_or(|seen| !*seen)
        {
            return None;
        }
        let spec = self.program.occurrences.get(slot.index)?;
        if spec.id != slot.id {
            return None;
        }
        let occurrence = self.workspace.occurrences.get(slot.index)?.as_ref()?;
        (occurrence.id == slot.id).then_some(occurrence)
    }

    pub(crate) fn occurrences(&self) -> impl ExactSizeIterator<Item = &ResolvedOccurrence> + '_ {
        let count = self.scope.map_or(self.workspace.occurrences.len(), |_| {
            self.workspace.cone.occurrences.len()
        });
        (0..count).map(|index| {
            let index = self
                .scope
                .map_or(index, |_| self.workspace.cone.occurrences[index]);
            self.workspace.occurrences[index]
                .as_ref()
                .unwrap_or_else(|| unreachable!("render topo covers every Occurrence"))
        })
    }

    /// Пересчитывает доказанную компилятором цепочку точки по версионированному
    /// правилу отсутствия без аллокации и частичного результата.
    ///
    /// Новые шаги дописываются в конец `steps`, а результат заимствует только
    /// добавленный диапазон. При переиспользовании scratch вызывающая сторона
    /// очищает или укорачивает его; недостаточная свободная ёмкость отвергается
    /// до композиции и до изменения буфера.
    pub(crate) fn replay_point_occurrence_absence_into<'steps>(
        &self,
        path: &CompiledPointPresentationPathV1,
        release: PointOccurrenceAbsenceReleaseV1,
        steps: &'steps mut Vec<PointOccurrenceAbsenceStepV1>,
    ) -> Result<PointOccurrenceAbsenceReplayV1<'steps>, PointOccurrenceAbsenceReplayErrorV1> {
        if !Arc::ptr_eq(self.graph_instance, &path.graph_instance)
            || self.scope.is_some()
                && path.occurrences.iter().any(|slot| {
                    self.workspace
                        .cone
                        .occurrence_seen
                        .get(slot.index)
                        .is_none_or(|seen| !*seen)
                })
        {
            return Err(PointOccurrenceAbsenceReplayErrorV1::IncompatibleEvaluation);
        }
        // Новый вариант release обязан сломать компиляцию здесь, а не молча
        // получить семантику единственного текущего правила.
        let PointOccurrenceAbsenceReleaseV1::BypassOwnBackdropV1 = release;
        if steps.capacity().saturating_sub(steps.len()) < path.occurrences.len() {
            return Err(PointOccurrenceAbsenceReplayErrorV1::InsufficientCapacity);
        }
        let start = steps.len();
        let mut counterfactual_previous = None;
        for (path_index, slot) in path.occurrences.iter().copied().enumerate() {
            let occurrence = self.occurrence_at(slot).unwrap_or_else(|| {
                unreachable!("путь того же графа содержит канонические позиции")
            });
            let normal = *occurrence.certificate();
            let counterfactual_output = if path_index == 0 {
                let absent_output = normal.backdrop_rgb();
                steps.push(PointOccurrenceAbsenceStepV1::Removed {
                    occurrence: slot.id,
                    normal,
                });
                absent_output
            } else {
                let counterfactual_backdrop = counterfactual_previous
                    .unwrap_or_else(|| unreachable!("каждый пересчёт начинается с удалённой цели"));
                let counterfactual = SourceOverCertificateV1::compose(
                    normal.profile(),
                    normal.subject_rgb(),
                    normal.subject_opacity(),
                    counterfactual_backdrop,
                );
                steps.push(PointOccurrenceAbsenceStepV1::Propagated {
                    occurrence: slot.id,
                    normal,
                    counterfactual,
                });
                counterfactual.output_rgb()
            };
            counterfactual_previous = Some(counterfactual_output);
        }
        let end = steps.len();
        Ok(PointOccurrenceAbsenceReplayV1 {
            release,
            steps: &steps[start..end],
        })
    }

    fn try_to_owned(&self) -> Result<AppearanceEvaluation, BindingError> {
        if self.scope.is_some() {
            return Err(BindingError::IncompatibleEvaluationCone);
        }
        let mut paints = Vec::new();
        paints
            .try_reserve_exact(self.workspace.paints.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        for paint in &self.workspace.paints {
            paints.push(paint.unwrap_or_else(|| unreachable!("Paint topo covers every node")));
        }

        let mut surfaces = Vec::new();
        surfaces
            .try_reserve_exact(self.workspace.surfaces.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        for (spec, value) in self.program.surfaces.iter().zip(&self.workspace.surfaces) {
            surfaces.push((
                spec.id(),
                value.unwrap_or_else(|| unreachable!("render topo covers every Surface")),
            ));
        }

        let mut occurrences = Vec::new();
        occurrences
            .try_reserve_exact(self.workspace.occurrences.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        for occurrence in &self.workspace.occurrences {
            occurrences.push(
                occurrence.unwrap_or_else(|| unreachable!("render topo covers every Occurrence")),
            );
        }

        Ok(AppearanceEvaluation {
            paints,
            surfaces,
            occurrences,
        })
    }
}

impl CompiledAppearanceGraph {
    pub(crate) fn paint_reads_opacity(
        &self,
        slot: CompiledPaintSlotV1,
        mut varies: impl FnMut(OpacityInputId) -> bool,
    ) -> bool {
        let mut index = slot.index;
        while let CompiledPaintSpec::Opacity {
            source,
            opacity_index,
            ..
        } = self.paints[index]
        {
            if varies(self.opacity_inputs[opacity_index]) {
                return true;
            }
            index = source;
        }
        false
    }

    fn program(&self) -> CompiledAppearanceProgram<'_> {
        CompiledAppearanceProgram::from_validated_parts(
            CompiledInputSchema::new(
                &self.paint_inputs,
                &self.surface_input_ports,
                &self.opacity_inputs,
            ),
            &self.paints,
            &self.surfaces,
            &self.occurrences,
            &self.paint_topo,
            &self.render_topo,
        )
    }

    #[cfg(test)]
    fn matches_program(&self, program: CompiledAppearanceProgram<'_>) -> bool {
        self.program() == program
    }

    /// Bind one Paint input to its canonical compiled ordinal. Runtime target
    /// selection consumes the sealed slot instead of repeating an ID search.
    pub(crate) fn bind_paint_input(&self, id: PaintInputId) -> Option<CompiledPaintInputSlotV1> {
        let index = self.paint_inputs.binary_search(&id).ok()?;
        Some(CompiledPaintInputSlotV1 { index, id })
    }

    /// Bind one Paint identity to its canonical compiled ordinal.
    ///
    /// This is the only cold lookup. Repeated evaluations consume the sealed
    /// slot through [`AppearanceEvaluationView::paint_at`] without searching.
    pub(crate) fn bind_paint(&self, id: PaintId) -> Option<CompiledPaintSlotV1> {
        let index = self
            .paints
            .binary_search_by_key(&id, CompiledPaintSpec::id)
            .ok()?;
        Some(CompiledPaintSlotV1 { index, id })
    }

    /// Bind one Occurrence identity to its canonical compiled ordinal.
    pub(crate) fn bind_occurrence(&self, id: OccurrenceId) -> Option<CompiledOccurrenceSlotV1> {
        let index = self
            .occurrences
            .binary_search_by_key(&id, |occurrence| occurrence.id)
            .ok()?;
        Some(CompiledOccurrenceSlotV1 { index, id })
    }

    pub(crate) fn share_backdrop(
        &self,
        a: CompiledOccurrenceSlotV1,
        b: CompiledOccurrenceSlotV1,
    ) -> bool {
        self.occurrences[a.index].against == self.occurrences[b.index].against
    }

    pub(crate) fn has_composed_backdrop(&self, slot: CompiledOccurrenceSlotV1) -> bool {
        matches!(
            self.surfaces[self.occurrences[slot.index].against],
            CompiledSurfaceSpec::FromOccurrence { .. }
        )
    }

    /// Находит объявленный subject Paint одного канонического Occurrence.
    ///
    /// Cold compiler lookup не читает вычисленные значения и не создаёт
    /// runtime-состояние. Hot path сохраняет полученный Paint ID в закрытом
    /// compiled binding вместо повторного поиска.
    pub(crate) fn occurrence_subject(&self, id: OccurrenceId) -> Option<PaintId> {
        let index = self
            .occurrences
            .binary_search_by_key(&id, |occurrence| occurrence.id)
            .ok()?;
        Some(self.occurrences[index].subject_id)
    }

    /// Единственный исходный paint input цепочки opacity данного применения.
    pub(crate) fn occurrence_source_input(&self, id: OccurrenceId) -> Option<PaintInputId> {
        let occurrence = self.occurrences.binary_search_by_key(&id, |v| v.id).ok()?;
        Some(self.occurrences[occurrence].source_input)
    }

    /// Pigments in the physical backdrop chain, from the nearest application
    /// to its surface input. Compilation has already excluded render cycles.
    pub(crate) fn backdrop_sources(
        &self,
        slot: CompiledOccurrenceSlotV1,
    ) -> impl Iterator<Item = PaintInputId> + '_ {
        self.program()
            .backdrop_indices(slot)
            .map(|index| self.occurrences[index].source_input)
    }

    /// Создаёт полномочие только для `Occurrence`, который не потребляется
    /// другим `Occurrence` этого точечного графа: промежуточный слой нельзя
    /// принять за финальный моделируемый результат.
    pub(crate) fn compile_point_presentation_root(
        &self,
        terminal: OccurrenceId,
    ) -> Result<CompiledPointPresentationRootV1, PointPresentationPathErrorV1> {
        let terminal = self
            .bind_occurrence(terminal)
            .ok_or(PointPresentationPathErrorV1::MissingRoot)?;
        if self.occurrences[terminal.index].consumed_downstream {
            return Err(PointPresentationPathErrorV1::RootConsumedDownstream);
        }
        Ok(CompiledPointPresentationRootV1 {
            graph_instance: Arc::clone(&self.instance),
            terminal,
        })
    }

    /// Доказывает принадлежность цели однозначной цепочке предков подложки
    /// выбранного корня.
    pub(crate) fn compile_point_presentation_path(
        &self,
        target: OccurrenceId,
        root: &CompiledPointPresentationRootV1,
    ) -> Result<CompiledPointPresentationPathV1, PointPresentationPathErrorV1> {
        if !Arc::ptr_eq(&self.instance, &root.graph_instance) {
            return Err(PointPresentationPathErrorV1::IncompatibleRoot);
        }
        let target_slot = self
            .bind_occurrence(target)
            .ok_or(PointPresentationPathErrorV1::MissingTarget)?;
        let root_slot = root.terminal;
        let mut reverse = Vec::new();

        // `compile()` отклоняет `RenderCycle`. Каждый переход идёт к одному
        // предку, поэтому путь конечен. Буфер растёт только вместе с путём:
        // короткая ветвь не резервирует место для остальных узлов графа.
        let mut current = root_slot.index;
        loop {
            let spec = self
                .occurrences
                .get(current)
                .ok_or(PointPresentationPathErrorV1::InternalInvariant)?;
            reverse
                .try_reserve(1)
                .map_err(|_| PointPresentationPathErrorV1::ResourceExhausted)?;
            reverse.push(CompiledOccurrenceSlotV1 {
                index: current,
                id: spec.id,
            });
            if current == target_slot.index {
                break;
            }
            let surface = self
                .surfaces
                .get(spec.against)
                .ok_or(PointPresentationPathErrorV1::InternalInvariant)?;
            current = match surface {
                CompiledSurfaceSpec::FromOccurrence { occurrence, .. } => *occurrence,
                CompiledSurfaceSpec::Input { .. } => {
                    return Err(PointPresentationPathErrorV1::TargetOutsideRootAncestry);
                }
            };
        }
        reverse.reverse();
        Ok(CompiledPointPresentationPathV1 {
            graph_instance: Arc::clone(&self.instance),
            target,
            root: root_slot.id,
            occurrences: reverse.into_boxed_slice(),
        })
    }

    /// Canonical client-owned occurrence identities emitted by this program.
    pub(crate) fn occurrence_ids(&self) -> impl ExactSizeIterator<Item = OccurrenceId> + '_ {
        self.occurrences.iter().map(|occurrence| occurrence.id)
    }

    /// Admission-only selection of the material emission contract. The
    /// reference composition certificate keeps its original mathematical law.
    pub(crate) fn set_raster_precision(&mut self, id: OccurrenceId) -> bool {
        let Ok(index) = self.occurrences.binary_search_by_key(&id, |point| point.id) else {
            return false;
        };
        self.occurrences[index].raster_precision = true;
        true
    }

    pub(crate) fn surface_input_index(&self, input: SurfaceInputPortId) -> Option<usize> {
        self.surface_input_ports.binary_search(&input).ok()
    }

    /// Canonical physical Surface-input schema accepted by this program.
    pub(crate) fn surface_input_ports(
        &self,
    ) -> impl ExactSizeIterator<Item = SurfaceInputPortId> + '_ {
        self.surface_input_ports.iter().copied()
    }

    /// Проверить полный typed schema и один раз понизить authored alpha в
    /// admitted physical values. Результат можно клонировать для независимых
    /// runtime callers без повторной numeric admission.
    pub(crate) fn admit_bindings(
        &self,
        bindings: &AppearanceBindings,
    ) -> Result<AdmittedAppearanceBindings, BindingError> {
        let mut admitted = self.program().admit_bindings(bindings)?;
        admitted.graph_instance = Some(self.instance.clone());
        Ok(admitted)
    }

    /// Fallible one-time allocation of scratch for this exact physical shape.
    pub(crate) fn new_workspace(&self) -> Result<AppearanceWorkspace, BindingError> {
        AppearanceWorkspace::for_program(self.program())
    }

    /// Allocation-free steady-state execution over already admitted bindings.
    ///
    /// При неизменных opacities покомпонентный порядок RGB-входов сохраняется:
    /// Input копирует значение; Opacity меняет только alpha; FromOccurrence
    /// копирует результат; exact source-over с alpha в [0,1] и округление
    /// монотонны по обоим цветам. Поэтому два endpoint-вызова охватывают box.
    pub(crate) fn evaluate_admitted_into<'workspace>(
        &self,
        bindings: &AdmittedAppearanceBindings,
        workspace: &'workspace mut AppearanceWorkspace,
    ) -> Result<AppearanceEvaluationView<'_, 'workspace>, BindingError> {
        self.program()
            .evaluate_admitted_into(&self.instance, bindings, workspace)
    }

    pub(crate) fn supports_rgb_box_endpoints(&self) -> bool {
        self.rgb_box_endpoints
    }

    fn calculate_rgb_box_endpoint_support(&self) -> bool {
        let program = self.program();
        program.paints.iter().all(|paint| match paint {
            CompiledPaintSpec::Input { .. } | CompiledPaintSpec::Opacity { .. } => true,
        }) && program.surfaces.iter().all(|surface| match surface {
            CompiledSurfaceSpec::Input { .. } | CompiledSurfaceSpec::FromOccurrence { .. } => true,
        }) && program
            .occurrences
            .iter()
            .all(|occurrence| match occurrence.profile {
                CompositionProfileV1::EncodedSrgb8SourceOverV1 => true,
            })
    }

    /// Prepare only after the caller has decided to evaluate a physical case.
    /// Schema errors retain their order: observed Surface schema, complete
    /// admitted schema, then workspace shape, all before physical execution.
    pub(crate) fn prepare_paints_for_surface_cases<'program, 'bindings, 'workspace>(
        &'program self,
        bindings: &'bindings AdmittedAppearanceBindings,
        expected_inputs: impl IntoIterator<Item = SurfaceInputPortId>,
        workspace: &'workspace mut AppearanceWorkspace,
    ) -> Result<PreparedAppearancePaints<'program, 'bindings, 'workspace>, BindingError> {
        bindings.validate_surface_input_schema(expected_inputs)?;
        let program = self.program();
        program.validate_admitted_workspace(bindings, workspace)?;
        program.execute_paints_into::<ByteAppearanceKernel, _, _>(
            |index| bindings.paint_inputs[index].1,
            |index| bindings.opacities[index].1,
            &mut workspace.paints,
        );
        Ok(PreparedAppearancePaints {
            graph_instance: &self.instance,
            program,
            _bindings: bindings,
            workspace,
            scope: None,
        })
    }

    /// Cold convenience внутри Core для callers, которым нужен owned result.
    /// Hot Session обязан хранить admitted bindings и workspace между вызовами.
    pub(crate) fn evaluate(
        &self,
        bindings: &AppearanceBindings,
    ) -> Result<AppearanceEvaluation, BindingError> {
        let admitted = self.admit_bindings(bindings)?;
        let mut workspace = self.new_workspace()?;
        self.evaluate_admitted_into(&admitted, &mut workspace)?
            .try_to_owned()
    }
}

impl<'program> CompiledAppearanceProgram<'program> {
    const fn input_schema(self) -> CompiledInputSchema<'program> {
        CompiledInputSchema::new(
            self.paint_inputs,
            self.surface_input_ports,
            self.opacity_inputs,
        )
    }

    fn admit_bindings(
        &self,
        bindings: &AppearanceBindings,
    ) -> Result<AdmittedAppearanceBindings, BindingError> {
        let paint_inputs = &bindings.paint_inputs;
        if let Some(window) = paint_inputs
            .windows(2)
            .find(|window| window[0].0 == window[1].0)
        {
            return Err(BindingError::DuplicatePaintInputBinding { input: window[0].0 });
        }
        let opacities = &bindings.opacities;
        if let Some(window) = opacities
            .windows(2)
            .find(|window| window[0].0 == window[1].0)
        {
            return Err(BindingError::DuplicateOpacityBinding { input: window[0].0 });
        }
        let surfaces = &bindings.surfaces;
        if let Some(window) = surfaces
            .windows(2)
            .find(|window| window[0].0 == window[1].0)
        {
            return Err(BindingError::DuplicateSurfaceInputBinding { input: window[0].0 });
        }

        for declared in self.paint_inputs {
            if paint_inputs
                .binary_search_by_key(declared, |(id, _)| *id)
                .is_err()
            {
                return Err(BindingError::MissingPaintInputBinding { input: *declared });
            }
        }
        for declared in self.opacity_inputs {
            if opacities
                .binary_search_by_key(declared, |(id, _)| *id)
                .is_err()
            {
                return Err(BindingError::MissingOpacityBinding { input: *declared });
            }
        }
        for declared in self.surface_input_ports {
            if surfaces
                .binary_search_by_key(declared, |(id, _)| *id)
                .is_err()
            {
                return Err(BindingError::MissingSurfaceInputBinding { input: *declared });
            }
        }
        for (bound, _) in paint_inputs {
            if self.paint_inputs.binary_search(bound).is_err() {
                return Err(BindingError::UnexpectedPaintInputBinding { input: *bound });
            }
        }
        for (bound, _) in opacities {
            if self.opacity_inputs.binary_search(bound).is_err() {
                return Err(BindingError::UnexpectedOpacityBinding { input: *bound });
            }
        }
        for (bound, _) in surfaces {
            if self.surface_input_ports.binary_search(bound).is_err() {
                return Err(BindingError::UnexpectedSurfaceInputBinding { input: *bound });
            }
        }

        let mut admitted_paint_inputs = Vec::new();
        admitted_paint_inputs
            .try_reserve_exact(paint_inputs.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        admitted_paint_inputs.extend(paint_inputs.iter().copied());

        let mut admitted_surfaces = Vec::new();
        admitted_surfaces
            .try_reserve_exact(surfaces.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        admitted_surfaces.extend(surfaces.iter().copied());

        let mut admitted_opacities = Vec::new();
        admitted_opacities
            .try_reserve_exact(opacities.len())
            .map_err(|_| BindingError::ResourceExhausted)?;
        for (input, alpha) in opacities {
            let value = crate::composition::AdmittedOpacityV1::new(*alpha).map_err(|reason| {
                BindingError::OpacityOutOfDomain {
                    input: *input,
                    reason,
                }
            })?;
            admitted_opacities.push((*input, value));
        }

        Ok(AdmittedAppearanceBindings {
            graph_instance: None,
            paint_inputs: admitted_paint_inputs,
            surfaces: admitted_surfaces,
            opacities: admitted_opacities,
        })
    }

    fn validate_admitted_workspace<K: AppearanceNumericKernel>(
        self,
        bindings: &AdmittedAppearanceBindings,
        workspace: &AppearanceWorkspace<K>,
    ) -> Result<(), BindingError> {
        if !bindings.matches_schema(self.input_schema()) {
            return Err(BindingError::IncompatibleAdmittedBindings);
        }
        workspace.validate_shape(self)
    }

    fn evaluate_admitted_into<'workspace>(
        self,
        graph_instance: &'program Arc<()>,
        bindings: &AdmittedAppearanceBindings,
        workspace: &'workspace mut AppearanceWorkspace,
    ) -> Result<AppearanceEvaluationView<'program, 'workspace>, BindingError> {
        self.validate_admitted_workspace(bindings, workspace)?;

        let paint_inputs = &bindings.paint_inputs;
        let surfaces = &bindings.surfaces;
        let opacities = &bindings.opacities;

        // Компилятор закрепил позиции входов в канонической схеме. Полная
        // проверка выше не даёт применить эти позиции к чужим bindings.
        self.execute_into::<ByteAppearanceKernel, _, _, _>(
            |input_index| paint_inputs[input_index].1,
            |port_index| surfaces[port_index].1,
            |opacity_index| opacities[opacity_index].1,
            &mut workspace.paints,
            &mut workspace.surfaces,
            &mut workspace.occurrences,
        );

        Ok(AppearanceEvaluationView {
            graph_instance,
            program: self,
            workspace,
            scope: None,
        })
    }

    /// Полный fresh pass compiled IR. Static adapter использует stack arrays,
    /// generic admission — владеющие buffers. Подготовленный многосценарный
    /// pass разделяет те же Paint/render операции, не владея другой физикой.
    fn execute_into<K, P, S, O>(
        &self,
        paint_input_value: P,
        surface_value: S,
        opacity_value: O,
        resolved_paints: &mut [Option<PointPaintV1<K::Color>>],
        resolved_surfaces: &mut [Option<K::Color>],
        resolved_occurrences: &mut [Option<K::Occurrence>],
    ) where
        K: AppearanceNumericKernel,
        P: Fn(usize) -> PointPaintValueV1<K::Color>,
        S: Fn(usize) -> K::Color,
        O: Fn(usize) -> crate::composition::AdmittedOpacityV1,
    {
        self.execute_paints_into::<K, _, _>(paint_input_value, opacity_value, resolved_paints);
        self.execute_render_into::<K, _>(
            surface_value,
            resolved_paints,
            resolved_surfaces,
            resolved_occurrences,
        );
    }

    fn apply_material_case<K: AppearanceNumericKernel>(
        &self,
        scope: Option<&CompiledAppearanceConeV1>,
        bindings: &AdmittedAppearanceBindings,
        workspace: &mut AppearanceWorkspace<K>,
        material: Option<crate::observation::OpacityCaseV1<'_>>,
    ) {
        let Some(material) = material else {
            return;
        };
        let order = if scope.is_some() {
            &workspace.cone.paints
        } else {
            self.paint_topo
        };
        for &index in order {
            if let CompiledPaintSpec::Opacity {
                id,
                source,
                opacity_index,
            } = self.paints[index]
            {
                let (port, scalar) = bindings.opacities[opacity_index];
                // The candidate's atomic colors, including certified RGB boxes,
                // stay in their prepared input slots throughout the traversal.
                let source = workspace.paints[source].expect("topologically prepared paint");
                workspace.paints[index] =
                    Some(source.with_material(id, material.opacity(port, scalar)));
            }
        }
    }

    fn execute_paints_into<K, P, O>(
        &self,
        paint_input_value: P,
        opacity_value: O,
        resolved_paints: &mut [Option<PointPaintV1<K::Color>>],
    ) where
        K: AppearanceNumericKernel,
        P: Fn(usize) -> PointPaintValueV1<K::Color>,
        O: Fn(usize) -> crate::composition::AdmittedOpacityV1,
    {
        self.execute_paints_in_order::<K, _, _>(
            self.paint_topo,
            paint_input_value,
            opacity_value,
            resolved_paints,
        );
    }

    fn execute_paints_in_order<K, P, O>(
        &self,
        order: &[usize],
        paint_input_value: P,
        opacity_value: O,
        resolved_paints: &mut [Option<PointPaintV1<K::Color>>],
    ) where
        K: AppearanceNumericKernel,
        P: Fn(usize) -> PointPaintValueV1<K::Color>,
        O: Fn(usize) -> crate::composition::AdmittedOpacityV1,
    {
        debug_assert_eq!(resolved_paints.len(), self.paints.len());

        for &index in order {
            #[cfg(test)]
            PAINT_NODE_EVALUATIONS.with(|count| count.set(count.get() + 1));
            let paint = match self.paints[index] {
                CompiledPaintSpec::Input { id, input_index } => {
                    PointPaintV1::from_value(id, paint_input_value(input_index))
                }
                CompiledPaintSpec::Opacity {
                    id,
                    source,
                    opacity_index,
                } => {
                    // Валидированный `paint_topo` всегда материализует source
                    // раньше зависимого Opacity-узла.
                    let source = resolved_paints[source].unwrap_or_else(|| unreachable!());
                    source.with_material(id, opacity_value(opacity_index))
                }
            };
            resolved_paints[index] = Some(paint);
        }
    }

    fn execute_render_into<K, S>(
        &self,
        surface_value: S,
        resolved_paints: &[Option<PointPaintV1<K::Color>>],
        resolved_surfaces: &mut [Option<K::Color>],
        resolved_occurrences: &mut [Option<K::Occurrence>],
    ) where
        K: AppearanceNumericKernel,
        S: Fn(usize) -> K::Color,
    {
        self.execute_render_in_order::<K, _>(
            self.render_topo,
            surface_value,
            resolved_paints,
            resolved_surfaces,
            resolved_occurrences,
        );
    }

    fn execute_render_in_order<K, S>(
        &self,
        order: &[RenderNode],
        surface_value: S,
        resolved_paints: &[Option<PointPaintV1<K::Color>>],
        resolved_surfaces: &mut [Option<K::Color>],
        resolved_occurrences: &mut [Option<K::Occurrence>],
    ) where
        K: AppearanceNumericKernel,
        S: Fn(usize) -> K::Color,
    {
        debug_assert_eq!(resolved_paints.len(), self.paints.len());
        debug_assert_eq!(resolved_surfaces.len(), self.surfaces.len());
        debug_assert_eq!(resolved_occurrences.len(), self.occurrences.len());

        for node in order {
            match *node {
                RenderNode::Surface(index) => {
                    let value = match self.surfaces[index] {
                        CompiledSurfaceSpec::Input { port_index, .. } => surface_value(port_index),
                        CompiledSurfaceSpec::FromOccurrence { occurrence, .. } => K::visible(
                            resolved_occurrences[occurrence].unwrap_or_else(|| unreachable!()),
                        ),
                    };
                    resolved_surfaces[index] = Some(value);
                }
                RenderNode::Occurrence(index) => {
                    let spec = &self.occurrences[index];
                    let subject = resolved_paints[spec.subject].unwrap_or_else(|| unreachable!());
                    let backdrop =
                        resolved_surfaces[spec.against].unwrap_or_else(|| unreachable!());
                    let backdrop_occurrence = match self.surfaces[spec.against] {
                        CompiledSurfaceSpec::Input { .. } => None,
                        CompiledSurfaceSpec::FromOccurrence { occurrence, .. } => Some(
                            resolved_occurrences[occurrence]
                                .unwrap_or_else(|| unreachable!("render order is compiled")),
                        ),
                    };
                    resolved_occurrences[index] =
                        Some(K::compose(spec, subject, backdrop, backdrop_occurrence));
                }
            }
        }
    }
}

#[cfg(test)]
std::thread_local! {
    static PAINT_NODE_EVALUATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_paint_node_evaluation_count() {
    PAINT_NODE_EVALUATIONS.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn paint_node_evaluation_count() -> usize {
    PAINT_NODE_EVALUATIONS.with(std::cell::Cell::get)
}
