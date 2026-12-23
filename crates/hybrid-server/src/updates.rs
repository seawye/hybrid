//! `updates`: tells the console when a newer Hybrid build of `updates.channel` (stable
//! releases, also pre-releases, also development builds) is out and, with `updates.auto-update`, downloads it as
//! `<program>.new` for the next start. A short-lived thread asks GitHub's release list shortly
//! after the start and then once a day; off, it does not run. `/hybrid update` asks at once
//! ([`update_now`]).

mod download;
#[cfg(all(test, target_os = "linux"))]
mod tests;
mod version;

pub use download::{PluginBuild, plugin_build};

use hybrid_platform::time::{Duration, Instant};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use hybrid_config::{UpdateChannel, UpdateRules};
use hybrid_net::handover;

use version::{Minecraft, Release, Version};

/// The release list (newest first; pre-releases, among them the development builds, included).
const RELEASES: &str = "https://api.github.com/repos/seawye/hybrid/releases?per_page=50";
/// For testing only (docs/development.md, "Releases"): another release list, which may then
/// also be served (with its files) over plain HTTP.
const TEST_RELEASES: &str = "HYBRID_TEST_RELEASES_URL";
/// One release by its tag (`v0.1.0-beta.14%2Bmc26.4` appended).
const RELEASE_BY_TAG: &str = "https://api.github.com/repos/seawye/hybrid/releases/tags/";
/// A release's pin files of the plugin layers (`v<version>%2Bmc<minecraft>/crates/...`
/// appended).
const PINS: &str = "https://raw.githubusercontent.com/seawye/hybrid/";
/// The release page when the list names none.
const DOWNLOADS: &str = "https://github.com/seawye/hybrid/releases";
/// The first check after the start: the start is done by then.
const FIRST_CHECK: Duration = Duration::from_secs(30);
/// Between checks.
const INTERVAL: Duration = Duration::from_hours(24);
/// Largest release list read.
const MAX_LIST: u64 = 8 << 20;

/// Where the release list and its files come from: GitHub over HTTPS, or the test list of
/// [`TEST_RELEASES`] (plain HTTP allowed).
#[derive(Debug, Clone)]
pub(crate) struct Source {
    list: String,
    https_only: bool,
}

impl Source {
    /// GitHub, or the list of [`TEST_RELEASES`] when it is set.
    pub(crate) fn new() -> Self {
        match test_releases() {
            Some(list) => Self {
                list,
                https_only: false,
            },
            None => Self {
                list: RELEASES.to_owned(),
                https_only: true,
            },
        }
    }
}

/// The update check, while `updates.check` is on: [`Updates::tick`] starts a thread for each
/// check when it is due, so no thread waits in between.
#[derive(Debug, Default)]
pub(crate) struct Updates {
    running: Option<Running>,
    /// The program an update replaces ([`crate::Host`]).
    host: Arc<crate::Host>,
    /// A download runs (the check's or `/hybrid update`'s): one at a time.
    downloading: Arc<AtomicBool>,
}

#[derive(Debug)]
struct Running {
    /// When the next check starts.
    next: Instant,
    shared: Arc<Shared>,
}

#[derive(Debug, Default)]
struct Shared {
    auto_update: AtomicBool,
    /// `updates.channel`.
    channel: Mutex<UpdateChannel>,
    /// A check thread runs.
    busy: AtomicBool,
    /// The releases told about already.
    told: Mutex<HashSet<String>>,
}

impl Updates {
    /// The check of a server whose host is `host`.
    pub(crate) fn new(host: crate::Host) -> Self {
        Self {
            running: None,
            host: Arc::new(host),
            downloading: Arc::default(),
        }
    }

    /// What `/hybrid update` needs: the program and the download in progress.
    pub(crate) fn manual(&self) -> Manual {
        Manual {
            host: Arc::clone(&self.host),
            downloading: Arc::clone(&self.downloading),
        }
    }

    /// Starts or stops the check for the current rules.
    pub(crate) fn apply(&mut self, rules: &UpdateRules) {
        let store = |shared: &Shared| {
            shared
                .auto_update
                .store(rules.auto_update, Ordering::Relaxed);
            *shared
                .channel
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = rules.channel;
        };
        match (&self.running, rules.check) {
            (Some(running), true) => store(&running.shared),
            (Some(_), false) => self.running = None,
            (None, true) => {
                let shared = Shared::default();
                store(&shared);
                self.running = Some(Running {
                    next: hybrid_platform::time::now() + FIRST_CHECK,
                    shared: Arc::new(shared),
                });
            }
            (None, false) => {}
        }
    }

    /// Starts a check once it is due (after [`FIRST_CHECK`], then every [`INTERVAL`]).
    pub(crate) fn tick(&mut self) {
        let Some(running) = &mut self.running else {
            return;
        };
        let now = hybrid_platform::time::now();
        if now < running.next || running.shared.busy.load(Ordering::Acquire) {
            return;
        }
        running.next = now + INTERVAL;
        running.shared.busy.store(true, Ordering::Release);
        let shared = Arc::clone(&running.shared);
        let manual = Manual {
            host: Arc::clone(&self.host),
            downloading: Arc::clone(&self.downloading),
        };
        let spawned = hybrid_platform::thread::named("Update check".to_owned()).spawn(move || {
            run(&shared, &manual);
            shared.busy.store(false, Ordering::Release);
        });
        if let Err(e) = spawned {
            running.shared.busy.store(false, Ordering::Release);
            log::debug!("Update check not started: {e}");
        }
    }
}

/// The running program and its Minecraft version.
fn this_program() -> Option<(version::Running<'static>, Minecraft)> {
    let version = Version::parse(env!("CARGO_PKG_VERSION"))?;
    let minecraft = Minecraft::parse(hybrid_data::version::VERSION_ID)?;
    let dev = hybrid_server_state::host::DEV_BUILD;
    Some((version::Running { version, dev }, minecraft))
}

/// One check.
fn run(shared: &Shared, manual: &Manual) {
    let Some((running, minecraft)) = this_program() else {
        log::debug!("Update check: the running version cannot be compared");
        return;
    };
    let channel = *shared
        .channel
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let auto_update = shared.auto_update.load(Ordering::Relaxed);
    let source = Source::new();
    match releases(&source) {
        Ok(releases) => {
            let mut told = shared.told.lock().unwrap_or_else(PoisonError::into_inner);
            let (same, other) = version::newer(&releases, &running, &minecraft, channel);
            tell(same, other, &mut told);
            if let Some(release) = same.filter(|_| auto_update)
                && let Some(_busy) = Busy::take(&manual.downloading)
            {
                download::update(release, &manual.host, &source);
            }
        }
        Err(e) => log::debug!("Update check failed: {e}"),
    }
}

/// Tells about each newer build once: `same` for the same Minecraft version, `other` a release
/// for a newer one.
fn tell(same: Option<&Release>, other: Option<&Release>, told: &mut HashSet<String>) {
    let this = env!("CARGO_PKG_VERSION");
    if let Some(release) = same
        && told.insert(release.name())
    {
        log::info!(
            "A new Hybrid version is available: {} (Minecraft {}). You are running \
             {this}. Download: {}{}",
            release.name(),
            release.minecraft_text,
            release.url,
            if release.dev.is_some() {
                " (unstable, for testing only)"
            } else {
                ""
            },
        );
    }
    if let Some(release) = other
        && told.insert(release.name())
    {
        log::info!(
            "A new Hybrid version is available for another Minecraft version: {} \
             (Minecraft {}; this server is for Minecraft {}). You are running {this}. \
             Download: {}",
            release.version_text,
            release.minecraft_text,
            hybrid_data::version::VERSION_ID,
            release.url,
        );
    }
}

/// Marks a download as running until dropped.
struct Busy<'a>(&'a AtomicBool);

impl<'a> Busy<'a> {
    /// `None` while another download runs.
    fn take(flag: &'a AtomicBool) -> Option<Self> {
        (!flag.swap(true, Ordering::AcqRel)).then_some(Self(flag))
    }
}

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The program `/hybrid update` replaces and the download in progress.
#[derive(Debug, Clone)]
pub(crate) struct Manual {
    host: Arc<crate::Host>,
    downloading: Arc<AtomicBool>,
}

/// A build `/hybrid update` names.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    /// `0.1.0-beta.15`, or `development build dev-20261221-1204 (0.1.0-beta.37)`.
    pub(crate) name: String,
    /// Its Minecraft version.
    pub(crate) minecraft: String,
    /// Its page.
    pub(crate) url: String,
    /// A development build.
    pub(crate) dev: bool,
    /// The plugin layers made for it, as far as known (`Open Bukkit Layer 0.1.46`).
    pub(crate) layers: Vec<String>,
}

impl Found {
    fn of(release: &Release) -> Self {
        Self {
            name: release.name(),
            minecraft: release.minecraft_text.clone(),
            url: release.url.clone(),
            dev: release.dev.is_some(),
            layers: Vec::new(),
        }
    }
}

/// The plugin layers made for `release`: a development build's own Open Bukkit Layer, or the
/// layer releases a release pins (its pin files on GitHub; none for a test list).
fn layers(release: &Release, source: &Source) -> Vec<String> {
    if let Some(tag) = &release.dev {
        let zip = format!(
            "openbukkit-{}-{}.zip",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        return release
            .asset(&zip)
            .map(|_| format!("the Open Bukkit Layer of {tag}"))
            .into_iter()
            .collect();
    }
    if !source.https_only {
        return Vec::new();
    }
    [
        ("openbukkit.txt", "Open Bukkit Layer"),
        ("wasm.txt", "WebAssembly plugin layer"),
    ]
    .into_iter()
    .filter_map(|(file, name)| {
        let url = format!(
            "{PINS}v{}%2Bmc{}/crates/hybrid-plugin-bridge/{file}",
            release.version_text, release.minecraft_text
        );
        let pins = agent(Duration::from_secs(10), source)
            .get(url)
            .call()
            .ok()
            .filter(|r| r.status() == 200)?
            .read_to_string(1 << 16)
            .ok()?;
        let version = pins
            .lines()
            .find_map(|l| l.trim().strip_prefix("version "))?;
        Some(format!("{name} {}", version.trim()))
    })
    .collect()
}

/// What `/hybrid update` found and did.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// No newer build for this Minecraft version.
    Newest,
    /// The build is downloaded, verified and checked as `new` (or was there already).
    Ready {
        found: Found,
        new: PathBuf,
        checked: handover::Checked,
    },
    /// It cannot be updated: why, and the build when one was found.
    Failed { found: Option<Found>, why: String },
}

/// `/hybrid update`: asks the release list at once and downloads, verifies and checks the
/// newest build of `channel` for this Minecraft version. Also returns a newer release for a
/// newer Minecraft version (only named). Blocks for the download: call it off the tick thread.
pub(crate) fn update_now(
    manual: &Manual,
    channel: UpdateChannel,
    source: &Source,
) -> (Outcome, Option<Found>) {
    let Some((running, minecraft)) = this_program() else {
        let why = "the running version cannot be compared".to_owned();
        return (Outcome::Failed { found: None, why }, None);
    };
    let releases = match releases(source) {
        Ok(releases) => releases,
        Err(e) => {
            let why = format!("the release list cannot be read ({e})");
            return (Outcome::Failed { found: None, why }, None);
        }
    };
    let (same, other) = version::newer(&releases, &running, &minecraft, channel);
    let other = other.map(Found::of);
    let Some(release) = same else {
        return (Outcome::Newest, other);
    };
    let found = Found::of(release);
    let Some(_busy) = Busy::take(&manual.downloading) else {
        let why = "another update download is running; try again in a moment".to_owned();
        let found = Some(found);
        return (Outcome::Failed { found, why }, other);
    };
    let outcome = match download::prepare(release, &manual.host, source) {
        Ok((new, checked)) => Outcome::Ready {
            found: Found {
                layers: layers(release, source),
                ..found
            },
            new,
            checked,
        },
        Err(why) => Outcome::Failed {
            found: Some(found),
            why,
        },
    };
    (outcome, other)
}

/// A client with short timeouts, HTTPS only unless `source` is a test list.
fn agent(read: Duration, source: &Source) -> hybrid_platform::http::Client {
    hybrid_platform::http::Client::new(&hybrid_platform::http::Config {
        connect: Some(Duration::from_secs(10)),
        send: Some(Duration::from_secs(10)),
        response: Some(Duration::from_secs(15)),
        per_read: Some(read),
        https_only: source.https_only,
        user_agent: Some(concat!("Hybrid/", env!("CARGO_PKG_VERSION"))),
        ..hybrid_platform::http::Config::default()
    })
}

fn test_releases() -> Option<String> {
    hybrid_platform::env::var(TEST_RELEASES)
        .ok()
        .filter(|url| !url.is_empty())
}

/// The published releases and development builds (drafts and tags of another form left
/// out).
fn releases(source: &Source) -> Result<Vec<Release>, String> {
    let body = agent(Duration::from_secs(15), source)
        .get(&source.list)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|r| r.read_to_vec(MAX_LIST))
        .map_err(|e| e.to_string())?;
    let list: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let list = list.as_array().ok_or("the release list is no array")?;
    Ok(list.iter().filter_map(parse_release).collect())
}

fn parse_release(release: &serde_json::Value) -> Option<Release> {
    if release.get("draft").and_then(serde_json::Value::as_bool) == Some(true) {
        return None;
    }
    let text = |value: &serde_json::Value, key| Some(value.get(key)?.as_str()?.to_owned());
    let assets = release
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .map(|assets| {
            assets
                .iter()
                .filter_map(|a| Some((text(a, "name")?, text(a, "browser_download_url")?)))
                .collect()
        })
        .unwrap_or_default();
    let tag = release.get("tag_name")?.as_str()?;
    let url = text(release, "html_url").unwrap_or_else(|| DOWNLOADS.to_owned());
    let mut parsed = if version::dev_tag(tag) {
        Release::from_dev(tag, &text(release, "body").unwrap_or_default(), url, assets)
    } else {
        Release::from_tag(tag, url, assets)
    }?;
    parsed.published = text(release, "published_at").unwrap_or_default();
    Some(parsed)
}

/// The published release `version` for Minecraft `minecraft` (tag `v<version>+mc<minecraft>`).
fn own_release(version: &str, minecraft: &str, source: &Source) -> Result<Release, String> {
    let tag = format!("v{version}+mc{minecraft}");
    let found = if source.https_only {
        let body = agent(Duration::from_secs(15), source)
            .get(format!("{RELEASE_BY_TAG}v{version}%2Bmc{minecraft}"))
            .header("Accept", "application/vnd.github+json")
            .call()
            .and_then(|r| r.read_to_vec(MAX_LIST))
            .map_err(|e| format!("release {tag}: {e}"))?;
        let release: serde_json::Value =
            serde_json::from_slice(&body).map_err(|e| format!("release {tag}: {e}"))?;
        parse_release(&release).into_iter().collect()
    } else {
        releases(source)?
    };
    found
        .into_iter()
        .find(|r| r.dev.is_none() && r.version_text == version && r.minecraft_text == minecraft)
        .ok_or_else(|| format!("release {tag} is not published"))
}
