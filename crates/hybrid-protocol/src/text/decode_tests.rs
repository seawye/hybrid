//! Cost and robustness of decoding text components and items from untrusted input.

use super::Component;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// A component whose content type is guessed (no `type`) and that carries both `selector` and
/// `nbt` keys: its `separator` is tried by two content types.
fn shared_separators(levels: usize) -> Value {
    let mut v = json!({"selector": "@a", "nbt": "x", "separator": 5});
    for _ in 0..levels {
        v = json!({"selector": "@a", "nbt": "x", "separator": v});
    }
    v
}

#[test]
fn nested_shared_separators_decode_in_linear_time() {
    let v = shared_separators(64);
    let started = Instant::now();
    assert!(Component::try_from_json(&v).is_err());
    let tag = super::decode::JsonIn(&v);
    let nbt = super::decode::Input::to_tag(&tag).expect("converts");
    assert!(Component::try_from_nbt(&nbt).is_err());
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_valid_shared_separator_still_decodes() {
    let v = json!({"selector": "@a", "nbt": "x", "separator": {"text": ", "}});
    let c = Component::try_from_json(&v).expect("decodes");
    assert!(matches!(
        c.content,
        super::Content::Selector {
            separator: Some(_),
            ..
        }
    ));
}

/// xorshift64*: deterministic input for the robustness checks.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> usize {
        usize::try_from(self.next().checked_rem(n).unwrap_or(0)).unwrap_or(0)
    }
}

const KEYS: [&str; 16] = [
    "text",
    "translate",
    "with",
    "selector",
    "nbt",
    "separator",
    "extra",
    "type",
    "fallback",
    "hover_event",
    "action",
    "value",
    "click_event",
    "url",
    "object",
    "entity",
];

fn random_value(rng: &mut Rng, depth: usize) -> Value {
    if depth == 0 {
        return json!("x");
    }
    match rng.below(6) {
        0 => json!("t"),
        1 => json!(rng.below(3)),
        2 => Value::Array(
            (0..rng.below(4))
                .map(|_| random_value(rng, depth.saturating_sub(1)))
                .collect(),
        ),
        _ => {
            let mut m = serde_json::Map::new();
            for _ in 0..rng.below(5) {
                let key = KEYS.get(rng.below(16)).copied().unwrap_or("text");
                m.insert(key.to_owned(), random_value(rng, depth.saturating_sub(1)));
            }
            Value::Object(m)
        }
    }
}

#[test]
fn random_components_decode_without_panics_in_bounded_time() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let started = Instant::now();
    for _ in 0..3000 {
        let v = random_value(&mut rng, 12);
        if let Ok(c) = Component::try_from_json(&v) {
            let _ = c.to_string_in(&|_| None);
        }
    }
    assert!(started.elapsed() < Duration::from_secs(20));
}

#[test]
fn random_item_bytes_decode_without_panics() {
    let mut rng = Rng(0xD1B5_4A32_D192_ED03);
    for _ in 0..3000 {
        // A present stack of one item with one added component, then random bytes.
        let mut bytes = vec![1, 1, 1, 0];
        bytes.extend((0..rng.below(64)).map(|_| rng.next().to_le_bytes()[0]));
        let mut r = crate::codec::Reader::new(&bytes);
        let _ = crate::item::ItemStack::decode_untrusted(&mut r, &crate::item::InstalledRegistries);
    }
}
