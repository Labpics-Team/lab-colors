//! Семантические декларации клиентской композиции на границе Program wire.
use super::ProgramRuntimeErrorV1;
use crate::Srgb8;
use crate::color_intent::ColorIdentityDomainV1;
pub use crate::color_intent::{AuthoredChroma, IdentityOptionsV1 as AuthoredColorIdentity};
use crate::composition::AdmittedOpacityV1;
use crate::program_session::OpacityAlternativesV1;
use crate::wcag22::Wcag22CriterionV1;
use std::collections::{HashMap, HashSet};

/// Предпочтение автора для всех применений роли после обязательных условий.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum ColorRolePreference {
    /// Предпочитать оттенок и цветность авторского образца в видимом применении.
    HueAndChroma,
    /// Оценивать характер и допустимое изменение краски до наложения на подложку.
    Pigment,
}

/// Where an original application matches its authored color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMatch {
    /// Match the resulting color of this application over its backdrop.
    Visible,
    /// Match the physical paint before applying coverage.
    Pigment,
}

/// Обязательные границы характера и расстояния от опоры для всех применений роли.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct AuthoredRoleLimits {
    /// Геометрия Oklch относительно опорного цвета роли.
    pub identity: AuthoredColorIdentity,
    /// Наибольшее расстояние от опоры в Oklab.
    pub max_change: Option<f64>,
}

impl AuthoredRoleLimits {
    /// Полная граница расстояния для colorTarget формата V3.
    pub(crate) const MAX_CHANGE: f64 = 2.0;

    /// Проверяет совместимость заданных границ с опорой и областью роли.
    pub fn validate(&self, anchor: Srgb8, neutral: bool) -> Result<(), ProgramRuntimeErrorV1> {
        self.validate_for_domain(anchor, neutral, false)
    }

    /// Applies explicit identity limits and the max-distance contract for a known source domain.
    pub fn validate_for_domain(
        &self,
        anchor: Srgb8,
        neutral: bool,
        explicit_palette: bool,
    ) -> Result<(), ProgramRuntimeErrorV1> {
        if self
            .max_change
            .is_some_and(|d| !(0.0..=Self::MAX_CHANGE).contains(&d))
        {
            return Err(ProgramRuntimeErrorV1::Compile);
        }
        // Relative chroma can only conflict with a neutral domain once the application supplies its character.
        let neutral = neutral && !matches!(self.identity.chroma, Some(AuthoredChroma::Relative(_)));
        ColorIdentityDomainV1::from_source_domain(anchor, neutral, self.identity, explicit_palette)
            .map(|_| ())
            .map_err(|_| ProgramRuntimeErrorV1::Compile)
    }
}

#[derive(Debug, Clone)]
/// Исходный характер, общий для локальных применений одной роли.
pub struct AuthoredColorRole {
    /// Имя роли, выбранное приложением.
    pub name: String,
    /// Опорный цвет в encoded sRGB8.
    pub anchor: Srgb8,
    /// Закрепляет физическую краску роли.
    pub fixed: bool,
    /// Ограничивает адаптивную краску серой осью.
    pub neutral: bool,
}

#[derive(Debug, Clone, Copy)]
/// Координата тональной кривой в Oklab L.
pub enum ColorToneCoordinate {
    /// Нормированная светлота в диапазоне [0, 1].
    Lightness(f64),
    /// Цветовой образец, чью светлоту вычисляет Core.
    Swatch(Srgb8),
}

#[derive(Debug, Clone)]
/// Предпочтительная светлота в зависимости от подложки или явного входа.
pub struct AuthoredToneCurve {
    /// None reads the actual visible backdrop of this use.
    pub input: Option<usize>,
    /// Упорядоченные пары входной и желаемой светлоты.
    pub stops: Vec<[ColorToneCoordinate; 2]>,
}

#[derive(Debug)]
/// Реальная поверхность или применение роли к уже объявленной поверхности.
pub enum AuthoredColorNode {
    /// Внешняя наблюдаемая поверхность.
    Input {
        /// Имя поверхности в приложении.
        name: String,
        /// Исходное значение для reference-композиции.
        reference: Option<Srgb8>,
    },
    /// Одно физическое применение роли на собственной подложке.
    Use {
        /// Индекс записи в графе ролей.
        role: usize,
        /// Индекс предшествующего входа или видимого применения.
        backdrop: usize,
        /// Непрозрачность материала от нуля до единицы.
        opacity: f64,
        /// Обязательная проверка читаемости этого применения.
        contrast: Option<Wcag22CriterionV1>,
        /// Предпочтительная светлота этого применения.
        tone: Option<AuthoredToneCurve>,
    },
}

#[derive(Debug)]
/// Условие над видимыми цветами применений и их подложек.
#[non_exhaustive]
pub enum AuthoredColorRelation {
    /// Включённый диапазон расстояния в Oklab.
    Separate {
        /// Два различных применения.
        members: [usize; 2],
        /// Нижняя граница расстояния.
        minimum: f64,
        /// Верхняя граница расстояния.
        maximum: f64,
    },
    /// Исходный минимум расстояния пары в её авторском окружении.
    SeparateFromReference {
        /// Два различных применения.
        members: [usize; 2],
    },
    /// Диапазон различия с фактической подложкой, выведенный из исходного нанесения.
    BackdropSeparationFromReference {
        /// Применение, чьё различие с подложкой сохраняется.
        application: usize,
        /// Нижний множитель от 0 до 1 включительно.
        minimum_factor: f64,
        /// Конечный верхний множитель не меньше 1.
        maximum_factor: f64,
    },
    /// Светлота конечных применений в порядке от тёмного к светлому.
    LightnessOrder {
        /// Различные применения в порядке, выбранном автором.
        members: Vec<usize>,
        /// Разрешить одинаковую видимую светлоту у соседних применений.
        allow_ties: bool,
    },
    /// От большего локального контраста к меньшему на фактических подложках.
    ContrastOrder {
        /// Применения в порядке, выбранном автором.
        members: Vec<usize>,
        /// Разрешить равный контраст соседей.
        allow_ties: bool,
    },
    /// Порядок исходной тональной силы применений на общей подложке.
    Hierarchy(Vec<usize>),
}

#[derive(Debug, Default)]
/// Декларация композиции до назначения wire-адресов.
pub struct AuthoredColorGraph {
    /// Исходные цветовые роли.
    pub roles: Vec<AuthoredColorRole>,
    /// Входы и локальные применения в порядке объявления.
    pub nodes: Vec<AuthoredColorNode>,
    /// Связи между применениями.
    pub relations: Vec<AuthoredColorRelation>,
}

/// Авторская область физической непрозрачности одной краски.
#[derive(Debug)]
pub struct AuthoredOpacityChoice {
    preferred: AdmittedOpacityV1,
    pub(crate) alternatives: OpacityAlternativesV1,
}

impl AuthoredOpacityChoice {
    /// Сначала исходная доля, затем различные допустимые доли в порядке предпочтения.
    pub fn values(preferred: f64, alternatives: Vec<f64>) -> Result<Self, ProgramRuntimeErrorV1> {
        let limit = crate::program::wire::MAX_SECTION_ENTRIES_V1 as usize;
        if alternatives.is_empty() || alternatives.len() > limit {
            return Err(ProgramRuntimeErrorV1::Compile);
        }
        let admit =
            |value| AdmittedOpacityV1::new(value).map_err(|_| ProgramRuntimeErrorV1::Compile);
        let preferred = admit(preferred)?;
        let mut seen = HashSet::with_capacity(alternatives.len() + 1);
        seen.insert(preferred.bits());
        let mut values = Vec::with_capacity(alternatives.len());
        for value in alternatives {
            let value = admit(value)?;
            if !seen.insert(value.bits()) {
                return Err(ProgramRuntimeErrorV1::Compile);
            }
            values.push(value);
        }
        Ok(Self {
            preferred,
            alternatives: OpacityAlternativesV1::Values(values.into()),
        })
    }

    /// Все коды UNORM8 от исходного до конечного включительно, в любом направлении.
    pub fn unorm8(from: u8, through: u8) -> Result<Self, ProgramRuntimeErrorV1> {
        if from == through {
            return Err(ProgramRuntimeErrorV1::Compile);
        }
        let preferred = AdmittedOpacityV1::new(f64::from(from) / 255.0)
            .map_err(|_| ProgramRuntimeErrorV1::Compile)?;
        Ok(Self {
            preferred,
            alternatives: OpacityAlternativesV1::Unorm8 { from, through },
        })
    }

    /// Опорная физическая доля для исходного окружения.
    pub fn preferred(&self) -> f64 {
        self.preferred.value()
    }
}

/// Хроматический вклад опоры в одном применении, независимо от его светлоты.
#[derive(Debug, Clone, Copy)]
pub struct AuthoredColorCharacter(pub(crate) AuthoredCharacterKind);

#[derive(Debug, Clone, Copy)]
pub(crate) enum AuthoredCharacterKind {
    Fraction { strength: f64, at: Option<Srgb8> },
    Sample { sample: Srgb8, from: Option<Srgb8> },
}

impl AuthoredColorCharacter {
    /// `at` задаёт только исходную светлоту. Без образца используется светлота опоры.
    pub fn new(strength: f64, at: Option<Srgb8>) -> Result<Self, ProgramRuntimeErrorV1> {
        if !(0.0..=1.0).contains(&strength) {
            return Err(ProgramRuntimeErrorV1::Compile);
        }
        Ok(Self(AuthoredCharacterKind::Fraction {
            strength: if strength == 0.0 { 0.0 } else { strength },
            at,
        }))
    }

    /// Transfer the original physical sample from the reference pigment to this role.
    /// Without an explicit reference, the role's original pigment supplies it.
    pub fn from_sample(sample: Srgb8, from: Option<Srgb8>) -> Self {
        Self(AuthoredCharacterKind::Sample { sample, from })
    }
}

/// Непустое множество разрешённых физических пигментов. Порядок автора не задаёт предпочтение.
#[derive(Debug, Clone)]
pub struct AuthoredPigmentPalette(Vec<Srgb8>);

impl AuthoredPigmentPalette {
    /// Принимает уникальные sRGB8 в пределах размера секции переносимого графа.
    pub fn new(mut colors: Vec<Srgb8>) -> Result<Self, ProgramRuntimeErrorV1> {
        let limit = crate::program::wire::MAX_SECTION_ENTRIES_V1;
        if colors.is_empty() || colors.len() > limit as usize {
            return Err(ProgramRuntimeErrorV1::Compile);
        }
        colors.sort_unstable();
        if colors.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(ProgramRuntimeErrorV1::Compile);
        }
        Ok(Self(colors))
    }

    pub(crate) fn as_slice(&self) -> &[Srgb8] {
        &self.0
    }
    pub(crate) fn into_colors(self) -> Vec<Srgb8> {
        self.0
    }
}

/// Параметры выбора краски, привязанные к ролям и применениям графа.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct AuthoredColorOptions {
    /// Выводить неявные отношения из исходной палитры даже после замены опор.
    pub stable_relations: bool,
    /// Рецепты производного характера по индексам исходных применений (не повторных нанесений).
    pub characters: HashMap<usize, AuthoredColorCharacter>,
    /// Optional Oklab radius for preferring a clean paint, keyed by application.
    pub clean_radii: HashMap<usize, f64>,
    /// Original applications that explicitly choose visible color or physical pigment.
    pub application_matches: HashMap<usize, ColorMatch>,
    /// Явные границы выбора по индексам адаптивных ролей.
    pub role_limits: HashMap<usize, AuthoredRoleLimits>,
    /// Допустимые физические RGB8 исходной краски роли.
    pub role_palettes: HashMap<usize, AuthoredPigmentPalette>,
    /// Индексы адаптивных применений, сохраняющих свой видимый цвет исходной композиции.
    pub reference_tones: HashSet<usize>,
    /// Индекс повторного нанесения и индекс предыдущего применения той же роли.
    pub shared_paints: HashMap<usize, usize>,
    /// Явное предпочтение адаптивной роли.
    pub role_preferences: HashMap<usize, ColorRolePreference>,
    /// Применения, получающие непрозрачность из одного именованного входа.
    /// Ключ — индекс применения, значение — идентификатор входа у автора.
    /// Поле `Use::opacity` задаёт исходную физическую долю этого входа.
    pub opacity_ports: HashMap<usize, usize>,
    /// Additional opacity ports and their authored reference fractions, in paint order.
    /// Each multiplies the preceding paint, starting at the application's own opacity.
    pub opacity_factors: HashMap<usize, Vec<(usize, f64)>>,
    /// Порты, для которых долю выбирает Core. Остальные именованные порты наблюдаются.
    pub selected_opacities: HashMap<usize, AuthoredOpacityChoice>,
}

/// Node indices refer to the author's declaration; slots belong to these bytes.
pub struct EncodedColorComposition {
    /// Полная программа LCPW V3.
    pub bytes: Vec<u8>,
    /// Индексы входных узлов в порядке схемы наблюдения.
    pub inputs: Vec<usize>,
    /// Пары из индекса применения и уникального слота программы.
    pub outputs: Vec<(usize, u32)>,
    /// Происхождение внутренних адресов, на которые ссылается диагностика.
    pub origins: Vec<(u32, AuthoredColorOrigin)>,
}

/// Байты программы и адреса её применений для размещения на пиксельной сетке.
#[non_exhaustive]
pub struct EncodedColorGraph {
    /// Программа и обычные метаданные её кодирования.
    pub composition: EncodedColorComposition,
    /// Пары (индекс достижимого авторского применения, occurrence в этой программе).
    pub occurrences: Vec<(usize, u32)>,
    /// Индекс достижимой роли и адрес краски, которая получает её опорный цвет.
    pub anchor_targets: Vec<(usize, u32)>,
    /// Идентификатор авторского входа непрозрачности и его адрес в этой программе.
    pub opacity_ports: Vec<(usize, u32)>,
    /// Reachable authored opacity choices and their physical port IDs.
    pub selected_opacity_ports: Vec<(usize, u32)>,
}

/// Исходное применение или правило, для которого компилятор назначил адрес.
pub enum AuthoredColorOrigin {
    /// Target или occurrence локального применения.
    Use(usize),
    /// Правило WCAG локального применения.
    Contrast(usize),
    /// Два участника правила видимой различимости.
    Separation([usize; 2]),
    /// Применение, сравниваемое с собственной фактической подложкой.
    BackdropSeparation(usize),
    /// Соседние применения в порядке от тёмного к светлому.
    LightnessOrder([usize; 2]),
    /// Сильное и слабое применения по контрасту со своими подложками.
    ContrastOrder([usize; 2]),
    /// Участники правила исходной тональной иерархии.
    Hierarchy(Vec<usize>),
}

impl AuthoredColorGraph {
    /// Кодирует экспорты, их подложки, входы тональных кривых и связанные условия.
    pub fn encode(
        &self,
        outputs: &[usize],
        reference: bool,
    ) -> Result<EncodedColorComposition, ProgramRuntimeErrorV1> {
        Ok(self
            .encode_reachable(outputs, reference, None, None, false)?
            .composition)
    }

    /// Дополнительно возвращает адреса применений, включая вложенные и неэкспортированные.
    pub fn encode_with_occurrences(
        &self,
        outputs: &[usize],
        reference: bool,
    ) -> Result<EncodedColorGraph, ProgramRuntimeErrorV1> {
        self.encode_reachable(outputs, reference, None, None, true)
    }

    /// Учитывает явные предпочтения по индексам адаптивных ролей этой декларации.
    pub fn encode_with_role_preferences(
        &self,
        outputs: &[usize],
        reference: bool,
        preferences: &HashMap<usize, ColorRolePreference>,
    ) -> Result<EncodedColorGraph, ProgramRuntimeErrorV1> {
        self.encode_reachable(outputs, reference, Some(preferences), None, true)
    }

    /// Кодирует общие RGB, локальные материалы и предпочтения в едином графе.
    pub fn encode_with_options(
        &self,
        outputs: &[usize],
        reference: bool,
        options: &AuthoredColorOptions,
    ) -> Result<EncodedColorGraph, ProgramRuntimeErrorV1> {
        self.encode_reachable(
            outputs,
            reference,
            Some(&options.role_preferences),
            Some(options),
            true,
        )
    }
}

#[cfg(test)]
mod sampled_family_tests {
    use super::*;
    use crate::program_wire::{
        ProgramScenarioV1, ProgramSessionV1, ProgramSnapshotStateV1, compile_color_program,
    };

    #[test]
    fn rebinding_a_family_keeps_its_original_example_and_fixed_paints() -> Result<(), String> {
        let blue = Srgb8::new([0, 144, 255]);
        let plum = Srgb8::new([125, 70, 126]);
        let green = Srgb8::new([48, 164, 108]);
        let light_blue = Srgb8::new([197, 228, 255]);
        let fixed = Srgb8::new([5, 35, 33]);
        let paper = Srgb8::new([255; 3]);
        let ready = |s: &mut ProgramSessionV1| -> Result<Vec<Srgb8>, String> {
            let f = s
                .update_observed(1, &[ProgramScenarioV1::new(1, vec![paper])])
                .map_err(|e| format!("{e:?}"))?;
            if f.state() != ProgramSnapshotStateV1::Ready {
                return Err(format!("{:?}", f.state()));
            }
            Ok(f.outputs().iter().map(|row| row.source()).collect())
        };
        let mut graph = AuthoredColorGraph {
            roles: vec![
                AuthoredColorRole {
                    name: "palette".into(),
                    anchor: plum,
                    fixed: false,
                    neutral: false,
                },
                AuthoredColorRole {
                    name: "outline".into(),
                    anchor: fixed,
                    fixed: true,
                    neutral: false,
                },
            ],
            nodes: vec![AuthoredColorNode::Input {
                name: "paper".into(),
                reference: Some(paper),
            }],
            relations: vec![],
        };
        for role in [0, 0, 1] {
            graph.nodes.push(AuthoredColorNode::Use {
                role,
                backdrop: 0,
                opacity: 1.0,
                contrast: None,
                tone: None,
            });
        }
        let mut options = AuthoredColorOptions::default();
        options.role_limits.insert(
            0,
            AuthoredRoleLimits {
                identity: AuthoredColorIdentity {
                    chroma: Some(AuthoredChroma::Relative([1.0, 1.0])),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        options.characters.insert(
            1,
            AuthoredColorCharacter::from_sample(light_blue, Some(blue)),
        );
        options
            .characters
            .insert(2, AuthoredColorCharacter::from_sample(plum, None));
        let encode = |graph: &AuthoredColorGraph| {
            graph
                .encode_with_options(&[1, 2, 3], true, &options)
                .map_err(|e| format!("{e:?}"))
        };
        let encoded = encode(&graph)?;
        let mut session = compile_color_program(&encoded.composition.bytes)
            .and_then(|c| c.instantiate(1))
            .map_err(|e| format!("{e:?}"))?;
        let expected_sample = |pigment| {
            crate::color_intent::DerivedCharacterV1::from_sample(pigment, blue, light_blue)
                .map(|s| s.anchor())
                .map_err(|e| format!("{e:?}"))
        };
        assert_eq!(ready(&mut session)?, [expected_sample(plum)?, plum, fixed]);
        for pigment in [green, blue, plum] {
            let edits: Vec<_> = encoded
                .anchor_targets
                .iter()
                .filter(|(role, _)| *role == 0)
                .map(|&(_, target)| (target, pigment))
                .collect();
            session = session
                .with_anchors(&edits)
                .map_err(|e| format!("{e:?}"))?
                .ok_or("color change should open an edited session")?;
            assert_eq!(
                ready(&mut session)?,
                [expected_sample(pigment)?, pigment, fixed]
            );
        }

        options
            .characters
            .insert(1, AuthoredColorCharacter::from_sample(blue, Some(paper)));
        assert!(graph.encode_with_options(&[1], true, &options).is_err());
        // A malformed producer bypassing the native writer must also get a decode error.
        let mut bad = encoded.composition.bytes;
        let registered = [6, 125, 70, 126, 0, 144, 255, 197, 228, 255];
        let start = bad
            .windows(registered.len())
            .position(|w| w == registered)
            .ok_or("missing V3 sampled target")?;
        bad[start + 4..start + 7].copy_from_slice(&paper.bytes());
        assert!(compile_color_program(&bad).is_err());
        Ok(())
    }

    #[test]
    fn relative_chroma_rebinds_a_finite_palette_to_gray() -> Result<(), ProgramRuntimeErrorV1> {
        let black = Srgb8::new([0; 3]);
        let blue = Srgb8::new([22, 138, 242]);
        let graph = AuthoredColorGraph {
            roles: vec![AuthoredColorRole {
                name: "ink".into(),
                anchor: blue,
                fixed: false,
                neutral: false,
            }],
            nodes: vec![
                AuthoredColorNode::Input {
                    name: "paper".into(),
                    reference: None,
                },
                AuthoredColorNode::Use {
                    role: 0,
                    backdrop: 0,
                    opacity: 1.0,
                    contrast: None,
                    tone: None,
                },
            ],
            relations: vec![],
        };
        let mut options = AuthoredColorOptions::default();
        let low = 2.0_f64 / 3.0;
        options.role_limits.insert(
            0,
            AuthoredRoleLimits {
                identity: AuthoredColorIdentity {
                    chroma: Some(AuthoredChroma::Relative([low, 1.0])),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        options
            .role_palettes
            .insert(0, AuthoredPigmentPalette::new(vec![black])?);
        options
            .characters
            .insert(1, AuthoredColorCharacter::new(1.0, None)?);
        options
            .role_preferences
            .insert(0, ColorRolePreference::Pigment);
        let encoded = graph.encode_with_options(&[1], false, &options)?;
        let mut bytes = encoded.composition.bytes;
        let mut original = compile_color_program(&bytes)?.instantiate(1)?;
        let paper = [ProgramScenarioV1::new(1, vec![Srgb8::new([255; 3])])];
        assert_eq!(
            original.update_observed(1, &paper)?.state(),
            ProgramSnapshotStateV1::Unsatisfied
        );
        let mut gray = original
            .with_anchors(&[(encoded.anchor_targets[0].1, Srgb8::new([119; 3]))])?
            .ok_or(ProgramRuntimeErrorV1::Compile)?;
        let ready = gray.update_observed(1, &paper)?;
        assert_eq!(ready.state(), ProgramSnapshotStateV1::Ready);
        assert_eq!(ready.outputs()[0].source(), black);

        let at = bytes
            .windows(9)
            .position(|v| v[0] == 8 && v[1..] == low.to_le_bytes())
            .ok_or(ProgramRuntimeErrorV1::Compile)?;
        bytes[at] |= 2;
        assert!(compile_color_program(&bytes).is_err());
        Ok(())
    }
}
