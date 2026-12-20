//! [`Color`]: an RGB colour for texts, dyed items, potions and model data.

/// An RGB colour (`0xRRGGBB`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Color(u32);

impl Color {
    /// A colour from `0xRRGGBB`; higher bits are dropped.
    #[must_use]
    pub const fn rgb(rgb: u32) -> Color {
        Color(rgb & 0x00FF_FFFF)
    }

    /// A colour from its red, green and blue parts.
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Color {
        Color(((red as u32) << 16) | ((green as u32) << 8) | blue as u32)
    }

    /// A colour from `#RRGGBB` (the `#` is optional); `None` for anything else.
    pub fn hex(hex: &str) -> Option<Color> {
        let digits = hex.strip_prefix('#').unwrap_or(hex);
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok().map(Color)
    }

    /// The colour as `0xRRGGBB`.
    pub const fn value(self) -> u32 {
        self.0
    }

    /// The red part.
    pub const fn red(self) -> u8 {
        self.0.to_be_bytes()[1]
    }

    /// The green part.
    pub const fn green(self) -> u8 {
        self.0.to_be_bytes()[2]
    }

    /// The blue part.
    pub const fn blue(self) -> u8 {
        self.0.to_be_bytes()[3]
    }

    /// The colour as `#rrggbb`, as texts write it.
    pub fn to_hex(self) -> String {
        format!("#{:06x}", self.0)
    }
}

impl From<u32> for Color {
    fn from(rgb: u32) -> Color {
        Color::rgb(rgb)
    }
}
