//! Семантические декларации клиентской композиции на границе Program wire.
use super::ProgramRuntimeErrorV1;
use crate::Srgb8;
use crate::wcag22::Wcag22CriterionV1;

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
    /// Повторное нанесение выбранной краски с собственным материалом и подложкой.
    Reapply {
        /// Предшествующее применение, с которым совпадают выбранные RGB.
        application: usize,
        /// Видимая подложка повторного нанесения.
        backdrop: usize,
        /// Абсолютная непрозрачность этого слоя.
        opacity: f64,
        /// Обязательная проверка локальной читаемости.
        contrast: Option<Wcag22CriterionV1>,
    },
}

impl AuthoredColorNode {
    /// Подложка и непрозрачность локального применения.
    pub fn material(&self) -> Option<(usize, f64)> {
        match self {
            Self::Use {
                backdrop, opacity, ..
            }
            | Self::Reapply {
                backdrop, opacity, ..
            } => Some((*backdrop, *opacity)),
            Self::Input { .. } => None,
        }
    }
}

#[derive(Debug)]
/// Условие над видимыми цветами нескольких применений.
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
}

/// Исходное применение или правило, для которого компилятор назначил адрес.
pub enum AuthoredColorOrigin {
    /// Target или occurrence локального применения.
    Use(usize),
    /// Правило WCAG локального применения.
    Contrast(usize),
    /// Два участника правила видимой различимости.
    Separation([usize; 2]),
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
        self.encode_reachable(outputs, reference, None)
    }

    /// Дополнительно возвращает адреса применений, включая вложенные и неэкспортированные.
    pub fn encode_with_occurrences(
        &self,
        outputs: &[usize],
        reference: bool,
    ) -> Result<EncodedColorGraph, ProgramRuntimeErrorV1> {
        let mut occurrences = Vec::new();
        let composition = self.encode_reachable(outputs, reference, Some(&mut occurrences))?;
        Ok(EncodedColorGraph {
            composition,
            occurrences,
        })
    }
}
