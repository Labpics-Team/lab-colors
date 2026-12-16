/// Метод сетки: sRGB 8-битный куб, сэмплированный каждое 8-е кодовое значение по
/// каналу → 32³ = 32768 представимых (в гамме по построению) цветов.
pub(crate) fn rgb_cube(mut f: impl FnMut([u8; 3])) {
    let vals: Vec<u8> = (0u16..256).step_by(8).map(|v| v as u8).collect();
    for &r in &vals {
        for &g in &vals {
            for &b in &vals {
                f([r, g, b]);
            }
        }
    }
}
