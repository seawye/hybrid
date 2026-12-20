//! Colour changing tags (`<gradient>`, `<rainbow>`, `<pride>`, `<transition>`) with Adventure's
//! arithmetic: the same float and double steps give the same colours.

use super::component::{Component, Content, TextColor};
use super::mini::{color, java_double};
use crate::Color;

#[derive(Clone, Debug)]
enum Kind {
    Gradient {
        colors: Vec<TextColor>,
        phase: f64,
        multiplier: f64,
        index: i64,
    },
    Rainbow {
        reversed: bool,
        divided_phase: f64,
        index: i64,
    },
}

/// The state of one colour changing tag (`AbstractColorChangingTag`).
#[derive(Clone, Debug)]
pub(crate) struct Changer {
    kind: Kind,
    size: usize,
    disabled_below: Option<usize>,
}

impl Changer {
    /// `<gradient:colors..:phase>`; `None` where Adventure refuses the arguments.
    pub(crate) fn gradient(args: &[String]) -> Option<Changer> {
        let mut colors = Vec::new();
        let mut phase = 0.0;
        let mut iter = args.iter().peekable();
        while let Some(arg) = iter.next() {
            if let Some(c) = color(arg) {
                colors.push(c);
                continue;
            }
            if iter.peek().is_some() {
                return None;
            }
            phase = java_double(arg)?;
            if !(-1.0..=1.0).contains(&phase) {
                return None;
            }
        }
        if colors.len() == 1 {
            return None;
        }
        Some(Changer::gradient_of(colors, phase))
    }

    /// A gradient over colours (white to black without any).
    pub(crate) fn gradient_of(mut colors: Vec<TextColor>, mut phase: f64) -> Changer {
        if colors.is_empty() {
            colors = vec![
                TextColor::rgb(Color::rgb(0xFF_FFFF)),
                TextColor::rgb(Color::rgb(0)),
            ];
        }
        if phase < 0.0 {
            phase += 1.0;
            colors.reverse();
        }
        Changer::of(Kind::Gradient {
            colors,
            phase,
            multiplier: 1.0,
            index: 0,
        })
    }

    /// `<rainbow:[!][phase]>`.
    pub(crate) fn rainbow(arg: Option<&str>) -> Option<Changer> {
        let mut reversed = false;
        let mut phase = 0i32;
        if let Some(value) = arg {
            let value = match value.strip_prefix('!') {
                Some(rest) => {
                    reversed = true;
                    rest
                }
                None => value,
            };
            if !value.is_empty() {
                phase = value.parse().ok()?;
            }
        }
        Some(Changer::of(Kind::Rainbow {
            reversed,
            divided_phase: f64::from(phase) / 10.0,
            index: 0,
        }))
    }

    fn of(kind: Kind) -> Changer {
        Changer {
            kind,
            size: 0,
            disabled_below: None,
        }
    }

    /// Starts over the characters it spans (`postVisit` and `init`).
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "the casts of Adventure's float and double arithmetic"
    )]
    pub(crate) fn start(&mut self, size: usize) {
        self.size = size;
        let size = size as f64;
        match &mut self.kind {
            Kind::Gradient {
                colors,
                phase,
                multiplier,
                index,
            } => {
                let steps = colors.len().saturating_sub(1) as f64;
                *multiplier = if self.size == 1 {
                    0.0
                } else {
                    steps / (size - 1.0)
                };
                *phase *= steps;
                *index = 0;
            }
            Kind::Rainbow {
                reversed, index, ..
            } => {
                if *reversed {
                    *index = self.size as i64 - 1;
                }
            }
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "the casts of Adventure's float and double arithmetic"
    )]
    fn advance(&mut self) {
        let size = self.size as i64;
        match &mut self.kind {
            Kind::Gradient { index, .. } => *index += 1,
            Kind::Rainbow {
                reversed, index, ..
            } => {
                if !*reversed {
                    *index += 1;
                } else if *index == 0 {
                    *index = size - 1;
                } else {
                    *index -= 1;
                }
            }
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "the casts of Adventure's float and double arithmetic"
    )]
    fn color(&self) -> TextColor {
        match &self.kind {
            Kind::Gradient {
                colors,
                phase,
                multiplier,
                index,
            } => {
                let len = colors.len().max(1) as i64;
                let position = *index as f64 * multiplier + phase;
                let low_unclamped = position.floor() as i32;
                let high = i64::from(position.ceil() as i32) % len;
                let low = i64::from(low_unclamped) % len;
                let pick = |i: i64| {
                    usize::try_from(i)
                        .ok()
                        .and_then(|i| colors.get(i))
                        .copied()
                        .unwrap_or(TextColor::WHITE)
                };
                lerp(
                    position as f32 - low_unclamped as f32,
                    pick(low),
                    pick(high),
                )
            }
            Kind::Rainbow {
                divided_phase,
                index,
                ..
            } => {
                let i = *index as f32;
                let hue = ((f64::from(i / self.size as f32) + divided_phase) % 1.0) as f32;
                hsv(hue, 1.0, 1.0)
            }
        }
    }

    /// `MiniMessageParser.handleModifying`: the tag applied to a component and its children.
    pub(crate) fn modify(&mut self, current: &Component, depth: usize) -> Component {
        let mut out = self.apply(current, depth);
        for child in &current.children {
            let child = self.modify(child, depth + 1);
            if child != Component::empty() {
                out.children.push(child);
            }
        }
        out
    }

    /// `AbstractColorChangingTag.apply` (virtual components off, as on Paper).
    fn apply(&mut self, current: &Component, depth: usize) -> Component {
        let open = self.disabled_below.is_none_or(|d| depth <= d);
        if open && current.style.color.is_none() {
            self.disabled_below = None;
            return match &current.content {
                Content::Text(text) if !text.is_empty() => {
                    let mut parent = Component::empty();
                    for c in text.chars() {
                        let mut letter = Component::text(c.to_string());
                        letter.style = current.style.clone();
                        letter.style.color = Some(self.color());
                        self.advance();
                        parent.children.push(letter);
                    }
                    parent
                }
                Content::Text(_) => {
                    let mut empty = Component::empty();
                    empty.style = current.style.clone();
                    empty
                }
                _ => {
                    let mut c = without_children(current);
                    c.style.color = Some(self.color());
                    self.advance();
                    c
                }
            };
        }
        if self.disabled_below.is_none_or(|d| depth < d) {
            self.disabled_below = Some(depth);
        }
        if let Content::Text(text) = &current.content {
            for _ in text.chars() {
                self.advance();
            }
        }
        without_children(current)
    }
}

fn without_children(c: &Component) -> Component {
    Component {
        content: c.content.clone(),
        style: c.style.clone(),
        children: Vec::new(),
    }
}

/// `TextColor.lerp`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Math.round of Adventure's float arithmetic"
)]
fn lerp(t: f32, a: TextColor, b: TextColor) -> TextColor {
    let t = t.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| {
        let (a, b) = (i32::from(a), i32::from(b));
        let v = a as f32 + t * (b - a) as f32;
        let rounded = (f64::from(v) + 0.5).floor() as i32;
        rounded.to_le_bytes()[0]
    };
    let (a, b) = (a.color(), b.color());
    TextColor::rgb(Color::new(
        channel(a.red(), b.red()),
        channel(a.green(), b.green()),
        channel(a.blue(), b.blue()),
    ))
}

/// `TextColor.color(HSVLike)`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "Java's (int) casts"
)]
fn hsv(h: f32, s: f32, v: f32) -> TextColor {
    let rgb = |r: f32, g: f32, b: f32| {
        let c = |x: f32| ((x * 255.0) as i32).to_le_bytes()[0];
        TextColor::rgb(Color::new(c(r), c(g), c(b)))
    };
    if s == 0.0 {
        return rgb(v, v, v);
    }
    let h = h * 6.0;
    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i {
        0 => rgb(v, t, p),
        1 => rgb(q, v, p),
        2 => rgb(p, v, t),
        3 => rgb(p, q, v),
        4 => rgb(t, p, v),
        _ => rgb(v, p, q),
    }
}

/// `TransitionTag.color`.
#[allow(clippy::cast_precision_loss, reason = "Adventure's float arithmetic")]
pub(crate) fn transition_color(colors: &[TextColor], phase: f32, negative: bool) -> TextColor {
    let steps_count = colors.len().saturating_sub(1) as f32;
    let steps = 1.0 / steps_count;
    for i in 1..colors.len() {
        let val = i as f32 * steps;
        if val >= phase {
            let factor = 1.0 + (phase - val) * steps_count;
            let (Some(&prev), Some(&this)) = (colors.get(i - 1), colors.get(i)) else {
                break;
            };
            return if negative {
                lerp(1.0 - factor, this, prev)
            } else {
                lerp(factor, prev, this)
            };
        }
    }
    colors.first().copied().unwrap_or(TextColor::WHITE)
}

/// The colours of a `<pride>` flag.
pub(crate) fn pride_colors(flag: &str) -> Option<Vec<TextColor>> {
    let rgb: &[u32] = match flag {
        "pride" => &[
            0xE5_0000, 0xFF_8D00, 0xFF_EE00, 0x02_8121, 0x00_4CFF, 0x77_0088,
        ],
        "progress" => &[
            0xFF_FFFF, 0xFF_AFC7, 0x73_D7EE, 0x61_3915, 0x00_0000, 0xE5_0000, 0xFF_8D00, 0xFF_EE00,
            0x02_8121, 0x00_4CFF, 0x77_0088,
        ],
        "trans" => &[0x5B_CFFB, 0xF5_ABB9, 0xFF_FFFF, 0xF5_ABB9, 0x5B_CFFB],
        "bi" => &[0xD6_0270, 0x9B_4F96, 0x00_38A8],
        "pan" => &[0xFF_1C8D, 0xFF_D700, 0x1A_B3FF],
        "nb" => &[0xFC_F431, 0xFC_FCFC, 0x9D_59D2, 0x28_2828],
        "lesbian" => &[0xD6_2800, 0xFF_9B56, 0xFF_FFFF, 0xD4_62A6, 0xA4_0062],
        "ace" => &[0x00_0000, 0xA4_A4A4, 0xFF_FFFF, 0x81_0081],
        "agender" => &[
            0x00_0000, 0xBA_BABA, 0xFF_FFFF, 0xBA_F484, 0xFF_FFFF, 0xBA_BABA, 0x00_0000,
        ],
        "demisexual" => &[0x00_0000, 0xFF_FFFF, 0x6E_0071, 0xD3_D3D3],
        "genderqueer" => &[0xB5_7FDD, 0xFF_FFFF, 0x49_821E],
        "genderfluid" => &[0xFE_76A2, 0xFF_FFFF, 0xBF_12D7, 0x00_0000, 0x30_3CBE],
        "intersex" => &[0xFF_D800, 0x79_02AA, 0xFF_D800],
        "aro" => &[0x3B_A740, 0xA8_D47A, 0xFF_FFFF, 0xAB_ABAB, 0x00_0000],
        "femboy" => &[
            0xD2_60A5, 0xE4_AFCD, 0xFE_FEFE, 0x57_CEF8, 0xFE_FEFE, 0xE4_AFCD, 0xD2_60A5,
        ],
        "intersex inclusive" => &[
            0xFF_D800, 0x79_02AA, 0xFF_D800, 0xFF_FFFF, 0xFF_AFC7, 0x73_D7EE, 0x61_3915, 0x00_0000,
            0xE5_0000, 0xFF_8D00, 0xFF_EE00, 0x02_8121, 0x00_4CFF, 0x77_0088,
        ],
        "baker" => &[
            0xCD_66FF, 0xFF_6599, 0xFE_0000, 0xFE_9900, 0xFF_FF01, 0x00_9900, 0x00_99CB, 0x35_0099,
            0x99_0099,
        ],
        "philly" => &[
            0x00_0000, 0x78_4F17, 0xFE_0000, 0xFD_8C00, 0xFF_E500, 0x11_9F0B, 0x06_44B3, 0xC2_2EDC,
        ],
        "queer" => &[
            0x00_0000, 0x9A_D9EA, 0x00_A3E8, 0xB5_E51D, 0xFF_FFFF, 0xFF_C90D, 0xFC_6667, 0xFE_AEC9,
            0x00_0000,
        ],
        "gay" => &[
            0x07_8E70, 0x26_CEAA, 0x98_E8C1, 0xFF_FFFF, 0x7B_ADE2, 0x50_49CB, 0x3D_1A78,
        ],
        "bigender" => &[
            0xC4_79A0, 0xEC_A6CB, 0xD5_C7E8, 0xFF_FFFF, 0xD5_C7E8, 0x9A_C7E8, 0x6C_83CF,
        ],
        "demigender" => &[
            0x7F_7F7F, 0xC3_C3C3, 0xFB_FF74, 0xFF_FFFF, 0xFB_FF74, 0xC3_C3C3, 0x7F_7F7F,
        ],
        _ => return None,
    };
    Some(rgb.iter().map(|&c| TextColor::rgb(Color::rgb(c))).collect())
}
