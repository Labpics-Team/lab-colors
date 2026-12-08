//! Оценка выпущенных cleanliness-профилей и контекстные отношения.
//!
//! Живая проекция `assessment` сохраняет результат объявленной конвенции над
//! финальными точками Program. Она не подменяет контекстное отношение Cleaner
//! или человеческую оценку композиции. Физическая композиция и классификатор
//! остаются у существующего evaluator; числового балла здесь нет.

pub(crate) mod assessment;
mod gray_swatch;
pub(crate) mod material_selection;
pub(crate) mod raster_reference;

#[allow(
    dead_code,
    reason = "внутренний корпус проверяет форму отношений; допущенного runtime-оценщика пока нет"
)]
pub(crate) mod relation_corpus;
