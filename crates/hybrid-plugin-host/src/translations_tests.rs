//! Plugin translation tests: patterns, the locale fallback, rendering and the byte scan.

use hybrid_nbt::{Compound, List, Tag};

use super::{Part, Pattern, Translations};

fn translations() -> Translations {
    Translations::new(&["minecraft:system_chat"])
}

fn text(tag: &Tag) -> String {
    let mut out = String::new();
    shown(tag, &mut out);
    out
}

fn shown(tag: &Tag, out: &mut String) {
    match tag {
        Tag::String(s) => out.push_str(s),
        Tag::Compound(c) => {
            if let Some(Tag::String(s)) = c.get("text") {
                out.push_str(s);
            }
            if let Some(Tag::String(k)) = c.get("translate") {
                out.push('[');
                out.push_str(k);
                if let Some(Tag::List(l)) = c.get("with") {
                    for a in &l.0 {
                        out.push('|');
                        shown(a, out);
                    }
                }
                out.push(']');
            }
            if let Some(Tag::List(l)) = c.get("extra") {
                l.0.iter().for_each(|t| shown(t, out));
            }
        }
        _ => {}
    }
}

fn translatable(key: &str, args: Vec<Tag>) -> Compound {
    Compound::new()
        .with("translate", key.to_owned())
        .with("with", Tag::List(List(args)))
}

fn render(t: &Translations, value: &mut Compound, locale: &str) -> bool {
    t.catalog().render(value, locale)
}

#[test]
fn patterns_parse_like_vanilla() {
    let parts = |raw: &str| Pattern::parse(raw).parts.map(Vec::from);
    let t = |s: &str| Part::Text(s.into());
    assert_eq!(
        parts("Hi %s, %2$s and %1$s: 100%%"),
        Some(vec![
            t("Hi "),
            Part::Arg(0),
            t(", "),
            Part::Arg(1),
            t(" and "),
            Part::Arg(0),
            t(": 100%")
        ])
    );
    assert_eq!(parts("%0$s"), Some(vec![Part::Arg(usize::MAX)]));
    for invalid in ["%d", "50% off", "end %", "%1$d", "%1$%", "%1$", "%x$s"] {
        assert_eq!(parts(invalid), None, "{invalid}");
    }
    let p = Pattern::parse("%s and %s");
    assert!(p.pieces(2).is_some());
    assert!(
        p.pieces(1).is_none(),
        "a missing argument shows the raw pattern"
    );
}

#[test]
fn locales_fall_back_like_adventure() {
    let t = translations();
    t.register(1, "en_us", br#"{"k": "en", "only_en": "only en"}"#)
        .unwrap();
    t.register(1, "ru", br#"{"k": "ru"}"#).unwrap();
    t.register(1, "de_de", br#"{"k": "de_de"}"#).unwrap();
    let c = t.catalog();
    let raw = |key: &str, locale: &str| c.pattern(key, locale).map(|p| p.raw().to_owned());
    assert_eq!(
        raw("k", "ru_ru").as_deref(),
        Some("ru"),
        "the language alone"
    );
    assert_eq!(
        raw("k", "de_de").as_deref(),
        Some("de_de"),
        "the exact locale"
    );
    assert_eq!(raw("k", "de_at").as_deref(), Some("en"), "no de: en_us");
    assert_eq!(raw("only_en", "ru_ru").as_deref(), Some("only en"));
    assert_eq!(raw("missing", "en_us"), None);

    // The plugin's default locale comes before en_us.
    t.set_default(1, "de_de").unwrap();
    assert_eq!(
        t.catalog().pattern("k", "fr_fr").map(Pattern::raw),
        Some("de_de")
    );

    // The first plugin in load order that has the key wins, over all its locales.
    // A plugin's whole fallback comes before the next plugin's patterns.
    t.register(0, "en_us", br#"{"k": "first"}"#).unwrap();
    let c = t.catalog();
    assert_eq!(c.pattern("k", "fr_fr").map(Pattern::raw), Some("first"));
    assert_eq!(c.pattern("k", "ru_ru").map(Pattern::raw), Some("first"));
    // A later registration of a key replaces it.
    t.register(1, "ru", br#"{"k": "ru 2"}"#).unwrap();
    t.clear(0);
    assert_eq!(
        t.catalog().pattern("k", "ru_ru").map(Pattern::raw),
        Some("ru 2")
    );
}

#[test]
fn registrations_are_checked() {
    let t = translations();
    assert!(t.register(1, "en us", b"{}").is_err());
    assert!(t.register(1, "en_us", b"[1]").is_err());
    assert!(t.register(1, "en_us", br#"{"k": 1}"#).is_err());
    assert!(!t.active(), "nothing was added");
    assert_eq!(
        t.register(1, "EN_US", br#"{"k": "v"}"#),
        Ok(true),
        "the interest starts"
    );
    assert_eq!(
        t.catalog().pattern("k", "en_us").map(Pattern::raw),
        Some("v")
    );
}

#[test]
fn texts_render_with_arguments_children_and_style() {
    let t = translations();
    t.register(
        1,
        "en_us",
        br#"{"greet": "Hi %s, from %s!", "name": "the %s", "bad": "50% off"}"#,
    )
    .unwrap();
    let inner = translatable("name", vec![Tag::String("server".into())]);
    let mut c = translatable(
        "greet",
        vec![Tag::String("Ann".into()), Tag::Compound(inner)],
    )
    .with("color", "gold".to_owned())
    .with("extra", Tag::List(List(vec![Tag::String(" (1)".into())])));
    let mut value = Compound::new().with("content", Tag::Compound(c.clone()));
    assert!(render(&t, &mut value, "ru_ru"));
    let content = value.get("content").unwrap();
    assert_eq!(text(content), "Hi Ann, from the server! (1)");
    let Tag::Compound(out) = content else {
        panic!()
    };
    assert_eq!(out.get("color"), Some(&Tag::String("gold".into())));
    assert!(out.get("translate").is_none() && out.get("with").is_none());

    // An invalid pattern is shown as written, as Vanilla does.
    c = translatable("bad", Vec::new());
    let mut value = Compound::new().with("content", Tag::Compound(c));
    assert!(render(&t, &mut value, "en_us"));
    assert_eq!(text(value.get("content").unwrap()), "50% off");

    // Vanilla keys stay, their plugin arguments render.
    let vanilla = translatable(
        "chat.type.text",
        vec![Tag::Compound(translatable("name", vec![Tag::Int(7)]))],
    );
    let mut value = Compound::new().with("content", Tag::Compound(vanilla));
    assert!(render(&t, &mut value, "en_us"));
    assert_eq!(
        text(value.get("content").unwrap()),
        "[chat.type.text|the 7]"
    );
}

#[test]
fn item_stacks_keep_their_texts() {
    let t = translations();
    t.register(1, "en_us", br#"{"k": "v"}"#).unwrap();
    let name = Tag::Compound(translatable("k", Vec::new()));
    let stack = Compound::new()
        .with("id", "minecraft:stone".to_owned())
        .with("count", Tag::Int(1))
        .with(
            "components",
            Compound::new().with("minecraft:custom_name", name.clone()),
        );
    let mut value = Compound::new().with("item", Tag::Compound(stack.clone()));
    assert!(!render(&t, &mut value, "en_us"));
    assert_eq!(value.get("item"), Some(&Tag::Compound(stack)));
}

/// A protocol whose bodies are an id byte and a network NBT text.
struct Chat;

impl crate::packets::PacketProtocol for Chat {
    fn version(&self) -> i32 {
        0
    }
    fn names(&self, _: u32, _: u32) -> &'static [&'static str] {
        &["minecraft:system_chat"]
    }
    fn interest(&self, _: &[crate::packets::PacketInterest]) {}
    fn decode_value(&self, _: u32, _: u32, body: &[u8]) -> Result<Compound, (i32, String)> {
        let mut rest = &body[1..];
        let tag =
            hybrid_nbt::read::read_network(&mut rest, &mut hybrid_nbt::Budget::new(1 << 20, 64))
                .ok()
                .flatten()
                .ok_or((1, String::new()))?;
        Ok(Compound::new().with("content", tag))
    }
    fn encode_value(
        &self,
        _: u32,
        _: u32,
        id: i32,
        value: &Compound,
    ) -> Result<Vec<u8>, (i32, String)> {
        Ok(body(id, value.get("content").ok_or((1, String::new()))?))
    }
}

fn body(id: i32, tag: &Tag) -> Vec<u8> {
    let mut out = vec![u8::try_from(id).unwrap_or(0)];
    let _ = hybrid_nbt::write::write_network(tag, &mut out);
    out
}

#[test]
fn bodies_without_a_registered_key_stay_as_they_are() {
    let t = translations();
    let mine = body(0, &Tag::Compound(translatable("plugin.key", Vec::new())));
    assert_eq!(t.apply(&Chat, 1, 0, &mine), None, "no pattern at all");
    t.register(1, "en_us", br#"{"plugin.key": "Rendered"}"#)
        .unwrap();
    t.set_locale(1, "ru_ru");

    let vanilla = body(
        0,
        &Tag::Compound(translatable("multiplayer.player.joined", Vec::new())),
    );
    assert_eq!(t.apply(&Chat, 1, 0, &vanilla), None, "a Vanilla key");
    let plain = body(0, &Tag::String("plugin.key".into()));
    assert_eq!(t.apply(&Chat, 1, 0, &plain), None, "the key as plain text");
    assert_eq!(t.apply(&Chat, 1, 5, &mine), None, "no text packet");

    // A text the Layer rendered already (the same key in Adventure's catalog) has no key left.
    let rendered = body(
        0,
        &Tag::Compound(Compound::new().with("text", "Rendered".to_owned())),
    );
    assert_eq!(t.apply(&Chat, 1, 0, &rendered), None);

    let out = t
        .apply(&Chat, 1, 0, &mine)
        .expect("a registered key renders");
    let value = crate::packets::PacketProtocol::decode_value(&Chat, 0, 0, &out).unwrap();
    assert_eq!(text(value.get("content").unwrap()), "Rendered");
}

#[test]
fn a_forgotten_plugin_leaves_no_patterns() {
    let t = translations();
    assert_eq!(t.register(3, "en_us", br#"{"k": "v"}"#), Ok(true));
    assert!(t.active());
    assert!(t.forget_plugin(3), "the interest ends");
    assert!(!t.active());
    assert!(t.catalog().pattern("k", "en_us").is_none());
    assert!(!t.forget_plugin(3));
}

#[test]
fn packages_bring_their_lang_folder() {
    let dir = std::env::temp_dir().join(format!("hybrid-lang-{}", std::process::id()));
    let lang = dir.join("lang");
    hybrid_platform::fs::create_dir_all(&lang).unwrap();
    hybrid_platform::fs::write(lang.join("en_us.json"), r#"{"k": "en"}"#).unwrap();
    hybrid_platform::fs::write(lang.join("ru_RU.json"), r#"{"k": "ru"}"#).unwrap();
    hybrid_platform::fs::write(lang.join("broken.json"), "{").unwrap();
    let t = translations();
    assert!(t.load_package(2, &dir));
    // A registration of the plugin replaces the package's pattern of a key.
    t.register(2, "en_us", br#"{"k": "registered"}"#).unwrap();
    let c = t.catalog();
    assert_eq!(c.pattern("k", "ru_ru").map(Pattern::raw), Some("ru"));
    assert_eq!(
        c.pattern("k", "en_us").map(Pattern::raw),
        Some("registered")
    );
    // A restart reads the package again.
    assert!(t.forget_plugin(2));
    assert!(t.reload_package(2));
    assert_eq!(
        t.catalog().pattern("k", "en_us").map(Pattern::raw),
        Some("en")
    );
    let _ = hybrid_platform::fs::remove_dir_all(&dir);
}
