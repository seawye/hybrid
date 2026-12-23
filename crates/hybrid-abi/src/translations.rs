//! `hybrid.translations`: the plugins' own text keys, translated by the server for each
//! player, as Paper renders the translations plugins register with Adventure's global
//! translator. A plugin registers patterns of its keys per locale (or ships them as
//! `lang/<locale>.json` in its package); a text a player gets with such a key
//! (`{"translate": "myplugin.greeting"}`) reaches the client in the player's language: chat,
//! action bar, titles, boss bars, scoreboards, the tab list, kicks and entity names. Item stacks
//! keep their texts, as on Paper. Keys nobody registered go to the client unchanged.
//!
//! Patterns are those of Minecraft's language files: `%s` takes the next argument, `%1$s` the
//! first, `%%` is a percent sign; a pattern with any other `%` is shown as it is. A key's
//! pattern for a locale is looked up per plugin, in load order: the locale (`de_at`), its
//! language alone (`de`), the plugin's default locale, `en_us`; the first plugin that has one
//! wins.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Limits of [`Translations`].
        pub mod translation_limits: u32 {
            /// The longest JSON [`Translations::add`] takes, in bytes.
            MAX_JSON = 4_194_304,
            /// The most keys one plugin registers over all its locales.
            MAX_KEYS = 65_536,
        }
    }
    structs {}
}

interface! {
    /// The plugins' own text keys, translated per player.
    pub interface Translations = "hybrid.translations" (1, 0), export hybrid_translations {
        /// Adds the plugin's patterns for `locale` (Minecraft's names: `en_us`, `ru_ru`, or a
        /// language alone: `ru`): `json` is a JSON object of keys and patterns, like a
        /// Minecraft language file. A key registered before for that locale gets the new
        /// pattern. Any phase, also after `load`; the texts sent from then on use them.
        /// [`status::INVALID_ARGUMENT`] for an invalid locale or JSON that is no such object,
        /// [`status::LIMIT`] beyond [`translation_limits`].
        fn add(plugin: PluginId, locale: Str, json: Bytes) [host];
        /// The locale tried after the player's locale and language (`en_us` unless set).
        fn set_default_locale(plugin: PluginId, locale: Str) [host];
        /// Removes the plugin's patterns, those of its package's `lang/` folder included.
        fn clear(plugin: PluginId) [host];
        /// The pattern of `key` for `locale` as the server picks it for a player of that
        /// locale (over every plugin's patterns), for texts the server does not translate
        /// (items, the console). [`status::NOT_FOUND`] when no plugin has one.
        fn pattern(plugin: PluginId, key: Str, locale: Str) -> Str [host];
    }
}
unit!(Translations);
