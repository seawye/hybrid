//! Identifiers (`namespace:path`) and holder-set entries (`#tag` or an id) read the way Vanilla
//! reads them (`Identifier.parse`, `TagKey.hashedCodec`): without a namespace, or with nothing
//! before the `:`, the namespace is `minecraft`.
//!
//! Code outside this module never adds `minecraft:` by hand (`cargo xtask lints` checks it): it
//! calls [`qualify`], [`qualify_entry`] or [`HolderSetRef::parse`].

use std::borrow::Cow;

/// The default namespace.
pub const MINECRAFT: &str = "minecraft";

/// The namespace and path of `name` as `Identifier.parse` splits it: the namespace defaults
/// to `minecraft` when there is no `:` or nothing before it.
#[inline]
pub fn split_identifier(name: &str) -> (&str, &str) {
    match name.split_once(':') {
        Some((namespace, path)) if !namespace.is_empty() => (namespace, path),
        Some((_, path)) => (MINECRAFT, path),
        None => (MINECRAFT, name),
    }
}

/// `name` as a full identifier (`namespace:path`, [`split_identifier`]); borrowed when it
/// already is one.
pub fn qualify(name: &str) -> Cow<'_, str> {
    match split_identifier(name) {
        (namespace, path) if namespace.len() + 1 + path.len() == name.len() => name.into(),
        (namespace, path) => format!("{namespace}:{path}").into(),
    }
}

/// A holder-set entry (`#tag` or an id) with its identifier qualified ([`qualify`]); the `#`
/// stays.
pub fn qualify_entry(entry: &str) -> Cow<'_, str> {
    match HolderSetRef::parse(entry) {
        HolderSetRef::Tag(Cow::Owned(tag)) => format!("#{tag}").into(),
        HolderSetRef::Id(Cow::Owned(id)) => id.into(),
        HolderSetRef::Tag(Cow::Borrowed(_)) | HolderSetRef::Id(Cow::Borrowed(_)) => entry.into(),
    }
}

/// `true` if `name` read as an identifier ([`split_identifier`]) is the full name `full`
/// (`namespace:path`).
pub fn is_identifier(full: &str, name: &str) -> bool {
    let (namespace, path) = split_identifier(name);
    full.len() == namespace.len() + 1 + path.len()
        && full.starts_with(namespace)
        && full[namespace.len()..].starts_with(':')
        && full.ends_with(path)
}

/// One entry of a holder set as JSON and NBT write it: `#tag` names a tag, anything else an
/// element. The identifier is qualified ([`qualify`]), without the `#`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HolderSetRef<'a> {
    Tag(Cow<'a, str>),
    Id(Cow<'a, str>),
}

impl<'a> HolderSetRef<'a> {
    pub fn parse(entry: &'a str) -> Self {
        match entry.strip_prefix('#') {
            Some(tag) => Self::Tag(qualify(tag)),
            None => Self::Id(qualify(entry)),
        }
    }

    /// The qualified identifier of the tag or the element.
    pub fn name(&self) -> &str {
        match self {
            Self::Tag(name) | Self::Id(name) => name,
        }
    }

    pub fn is_tag(&self) -> bool {
        matches!(self, Self::Tag(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_take_the_default_namespace_like_identifier_parse() {
        assert_eq!(qualify("stone"), "minecraft:stone");
        assert_eq!(qualify(":stone"), "minecraft:stone");
        assert!(matches!(qualify("minecraft:stone"), Cow::Borrowed(_)));
        assert_eq!(qualify("pack:thing/x"), "pack:thing/x");
        assert_eq!(qualify_entry("#logs"), "#minecraft:logs");
        assert_eq!(qualify_entry("#:logs"), "#minecraft:logs");
        assert!(matches!(qualify_entry("#pack:logs"), Cow::Borrowed(_)));
        assert_eq!(qualify_entry("oak_log"), "minecraft:oak_log");
        assert_eq!(
            HolderSetRef::parse("#logs"),
            HolderSetRef::Tag("minecraft:logs".into())
        );
        assert_eq!(
            HolderSetRef::parse(":oak_log"),
            HolderSetRef::Id("minecraft:oak_log".into())
        );
        assert!(is_identifier("minecraft:stone", ":stone"));
        assert!(!is_identifier("minecraft:stone", "pack:stone"));
    }
}
