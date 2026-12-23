//! Plugin runtime dispatch: the static (musl) Linux builds of the release and the Docker image
//! cannot load libraries, so they cannot load plugins. Started from a folder whose `plugins/`
//! holds plugins (`plugins.runtime`), they start `hybrid-gnu` in their place: the same commit
//! built against glibc, which the release archives and the image ship next to them. The release's
//! bare binary comes alone: it downloads its own release's `hybrid-gnu` (checked against
//! `SHA256SUMS`) next to itself first. Where that fails the server does not start, so plugins
//! are never left out silently; only `plugins.runtime = "static"` runs without them.

use std::path::{Path, PathBuf};

use hybrid_config::PluginRuntime;

/// File name of the glibc build next to the static binary.
const GNU_BINARY: &str = "hybrid-gnu";

/// Set for `hybrid-gnu` when the static build started it, to the static build's path: the
/// dispatch never repeats, and an update replaces both ([`launcher`]).
pub const DISPATCHED: &str = "HYBRID_RUNTIME_DISPATCHED";

/// What to log about the runtime once the logger runs.
#[derive(Debug)]
pub enum Outcome {
    /// Nothing to say.
    None,
    /// An info line.
    #[cfg_attr(
        all(target_os = "linux", target_env = "musl"),
        allow(dead_code, reason = "only constructed on the other targets")
    )]
    Info(String),
    /// A warning: the server starts without plugins.
    #[cfg_attr(
        not(all(target_os = "linux", target_env = "musl")),
        allow(dead_code, reason = "only constructed on the other targets")
    )]
    Warn(String),
    /// An error: plugins are wanted and cannot be loaded, so the server does not start.
    #[cfg_attr(
        not(all(target_os = "linux", target_env = "musl")),
        allow(dead_code, reason = "only constructed on the other targets")
    )]
    Fail(String),
}

impl Outcome {
    /// Whether the server may load plugins (not after a warning: it starts without them).
    pub fn plugins(&self) -> bool {
        !matches!(self, Outcome::Warn(_))
    }

    /// Whether the server must not start.
    pub fn fails(&self) -> bool {
        matches!(self, Outcome::Fail(_))
    }

    pub fn log(&self) {
        match self {
            Outcome::None => {}
            Outcome::Info(message) => log::info!("{message}"),
            Outcome::Warn(message) => log::warn!("{message}"),
            Outcome::Fail(message) => log::error!("{message}"),
        }
    }
}

/// What the static build does about the plugins.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(
    not(all(target_os = "linux", target_env = "musl")),
    allow(dead_code, reason = "only used by the static build and the tests")
)]
enum Step {
    /// Run as it is; `warn`: say that the plugins are not loaded.
    Stay { warn: bool },
    /// Start `hybrid-gnu`, which lies next to it and is this build.
    Start,
    /// Download this release's `hybrid-gnu`, then start it.
    Fetch,
    /// Do not start: plugins are wanted, and this build has no release to fetch them from.
    Fail,
}

/// What `plugins/` holds.
#[derive(Debug, Clone, Copy)]
#[cfg_attr(
    not(all(target_os = "linux", target_env = "musl")),
    allow(dead_code, reason = "only used by the static build and the tests")
)]
struct Found {
    /// Native plugin packages.
    packages: bool,
    /// Plugins a layer runs: Paper and Spigot jars, WebAssembly plugins.
    jars: bool,
}

/// The decision of the static build: `runtime` (`plugins.runtime`), what `plugins/` holds,
/// whether the right `hybrid-gnu` lies next to it and whether this is a release build (only
/// those have a `hybrid-gnu` to download).
#[cfg_attr(
    not(all(target_os = "linux", target_env = "musl")),
    allow(dead_code, reason = "only used by the static build and the tests")
)]
fn step(runtime: PluginRuntime, found: Found, gnu: bool, release: bool) -> Step {
    let wanted = match runtime {
        PluginRuntime::Static => false,
        PluginRuntime::Gnu => true,
        PluginRuntime::Auto => found.packages || found.jars,
    };
    match (wanted, gnu, release) {
        (false, ..) => Step::Stay {
            warn: runtime == PluginRuntime::Static && found.packages,
        },
        (true, true, _) => Step::Start,
        (true, false, true) => Step::Fetch,
        (true, false, false) => Step::Fail,
    }
}

/// Replaces this static build with `hybrid-gnu` when the server folder `dir` has plugins and
/// `plugins.runtime` allows it, downloading it first when it is missing. Where plugins are
/// wanted and that is not possible, the server must not start ([`Outcome::Fail`]).
/// Runs first in `run`, while the process has one thread.
#[cfg(all(target_os = "linux", target_env = "musl"))]
pub fn dispatch(dir: &Path, version: &str, note: Option<&str>) -> Outcome {
    use hybrid_plugin_host::loader;
    use std::os::unix::process::CommandExt as _;

    // An invalid configuration is reported by the server start.
    let Ok(config) = hybrid_config::Config::peek(dir) else {
        return Outcome::None;
    };
    let rules = &config.server.plugins;
    if !rules.enabled {
        return Outcome::None;
    }
    let plugins = dir.join("plugins");
    let in_plugins = Found {
        packages: loader::has_packages(&plugins),
        jars: !loader::bukkit_jars(&plugins).is_empty()
            || !loader::wasm_plugins(&plugins).is_empty(),
    };
    let Ok(exe) = std::env::current_exe() else {
        return cannot_load("cannot find the server program", None);
    };
    let gnu = exe.with_file_name(GNU_BINARY);
    let found = gnu.is_file().then(|| same_build(&gnu, version));
    // Release builds embed the third-party licences; only they have a release to fetch from.
    let release = !env!("HYBRID_THIRD_PARTY").is_empty();
    match step(rules.runtime, in_plugins, found == Some(Ok(())), release) {
        Step::Stay { warn: false } => return Outcome::None,
        Step::Stay { warn: true } => {
            return Outcome::Warn(
                "Starting without plugins: plugins.runtime = \"static\", and the static build \
                 cannot load plugins"
                    .to_owned(),
            );
        }
        Step::Start | Step::Fetch if std::env::var_os(DISPATCHED).is_some() => {
            return cannot_load(&format!("{GNU_BINARY} started it again"), None);
        }
        Step::Start => {}
        Step::Fetch => {
            if let Err(why) = fetch(&exe, &gnu, version) {
                return cannot_load(&why, Some(&gnu));
            }
        }
        Step::Fail => {
            let why = match found {
                Some(Err(why)) => why,
                _ => format!("{} is missing", gnu.display()),
            };
            return cannot_load(&why, Some(&gnu));
        }
    }
    let mut args = std::env::args_os();
    let arg0 = args.next().unwrap_or_else(|| gnu.clone().into_os_string());
    let mut command = std::process::Command::new(&gnu);
    command.arg0(arg0).args(args).env(DISPATCHED, &exe);
    if let Some(note) = note {
        command.env(crate::update::NOTE, note);
    }
    let err = command.exec();
    cannot_load(&format!("starting {} failed: {err}", gnu.display()), None)
}

/// Whether the program `gnu` is this build (`version`: the first line of `hybrid version`).
#[cfg(all(target_os = "linux", target_env = "musl"))]
fn same_build(gnu: &Path, version: &str) -> Result<(), String> {
    let out = std::process::Command::new(gnu)
        .arg("version")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("cannot start {}: {e}", gnu.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let first = stdout.lines().next().unwrap_or("").trim();
    if out.status.success() && first == version {
        Ok(())
    } else {
        Err(format!(
            "{} is another build ({first:?}, this one is {version:?})",
            gnu.display()
        ))
    }
}

/// Downloads this release's `hybrid-gnu` to `gnu` (next to `exe`, with its permissions),
/// replacing another build there only once the download is checked and is this build.
#[cfg(all(target_os = "linux", target_env = "musl"))]
fn fetch(exe: &Path, gnu: &Path, version: &str) -> Result<(), String> {
    let build = hybrid_server::plugin_build();
    eprintln!(
        "plugins/ holds plugins, which this static build cannot load: downloading {} ({})",
        build.asset, build.page
    );
    let part = PathBuf::from(format!(
        "{}.{}.part",
        gnu.display(),
        hybrid_platform::process::id()
    ));
    build
        .fetch(&part)
        .map_err(|e| format!("downloading {} failed: {e}", build.asset))?;
    hybrid_net::handover::keep_access(exe, &part);
    let renamed = same_build(&part, version)
        .and_then(|()| std::fs::rename(&part, gnu).map_err(|e| format!("{}: {e}", gnu.display())));
    if renamed.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    renamed
}

/// Plugins are wanted and cannot be loaded: says why and what to download (`gnu`: where).
#[cfg(all(target_os = "linux", target_env = "musl"))]
fn cannot_load(why: &str, gnu: Option<&Path>) -> Outcome {
    let build = hybrid_server::plugin_build();
    let place = gnu.map_or_else(
        || format!("next to this program as {GNU_BINARY}"),
        |gnu| format!("as {}", gnu.display()),
    );
    Outcome::Fail(format!(
        "Not starting: this static build cannot load plugins, and {GNU_BINARY}, which loads \
         them, cannot be used ({why}). Download {} from {} and put it {place} (chmod +x), or \
         use the release archive (.tar.xz), which holds {GNU_BINARY}. To start without plugins \
         instead, set plugins.runtime = \"static\".",
        build.asset, build.page
    ))
}

/// The host of this process: this program, and the static build that started it
/// ([`DISPATCHED`]), the program the server is started with, which an update replaces too.
pub fn host() -> hybrid_server::Host {
    let mut host = hybrid_server::Host::this_program();
    host.launcher = std::env::var_os(DISPATCHED)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    host
}

/// Builds that load plugins themselves: says when the static build started this one.
#[cfg(not(all(target_os = "linux", target_env = "musl")))]
pub fn dispatch(_dir: &Path, _version: &str, _note: Option<&str>) -> Outcome {
    if std::env::var_os(DISPATCHED).is_some() {
        Outcome::Info(format!(
            "Runtime: {GNU_BINARY}, started by the static build to load the plugins"
        ))
    } else {
        Outcome::None
    }
}

#[cfg(test)]
mod tests {
    use super::{Found, Step, step};
    use hybrid_config::PluginRuntime::{Auto, Gnu, Static};

    const NONE: Found = Found {
        packages: false,
        jars: false,
    };
    const PACKAGES: Found = Found {
        packages: true,
        jars: false,
    };
    const JARS: Found = Found {
        packages: false,
        jars: true,
    };
    const BOTH: Found = Found {
        packages: true,
        jars: true,
    };

    #[test]
    fn plugins_without_gnu_fetch_it_or_stop() {
        // auto with packages or Bukkit jars, hybrid-gnu missing: the release build fetches
        // it, another build stops; it never runs on without the plugins.
        for found in [PACKAGES, JARS, BOTH] {
            assert_eq!(step(Auto, found, false, true), Step::Fetch);
            assert_eq!(step(Auto, found, false, false), Step::Fail);
            assert_eq!(step(Auto, found, true, false), Step::Start);
        }
        assert_eq!(step(Gnu, NONE, false, true), Step::Fetch);
        assert_eq!(step(Gnu, NONE, false, false), Step::Fail);
    }

    #[test]
    fn no_plugins_or_static_run_as_they_are() {
        assert_eq!(step(Auto, NONE, false, true), Step::Stay { warn: false });
        assert_eq!(
            step(Static, PACKAGES, false, false),
            Step::Stay { warn: true }
        );
        assert_eq!(step(Static, JARS, false, true), Step::Stay { warn: false });
        assert_eq!(step(Static, BOTH, true, true), Step::Stay { warn: true });
    }
}
