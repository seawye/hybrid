//! The server's language table (`en_us`): texts the simulation compares as strings
//! (`Component.getString`).

#[cfg(feature = "embedding")]
use hybrid_base::session;
#[cfg(not(feature = "embedding"))]
use hybrid_base::session::fixed as session;

use std::sync::Arc;

use hybrid_protocol::text::Language;

/// The installed language table; data is frozen for the process.
static LANGUAGE: session::Table<Arc<Language>> = session::Table::new();

/// Installs the server's language table (later calls are ignored).
pub fn install_language(language: Arc<Language>) {
    let _ = LANGUAGE.set(language);
}

/// The text of the translation key `key` in the server's language (`None`: the key shows).
pub fn translate(key: &str) -> Option<String> {
    LANGUAGE.get()?.get(key).map(str::to_owned)
}

/// Retire the loaded packs after the server and its workers have stopped.
#[cfg(feature = "embedding")]
pub fn retire() {
    LANGUAGE.clear();
}
