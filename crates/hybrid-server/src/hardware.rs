//! Weak hardware (`performance.hardware`, #602): what one core can do, measured at startup
//! with a short calibration, together with the cores, the CPU quota, the steal time and the
//! memory, gives the hardware class. On weak hardware the defaults the operator did not set
//! are lowered ([`Hardware::adapt`]) in every profile but `vanilla`.
//!
//! The core score is cached in `cache/hardware.toml` (the best of the first [`RUNS`]
//! measurements) and measured again when the CPU, the cores or the CPU limit change.

use hybrid_platform::time::Duration;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use hybrid_config::{AutoOr, Config, HardwareClass, Profile, toml};

use crate::budget::{Budget, Limits, MemoryPlan};

/// Measurements cached per hardware before the best one is kept for good.
const RUNS: i64 = 3;
/// The calibration stops after this long.
const CALIBRATION: Duration = Duration::from_millis(30);
/// Most batches of the calibration.
const MAX_BATCHES: u32 = 16;
/// Units of work in one timed batch.
const BATCH_UNITS: usize = 4;
/// Nanoseconds of the fastest batch on a current desktop core (score 100).
const REFERENCE_NANOS: u128 = 400_000;
/// Version of the workload: a new one invalidates cached scores.
const WORKLOAD: &str = "w1";
/// Words of the buffer the calibration reads (4 MiB: larger than the caches of small CPUs).
const BUFFER_WORDS: usize = 1 << 19;
/// Below this core score the hardware is weak whatever the cores.
const WEAK_SCORE: u32 = 30;
/// Below this many reference cores (score × cores) the hardware is weak.
const WEAK_CAPACITY: f64 = 2.0;
/// Below this much memory the hardware is weak.
const WEAK_MEMORY: u64 = 3 << 29;
/// From this many reference cores, a core score of at least 60 and 8 GiB the hardware is
/// strong.
const STRONG_CAPACITY: f64 = 8.0;

/// What the server knows about its hardware.
#[derive(Clone, Debug)]
pub(crate) struct Hardware {
    /// The class in force.
    pub(crate) class: HardwareClass,
    /// Speed of one core, 100 = a current desktop core; `None` when not measured.
    score: Option<u32>,
    /// Cores the server may use, less the steal time.
    cores: f64,
    /// Share of the CPU time the hypervisor took (since boot).
    steal: f64,
    /// Memory the server may use: the limit, else the machine's.
    memory: Option<u64>,
    /// What the memory limit allows (with the free physical memory as the limit on weak
    /// hardware without one).
    plan: MemoryPlan,
    /// Where the class comes from.
    source: String,
}

impl Hardware {
    /// Measures or reads the hardware class and lowers the defaults on weak hardware; logs
    /// one line. Without the network (tests) the core score is not measured.
    /// Returns the budget of the limits the server runs under.
    pub(crate) fn setup(dir: &Path, config: &mut Config, measure: bool) -> (Arc<Budget>, Hardware) {
        let mut limits = Limits::detect(config.server.budget.cpu, config.server.budget.memory);
        let mut hardware = Hardware::detect(dir, &limits, config.server.hardware.class, measure);
        let weak = hardware.class == HardwareClass::Weak;
        if weak
            && limits.memory.is_none()
            && let Some(memory) = physical_budget()
        {
            // No limit is set (or the kernel does not enforce cgroup memory limits): the
            // memory pressure rules and the caches follow what the machine has free.
            limits.memory = Some(memory);
            limits.memory_source = "free physical memory, weak hardware";
        }
        hardware.plan = MemoryPlan::of(limits.memory);
        let changes = hardware.adapt(config);
        let budget = Budget::new(
            limits,
            config.server.threads.compute_nice,
            config.server.threads.compute_idle,
        );
        if hardware.cheap_compression(config) {
            budget.use_cheap_compression();
        }
        hardware.log(config, &changes, &budget.describe());
        let on = config.server.hardware.fixed_savings;
        let fixed = fixed_savings(config, on);
        log_fixed_savings(on, &fixed);
        if hardware.slow_core() {
            budget.keep_rebuildable();
        }
        if !hardware.plan.is_normal() && hybrid_platform::limits::limited_memory().is_some() {
            // Little memory in a cgroup that counts the program's pages: a fault in its code
            // reads a few pages instead of the device's read-ahead, so the code the server runs
            // fits next to its own memory, and the empty server keeps it.
            hybrid_platform::limits::small_program_reads();
            budget.keep_program();
        }
        if !crate::embedded() {
            budget
                .huge_pages()
                .setup(config.server.memory.huge_pages, budget.limits().memory);
        }
        (Arc::new(budget), hardware)
    }

    fn detect(dir: &Path, limits: &Limits, class: HardwareClass, measure: bool) -> Hardware {
        let steal = hybrid_platform::limits::steal_share();
        let memory = limits
            .memory
            .or_else(hybrid_platform::limits::total_memory);
        let mut hardware = Hardware {
            class,
            score: None,
            cores: limits.cpu * (1.0 - steal),
            steal,
            memory,
            plan: MemoryPlan::NORMAL,
            source: "performance.hardware.class".to_owned(),
        };
        if class != HardwareClass::Auto {
            return hardware;
        }
        if !measure {
            hardware.class = HardwareClass::Normal;
            "not measured".clone_into(&mut hardware.source);
            return hardware;
        }
        let (score, source) = cached_score(dir, limits);
        hardware.score = Some(score);
        hardware.source = source;
        hardware.class = classify(score, hardware.cores, memory);
        hardware
    }

    /// Weak because of a slow core (or set to weak, without a measurement): rebuilding the world
    /// generators takes seconds there, and such devices often read the program from slow
    /// storage. Weak only for few cores or little memory with a fast core (a small VPS or
    /// container), it rebuilds and reads them as fast as normal hardware.
    fn slow_core(&self) -> bool {
        self.class == HardwareClass::Weak && self.score.is_none_or(|score| score < WEAK_SCORE)
    }

    /// Lowers the defaults the operator did not set when the hardware is weak and the profile
    /// adapts (`performance.hardware.auto-adapt`). Returns the changes for the log.
    pub(crate) fn adapt(&self, config: &mut Config) -> Vec<String> {
        let mut changes = Vec::new();
        if self.class == HardwareClass::Weak && adapts(config) {
            changes = apply(config, weak_changes(&self.plan));
            if self.cheap_compression(config) {
                changes.push(
                    "network.compression-level \"auto\" from level 2 instead of 4".to_owned(),
                );
            }
        }
        changes
    }

    /// Whether `network.compression-level = "auto"` starts from the cheaper level
    /// ([`Budget::use_cheap_compression`]): weak hardware, a profile that adapts and the
    /// operator left the key unset. It stays `"auto"`: a slow link still gets the slower
    /// levels its connection measures room for.
    fn cheap_compression(&self, config: &Config) -> bool {
        self.class == HardwareClass::Weak
            && adapts(config)
            && !config.is_explicit("network.compression-level")
            && matches!(config.server.network.compression_level, AutoOr::Auto)
    }

    /// Logs the class, the measurement and the `budget` the server runs under in one line.
    fn log(&self, config: &Config, changes: &[String], budget: &str) {
        let mut what = format!("{}", self.class);
        let _ = write!(what, " (");
        if let Some(score) = self.score {
            let _ = write!(what, "core score {score}, ");
        }
        let _ = write!(what, "{:.2} cores", self.cores);
        if self.steal >= 0.01 {
            let _ = write!(what, ", {:.0} % steal time", self.steal * 100.0);
        }
        if let Some(memory) = self.memory {
            let _ = write!(what, ", {} MiB", memory >> 20);
        }
        let _ = write!(what, "; {}), budget {budget}", self.source);
        if self.class != HardwareClass::Weak {
            log::info!("Hardware: {what}");
        } else if !config.server.hardware.auto_adapt && !vanilla_like(config.profile) {
            log::info!("Hardware: {what} - not adapting (performance.hardware.auto-adapt = false)");
        } else if !adapts(config) {
            log::info!(
                "Hardware: {what} - profile {} keeps Vanilla's settings; the profiles balanced, \
                 spigot, performance and crowd adapt them to weak hardware",
                config.profile
            );
        } else if changes.is_empty() {
            log::info!("Hardware: {what} - adapting: nothing, every key is set explicitly");
        } else {
            log::info!("Hardware: {what} - adapting: {}", changes.join(", "));
        }
    }
}

fn vanilla_like(profile: Profile) -> bool {
    profile == Profile::Vanilla
}

fn adapts(config: &Config) -> bool {
    config.server.hardware.auto_adapt && !vanilla_like(config.profile)
}

/// Changes the defaults of `changes` the operator did not set; the changes for the log.
fn apply(config: &mut Config, changes: Vec<(&'static str, Change)>) -> Vec<String> {
    let mut done = Vec::new();
    for (key, change) in changes {
        match config.adapt_default(key, change) {
            Ok(Some((old, new))) => done.push(format!("{key} {old} -> {new}")),
            Ok(None) => {}
            Err(e) => log::warn!("Adapting the defaults: {e}"),
        }
    }
    done
}

/// Applies the fixed savings when `on` (`performance.hardware.fixed-savings` of the running
/// server: the key needs a restart), whatever the load and the hardware class; off nothing
/// changes. Returns the changes for the log.
pub(crate) fn fixed_savings(config: &mut Config, on: bool) -> Vec<String> {
    if !on {
        return Vec::new();
    }
    let view = i64::from(config.properties.view_distance);
    let simulation = i64::from(config.properties.simulation_distance);
    apply(config, fixed_changes(view, simulation))
}

fn log_fixed_savings(on: bool, changes: &[String]) {
    if !on {
        log::debug!("Fixed savings: off (performance.hardware.fixed-savings)");
    } else if changes.is_empty() {
        log::info!(
            "Fixed savings: on (performance.hardware.fixed-savings), nothing changed: every key \
             is set explicitly or already lower"
        );
    } else {
        log::info!(
            "Fixed savings: on (performance.hardware.fixed-savings): {}",
            changes.join(", ")
        );
    }
}

/// The class of a core score, the cores and the memory.
fn classify(score: u32, cores: f64, memory: Option<u64>) -> HardwareClass {
    let capacity = f64::from(score) / 100.0 * cores;
    if score < WEAK_SCORE || capacity < WEAK_CAPACITY || memory.is_some_and(|m| m < WEAK_MEMORY) {
        HardwareClass::Weak
    } else if capacity >= STRONG_CAPACITY && score >= 60 && memory.is_none_or(|m| m >= 8 << 30) {
        HardwareClass::Strong
    } else {
        HardwareClass::Normal
    }
}

/// A change of one default: the current value to the new one (`None` keeps it).
type Change = Box<dyn Fn(&toml::Value) -> Option<toml::Value>>;

/// The defaults weak hardware changes. Nothing is capped while the server has headroom: the
/// cheaper packet compression ([`Hardware::cheap_compression`]) keeps measuring per
/// connection, the rest turns on the load-based regulator
/// (`performance.overload`), which sheds work only while ticks are slow or memory is short and
/// gives it back once they are not. A memory tier without packet recompression
/// ([`MemoryPlan::packet_recompression`]) turns it off.
fn weak_changes(plan: &MemoryPlan) -> Vec<(&'static str, Change)> {
    let mut changes: Vec<(&'static str, Change)> = vec![
        ("performance.overload.tick-millis", or_set(45)),
        ("performance.overload.memory-percent", or_set(85)),
        // Small memory: pressure may take the view distance further down (and back up when
        // it eases).
        (
            "performance.overload.min-view-distance",
            or_cap(i64::MAX, i64::from(plan.min_view_distance)),
        ),
    ];
    if !plan.packet_recompression {
        changes.push((
            "performance.chunks.packet-recompression",
            Box::new(|v| set_int(v, 0)),
        ));
    }
    changes
}

/// The fixed savings (`performance.hardware.fixed-savings`), with the view and simulation
/// distance of `server.properties` (what `"vanilla"` stands for): caps that hold whatever the
/// load, for small machines whose operator prefers lower tick times and memory to using every
/// spare moment.
fn fixed_changes(view: i64, simulation: i64) -> Vec<(&'static str, Change)> {
    let mut changes: Vec<(&'static str, Change)> = vec![
        ("performance.distances.view-distance", or_cap(view, 8)),
        (
            "performance.distances.simulation-distance",
            or_cap(simulation, 6),
        ),
        ("performance.chunks.max-jobs", or_cap(i64::MAX, 16)),
        (
            "performance.chunks.packet-recompression",
            Box::new(|v| set_int(v, 0)),
        ),
        (
            "performance.mobs.path-nodes-per-tick",
            Box::new(|v| match v.as_integer() {
                Some(n) if n == 0 || n > 20_000 => Some(toml::Value::Integer(20_000)),
                _ => None,
            }),
        ),
        ("storage.autosave.tick-budget", or_cap(i64::MAX, 250)),
        ("pregen.max-chunks-in-flight", or_cap(i64::MAX, 16)),
    ];
    for key in [
        "performance.activation-range.animals",
        "performance.activation-range.monsters",
        "performance.activation-range.raiders",
        "performance.activation-range.misc",
        "performance.activation-range.water",
        "performance.activation-range.villagers",
        "performance.activation-range.flying",
    ] {
        // 0 = always active (Vanilla) stays.
        changes.push((
            key,
            Box::new(|v| match v.as_integer() {
                Some(n) if n > 0 => Some(toml::Value::Integer((n * 3 / 4).max(1))),
                _ => None,
            }),
        ));
    }
    changes
}

fn set_int(v: &toml::Value, value: i64) -> Option<toml::Value> {
    (v.as_integer() != Some(value)).then_some(toml::Value::Integer(value))
}

/// At most `max`; a word (`"vanilla"`, `"disabled"`, `"auto"`) stands for `word`.
fn or_cap(word: i64, max: i64) -> Change {
    Box::new(move |v| {
        let n = v.as_integer().unwrap_or(word);
        (n > max).then_some(toml::Value::Integer(max))
    })
}

/// `value` where the rule is off (`"disabled"`); a number stays.
fn or_set(value: i64) -> Change {
    Box::new(move |v| v.is_str().then_some(toml::Value::Integer(value)))
}

/// The cached core score for this hardware, or a new measurement; with where it comes from.
fn cached_score(dir: &Path, limits: &Limits) -> (u32, String) {
    let path = dir.join("cache").join("hardware.toml");
    let fingerprint = fingerprint(limits);
    let cached: Option<toml::Table> = hybrid_platform::fs::read_to_string(&path)
        .ok()
        .and_then(|text| text.parse().ok())
        .filter(|t: &toml::Table| {
            t.get("fingerprint").and_then(toml::Value::as_str) == Some(fingerprint.as_str())
        });
    let field = |name: &str| cached.as_ref().and_then(|t| t.get(name)?.as_integer());
    let old = field("score").and_then(|s| u32::try_from(s).ok());
    let runs = field("runs").unwrap_or(0);
    if let Some(score) = old
        && runs >= RUNS
    {
        return (score, "cached".to_owned());
    }
    let started = hybrid_platform::time::now();
    let measured = calibrate();
    let took = started.elapsed();
    let score = old.map_or(measured, |old| old.max(measured));
    let mut table = toml::Table::new();
    table.insert("fingerprint".to_owned(), fingerprint.into());
    table.insert("score".to_owned(), i64::from(score).into());
    table.insert("runs".to_owned(), (runs + 1).into());
    let written = hybrid_platform::fs::create_dir_all(path.parent().unwrap_or(dir))
        .and_then(|()| hybrid_platform::fs::write(&path, table.to_string()));
    if let Err(e) = written {
        log::debug!("Cannot cache the hardware score in {}: {e}", path.display());
    }
    (score, format!("measured in {} ms", took.as_millis()))
}

/// What identifies the hardware: CPU model, architecture, cores and CPU limit.
fn fingerprint(limits: &Limits) -> String {
    let model = hybrid_platform::limits::cpu_model().unwrap_or_default();
    let cores = hybrid_platform::thread::cores().map_or(1, usize::from);
    format!(
        "{WORKLOAD} {} {model} {cores} {:.2}",
        std::env::consts::ARCH,
        limits.cpu
    )
}

/// The memory the server may fill without a limit: what is free on the machine now (with what
/// the server already holds), less an eighth of the machine for the system's file cache (the
/// program and the world files). `None` where the system does not report its memory.
fn physical_budget() -> Option<u64> {
    let total = hybrid_platform::limits::total_memory()?;
    let available = hybrid_platform::limits::available_memory()?;
    let own = hybrid_platform::limits::process().rss.unwrap_or(0);
    let budget = (available + own).min(total).saturating_sub(total / 8);
    (budget > 0).then_some(budget)
}

/// The core score: the fastest of timed batches of a fixed workload like world generation
/// (gradient noise from a permutation table, a stream through a buffer larger than small
/// caches and random reads in it), against the time of a current desktop core.
fn calibrate() -> u32 {
    let buffer: Vec<u64> = (0..BUFFER_WORDS as u64)
        .map(|i| i.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 7)
        .collect();
    let mut perm = [0u8; 512];
    for (i, p) in (0..=u8::MAX).cycle().zip(perm.iter_mut()) {
        *p = i.wrapping_mul(151) ^ (i >> 3);
    }
    let started = hybrid_platform::time::now();
    let mut best = u128::MAX;
    let mut seed = 1u64;
    for batch in 0..=MAX_BATCHES {
        let start = hybrid_platform::time::now();
        for _ in 0..BATCH_UNITS {
            seed = std::hint::black_box(unit(&perm, &buffer, seed));
        }
        // The first batch warms the caches up.
        if batch > 0 {
            best = best.min(start.elapsed().as_nanos());
        }
        if batch > 1 && started.elapsed() >= CALIBRATION {
            break;
        }
    }
    let score = (REFERENCE_NANOS * 100 / best.max(1)).clamp(1, 1000);
    u32::try_from(score).unwrap_or(1000)
}

/// One unit of the calibration workload.
fn unit(perm: &[u8; 512], buffer: &[u64], seed: u64) -> u64 {
    let mut acc = 0.0f64;
    let base = f64::from(u32::try_from(seed % 1024).unwrap_or(0)) * 0.37;
    for i in 0..2048 {
        let x = base + f64::from(i) * 0.173;
        acc += noise(perm, x, x * 0.71 + 3.1, x * 1.37 - 7.9);
    }
    let words = buffer.len() as u64;
    let index = |at: u64| usize::try_from(at % words).unwrap_or(0);
    let start = index(seed.wrapping_mul(4096));
    let mut sum = 0u64;
    for &w in buffer.iter().cycle().skip(start).take(8192) {
        sum = sum.wrapping_add(w);
    }
    let mut at = seed % words;
    for _ in 0..1024 {
        let w = buffer[index(at)];
        sum ^= w;
        at = (w ^ at.wrapping_mul(31)) % words;
    }
    seed.wrapping_add(sum) ^ acc.to_bits()
}

/// Improved gradient noise at one point.
#[allow(
    clippy::many_single_char_names,
    clippy::cast_possible_truncation,
    reason = "the names of the noise formula; the cell of a coordinate is a whole number far \
              inside i64"
)]
fn noise(perm: &[u8; 512], x: f64, y: f64, z: f64) -> f64 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let cell = |f: f64| usize::try_from((f as i64).rem_euclid(256)).unwrap_or(0);
    let (xi, yi, zi) = (cell(fx), cell(fy), cell(fz));
    let (x, y, z) = (x - fx, y - fy, z - fz);
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v, w) = (fade(x), fade(y), fade(z));
    let grad = |hash: u8, x: f64, y: f64, z: f64| {
        let h = hash & 15;
        let a = if h < 8 { x } else { y };
        let b = if h < 4 {
            y
        } else if h == 12 || h == 14 {
            x
        } else {
            z
        };
        (if h & 1 == 0 { a } else { -a }) + (if h & 2 == 0 { b } else { -b })
    };
    let lerp = |t: f64, a: f64, b: f64| a + t * (b - a);
    let a = usize::from(perm[xi]) + yi;
    let (aa, ab) = (usize::from(perm[a]) + zi, usize::from(perm[a + 1]) + zi);
    let b = usize::from(perm[xi + 1]) + yi;
    let (ba, bb) = (usize::from(perm[b]) + zi, usize::from(perm[b + 1]) + zi);
    lerp(
        w,
        lerp(
            v,
            lerp(u, grad(perm[aa], x, y, z), grad(perm[ba], x - 1.0, y, z)),
            lerp(
                u,
                grad(perm[ab], x, y - 1.0, z),
                grad(perm[bb], x - 1.0, y - 1.0, z),
            ),
        ),
        lerp(
            v,
            lerp(
                u,
                grad(perm[aa + 1], x, y, z - 1.0),
                grad(perm[ba + 1], x - 1.0, y, z - 1.0),
            ),
            lerp(
                u,
                grad(perm[ab + 1], x, y - 1.0, z - 1.0),
                grad(perm[bb + 1], x - 1.0, y - 1.0, z - 1.0),
            ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes() {
        // A Raspberry Pi 4: slow cores.
        assert_eq!(classify(18, 4.0, Some(4 << 30)), HardwareClass::Weak);
        // One fast core.
        assert_eq!(classify(100, 1.0, None), HardwareClass::Weak);
        // A small memory limit.
        assert_eq!(classify(100, 4.0, Some(1 << 30)), HardwareClass::Weak);
        assert_eq!(classify(90, 4.0, Some(4 << 30)), HardwareClass::Normal);
        assert_eq!(classify(100, 16.0, None), HardwareClass::Strong);
    }
}
