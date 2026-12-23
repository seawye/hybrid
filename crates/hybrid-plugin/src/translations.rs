//! The plugin's own text keys, translated by the server for each player
//! (`hybrid.translations`), as Paper renders the translations plugins register with
//! Adventure's global translator.
//!
//! Send texts with the plugin's keys (`Component::translatable("myplugin.greeting")`,
//! `<lang:myplugin.greeting:'<name>'>`); the server renders each in the language of the player
//! who gets it: chat, action bar, titles, boss bars, scoreboards, the tab list, kicks and
//! entity names. Item names and lore are not translated, as on Paper; render those with
//! [`pattern`] yourself.
//!
//! The patterns come from the package's `lang/<locale>.json` files (read before `load`) or
//! from [`register`], in Minecraft's language file format: a JSON object of keys and patterns,
//! `%s` for the next argument, `%1$s` for the first, `%%` for a percent sign. A player of
//! `de_at` gets the pattern of `de_at`, else of `de`, else of the default locale
//! ([`set_default_locale`], `en_us` unless set), else of `en_us`. WebAssembly plugins have no
//! package: register the files with [`register`] and `include_str!`.
//!
//! ```no_run
//! use hybrid_plugin::prelude::*;
//! use hybrid_plugin::translations;
//!
//! fn setup() -> Result<()> {
//!     translations::register("en_us", r#"{"myplugin.greeting": "Hello, %s!"}"#)?;
//!     translations::register("de", r#"{"myplugin.greeting": "Hallo, %s!"}"#)?;
//!     Ok(())
//! }
//!
//! fn greet(player: Uuid, name: &str) -> Result<()> {
//!     Player::new(player).send(Component::translatable("myplugin.greeting").args([name]))
//! }
//! ```

use crate::error::Result;
use crate::raw;

/// Adds patterns for a locale (`en_us`, `ru_ru`, or a language alone: `ru`): `json` is a JSON
/// object of keys and patterns. A key registered before for that locale gets the new pattern;
/// texts sent from then on use them. Works in `load` and later.
pub fn register(locale: &str, json: &str) -> Result<()> {
    raw::translations::add(locale, json.as_bytes())
}

/// The locale tried after the player's locale and its language (`en_us` unless set).
pub fn set_default_locale(locale: &str) -> Result<()> {
    raw::translations::set_default_locale(locale)
}

/// Removes the plugin's patterns, those of its package's `lang/` folder included.
pub fn clear() -> Result<()> {
    raw::translations::clear()
}

/// The pattern the server picks for `key` and a player of `locale`, over every plugin's
/// patterns; [`crate::ErrorCode::NotFound`] when no plugin has one.
pub fn pattern(key: &str, locale: &str) -> Result<String> {
    raw::translations::pattern(key, locale)
}
