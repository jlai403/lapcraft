pub const FONT: &str = "Geist";
pub const MONO: &str = "Geist Mono";

pub const BACKGROUND: u32 = 0x0d1114;
pub const PANEL: u32 = 0x12181c;
pub const PANEL_RAISED: u32 = 0x1a2226;
pub const HAIRLINE: u32 = 0x2c3944;
pub const BORDER_SOFT: u32 = 0x1e262b;
pub const TEXT: u32 = 0xf8fafc;
pub const MUTED: u32 = 0x94a3b8;
pub const MUTED_DIM: u32 = 0x7a8a9a;

pub const MINT: u32 = 0x34d399;
pub const CYAN: u32 = 0x38bdf8;
pub const AMBER: u32 = 0xfbbf24;
pub const RED: u32 = 0xf43f5e;

pub const TYRE_COLORS: [u32; 13] = [
    0xf8fafc, 0xfbbf24, 0xf43f5e, 0xf8fafc, 0xfbbf24, 0xf43f5e, 0xf8fafc, 0xfbbf24, 0xf43f5e,
    0x22c55e, 0x3b82f6, 0xc08a5a, 0xbae6fd,
];

pub fn tint(hex: u32, alpha: u8) -> gpui::Rgba {
    gpui::rgba((hex << 8) | u32::from(alpha))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tint_put_alpha_last() {
        let color = tint(MINT, 0x26);
        assert_eq!(color.r, 0x34 as f32 / 255.0);
        assert_eq!(color.g, 0xd3 as f32 / 255.0);
        assert_eq!(color.b, 0x99 as f32 / 255.0);
        assert_eq!(color.a, 0x26 as f32 / 255.0);
    }
}
