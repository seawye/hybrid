use std::path::PathBuf;

use super::Native;
use crate::env::Environment;

impl Environment for Native {
    #[inline]
    fn temp_dir() -> PathBuf {
        std::env::temp_dir()
    }
}
