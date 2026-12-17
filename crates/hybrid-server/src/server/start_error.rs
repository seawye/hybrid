//! Why the server could not start.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use hybrid_config::ConfigError;

use crate::slot::SlotError;

/// The server could not start.
#[derive(Debug)]
pub enum StartError {
    /// A configuration file is missing or invalid.
    Config(ConfigError),
    /// A file or thread operation failed.
    Io(String),
    /// Another server holds the world's `session.lock`.
    WorldInUse(PathBuf),
    /// A slot was filled twice.
    Slot(SlotError),
    /// The EULA is not accepted in `eula.txt` (its full path).
    Eula(PathBuf),
}

impl StartError {
    pub(crate) fn io(path: &Path, error: &io::Error) -> StartError {
        StartError::Io(format!("{}: {error}", path.display()))
    }
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StartError::Config(e) => write!(f, "invalid configuration: {e}"),
            StartError::Io(e) => f.write_str(e),
            StartError::WorldInUse(path) => write!(
                f,
                "the world is in use by another server ({} is locked)",
                path.display()
            ),
            StartError::Slot(e) => e.fmt(f),
            // The first sentences are Vanilla's: panels such as Pterodactyl detect them.
            StartError::Eula(file) => write!(
                f,
                "You need to agree to the EULA in order to run the server. Go to eula.txt for \
                 more info.\n\
                 \x20 Read the Minecraft EULA: https://aka.ms/MinecraftEULA\n\
                 \x20 To accept it, open {} and change eula=false to eula=true,\n\
                 \x20 or set the environment variable HYBRID_EULA=true. Then start the server \
                 again.",
                file.display()
            ),
        }
    }
}

impl std::error::Error for StartError {}

impl From<ConfigError> for StartError {
    fn from(e: ConfigError) -> Self {
        StartError::Config(e)
    }
}

impl From<SlotError> for StartError {
    fn from(e: SlotError) -> Self {
        StartError::Slot(e)
    }
}
