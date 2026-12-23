//! `plugins.required`: the plugins the server must not run without. While one of them is not
//! running, only operators can join. The host looks at the state the plugins have right now
//! ([`PluginHost::review_required`]), so nothing has to report a failure: a plugin that did not
//! load, was disabled, crashed or whose hosting plugin is gone is not running, whichever kind
//! it is. Without the setting nothing of this runs.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use hybrid_platform::time::Duration;

use crate::lockcheck::CheckedMutex;
use crate::{Inner, Plugin, PluginHost};

/// How long joining players wait for a required plugin that is being reloaded, before they are
/// refused: less than the 30 seconds a client and the server give a login.
const RELOAD_WAIT: Duration = Duration::from_secs(20);

/// Who may join, as far as the required plugins decide it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    /// Everyone: every required plugin runs.
    Everyone,
    /// Nobody for the moment: a required plugin is being reloaded.
    Wait,
    /// Only operators: a required plugin is not running.
    Operators,
}

/// A required plugin that is not running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingPlugin {
    /// Its name as the setting has it.
    pub name: String,
    /// Why it is not running.
    pub reason: String,
}

/// What the last review found of a required plugin.
#[derive(Debug, Default)]
enum Seen {
    /// Not looked at yet.
    #[default]
    Nothing,
    /// It runs, in the native plugin with this local index (itself or its hosting plugin).
    Running(u32),
    /// It does not run, and why.
    Missing(String),
}

/// The required plugins and what the console was told about them.
pub(crate) struct Required {
    names: Vec<String>,
    seen: CheckedMutex<Vec<Seen>>,
}

impl Required {
    pub(crate) fn new(names: &[String]) -> Required {
        let mut own: Vec<String> = Vec::new();
        for name in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
            if !own.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                own.push(name.to_owned());
            }
        }
        let seen = own.iter().map(|_| Seen::default()).collect();
        Required {
            names: own,
            seen: CheckedMutex::new("host.required", seen),
        }
    }
}

impl Plugin {
    /// Whether the plugin does its work: it takes calls and did not crash.
    pub(crate) fn runs(&self) -> bool {
        self.takes_calls() && self.stopped_by().is_none()
    }

    /// Why it does not run, when the host knows.
    pub(crate) fn stopped_by(&self) -> Option<String> {
        self.stopped
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Notes why it does not run (`None`: it does).
    pub(crate) fn set_stopped(&self, why: Option<String>) {
        *self.stopped.lock().unwrap_or_else(PoisonError::into_inner) = why;
    }

    /// Disables it because of `why`.
    pub(crate) fn stop(&self, why: impl Into<String>) {
        self.set_stopped(Some(why.into()));
        self.enabled.store(false, Ordering::Release);
    }

    /// Whether `name` names it: its id or its name, whatever the case.
    fn is_called(&self, name: &str) -> bool {
        self.id().eq_ignore_ascii_case(name) || self.manifest.name.eq_ignore_ascii_case(name)
    }

    /// Why it is not running, `None` while it runs.
    fn trouble(&self) -> Option<String> {
        if let Some(host) = self.parent.as_ref().filter(|p| !p.runs()) {
            return Some(host.hosts_nothing());
        }
        (!self.runs()).then(|| self.stop_reason())
    }

    /// Why it is not running, as far as the host knows.
    fn stop_reason(&self) -> String {
        self.stopped_by()
            .unwrap_or_else(|| "it is disabled".to_owned())
    }

    /// Why the plugins it hosts are not running while it is not.
    fn hosts_nothing(&self) -> String {
        format!(
            "{}, which runs it, is not running: {}",
            self.id(),
            self.stop_reason()
        )
    }
}

impl Inner {
    /// Where the required plugin `name` runs (the local index of its native plugin), or why it
    /// does not. When several plugins have the name, all of them must run: a plugin of another
    /// kind that took the name never stands in for the one that is missing.
    fn find_required(&self, name: &str) -> Result<u32, String> {
        let plugins = self.plugins.read().unwrap_or_else(PoisonError::into_inner);
        let (mut found, mut gone) = (None, None);
        for p in plugins.iter().filter(|p| p.is_called(name)) {
            if p.removed.load(Ordering::Acquire) {
                gone = p.stopped_by();
            } else if let Some(why) = p.trouble() {
                return Err(why);
            } else {
                found = Some(p.parent.as_ref().map_or(p.local, |host| host.local));
            }
        }
        let failed = self.failed.read().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, entry)) = failed
            .iter()
            .find(|(id, e)| id.eq_ignore_ascii_case(name) || e.name.eq_ignore_ascii_case(name))
        {
            return Err(entry.reason.clone());
        }
        let hosted = self.hosted.read().unwrap_or_else(PoisonError::into_inner);
        for (local, entries) in hosted.iter() {
            let Some(entry) = entries.iter().find(|e| e.name.eq_ignore_ascii_case(name)) else {
                continue;
            };
            let host = usize::try_from(*local).ok().and_then(|i| plugins.get(i));
            match host.filter(|h| !h.runs()) {
                Some(host) => return Err(host.hosts_nothing()),
                None if !entry.enabled => return Err("it is disabled or failed to start".into()),
                None => found = Some(*local),
            }
        }
        if let Some(local) = found {
            return Ok(local);
        }
        if let Some(why) = gone {
            return Err(why);
        }
        // Its hosting plugin may have failed before it told of the plugins it runs.
        let mut others: Vec<String> = plugins
            .iter()
            .filter(|p| p.parent.is_none() && !p.runs())
            .map(|p| format!("{} is not running either: {}", p.id(), p.stop_reason()))
            .collect();
        others.extend(
            failed
                .iter()
                .map(|(id, e)| format!("{id} is not running either: {}", e.reason)),
        );
        others.insert(
            0,
            "no plugin of this name is loaded (check the spelling)".to_owned(),
        );
        Err(others.join("; "))
    }

    /// How long the plugin with the local index `local` has been reloading.
    fn reloads_since(&self, local: u32) -> Option<Duration> {
        self.restart
            .reloading()
            .filter(|(plugin, _)| *plugin == local)
            .map(|(_, since)| since)
    }
}

impl PluginHost {
    /// Whether the server requires plugins (`plugins.required`).
    #[inline]
    pub fn has_required(&self) -> bool {
        !self.inner.required.names.is_empty()
    }

    /// Looks whether every required plugin runs, tells the console what changed since the last
    /// look, and says who may join now.
    pub fn review_required(&self) -> Admission {
        let mut admission = Admission::Everyone;
        if !self.has_required() {
            return admission;
        }
        let required = &self.inner.required;
        let found: Vec<Result<u32, String>> = required
            .names
            .iter()
            .map(|name| self.inner.find_required(name))
            .collect();
        let mut failed = Vec::new();
        let mut back = Vec::new();
        {
            let mut seen = required.seen.lock().unwrap_or_else(PoisonError::into_inner);
            for ((name, seen), found) in required.names.iter().zip(seen.iter_mut()).zip(found) {
                let why = match found {
                    Ok(local) => {
                        if matches!(seen, Seen::Missing(_)) {
                            back.push(name.as_str());
                        }
                        *seen = Seen::Running(local);
                        continue;
                    }
                    Err(why) => why,
                };
                let reloading = match seen {
                    Seen::Running(local) => self.inner.reloads_since(*local),
                    _ => None,
                };
                if reloading.is_some_and(|since| since < RELOAD_WAIT) {
                    if admission == Admission::Everyone {
                        admission = Admission::Wait;
                    }
                    continue;
                }
                admission = Admission::Operators;
                if matches!(seen, Seen::Missing(_)) {
                    // Told already; `/hybrid status` shows the latest reason.
                    *seen = Seen::Missing(why);
                } else {
                    failed.push((name.as_str(), why.clone()));
                    *seen = Seen::Missing(why);
                }
            }
        }
        for (name, why) in failed {
            log::error!(
                "The required plugin {name} is not running: {why}. Only operators can join until \
                 it runs again. The messages above may say more. Fix it, or take it out of \
                 `required` under [plugins] in hybrid.toml, and restart the server"
            );
        }
        if !back.is_empty() {
            let then = if admission == Admission::Operators {
                "another required plugin is still missing, so only operators can join"
            } else {
                "everyone can join again"
            };
            log::info!("Required plugin running again: {}; {then}", back.join(", "));
        }
        admission
    }

    /// The required plugins that did not run at the last [`Self::review_required`].
    pub fn missing_required(&self) -> Vec<MissingPlugin> {
        let required = &self.inner.required;
        let seen = required.seen.lock().unwrap_or_else(PoisonError::into_inner);
        required
            .names
            .iter()
            .zip(seen.iter())
            .filter_map(|(name, seen)| match seen {
                Seen::Missing(reason) => Some(MissingPlugin {
                    name: name.clone(),
                    reason: reason.clone(),
                }),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "required_tests.rs"]
mod tests;
