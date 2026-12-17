//! Java names of the logged-in Bedrock players, so two players never share one.

use std::sync::Mutex;

use rustc_hash::FxHashMap;

/// Names (lower case) with the UUID that holds them and its sessions.
#[derive(Debug, Default)]
pub(crate) struct Names(Mutex<FxHashMap<String, (u128, u32)>>);

impl Names {
    /// Claims `key` for `uuid`; `false` while another player holds it.
    pub(crate) fn claim(&self, key: &str, uuid: u128) -> bool {
        let Ok(mut names) = self.0.lock() else {
            return false;
        };
        let entry = names.entry(key.to_owned()).or_insert((uuid, 0));
        if entry.0 != uuid {
            return false;
        }
        entry.1 = entry.1.saturating_add(1);
        true
    }

    /// Gives up one session's claim of `key`.
    pub(crate) fn release(&self, key: &str, uuid: u128) {
        if let Ok(mut names) = self.0.lock()
            && let Some(entry) = names.get_mut(key)
            && entry.0 == uuid
        {
            entry.1 = entry.1.saturating_sub(1);
            if entry.1 == 0 {
                names.remove(key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_belongs_to_one_player() {
        let names = Names::default();
        assert!(names.claim(".a", 1));
        assert!(names.claim(".a", 1), "a second session of the same player");
        assert!(!names.claim(".a", 2));
        names.release(".a", 1);
        assert!(!names.claim(".a", 2));
        names.release(".a", 1);
        assert!(names.claim(".a", 2));
    }
}
