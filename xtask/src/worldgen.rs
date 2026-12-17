//! `cargo xtask worldgen sweep`: world generation against Vanilla over many seeds, all
//! dimensions and world types (#223); `cargo xtask light sweep`: light after generation and
//! after scripted block changes the same way (#237).
//!
//! Compiles the Java harness on the pinned jar (like `golden regen`), lets
//! `golden/WorldSweep.java` (`LightSweep.java`) generate the areas in Vanilla, then runs the
//! ignored test `hybrid-worldgen/tests/vanilla_sweep.rs`
//! (`hybrid-light/tests/vanilla_light_sweep.rs`), which does the same with Hybrid and
//! compares chunk by chunk. Results go to `target/worldgen-sweep/` (`target/light-sweep/`),
//! `summary.md`.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use crate::Result;
use crate::golden;
use crate::vanilla::{download, http_json, java_tool, remove_dir, run, sha1_file};

/// Every world type and dimension the sweep covers.
const KINDS: [&str; 6] = [
    "overworld",
    "nether",
    "end",
    "amplified",
    "large_biomes",
    "flat",
];

/// The worldgen sweep's kinds: [`KINDS`] plus `inline`, a data pack dimension with inline noise
/// settings and biome source ([`INLINE_DIMENSION`], #417).
const WORLDGEN_KINDS: [&str; 7] = [
    "overworld",
    "nether",
    "end",
    "amplified",
    "large_biomes",
    "flat",
    "inline",
];

/// The `minecraft:noise` generator of the `inline` kind, relative to the repository root.
const INLINE_DIMENSION: &str = "crates/hybrid-worldgen/tests/data/inline_dimension.json";

/// SplitMix64: the seeds and far areas from the start seed.
fn mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// One kind of sweep.
struct Sweep {
    /// Name in messages, e.g. `worldgen sweep`.
    name: &'static str,
    /// Java class under `dev.hybrid.extractor.golden`.
    class: &'static str,
    /// Output under `target/`.
    out: &'static str,
    /// Crate and test that compare.
    package: &'static str,
    test: &'static str,
    /// Chunks per side of the origin area.
    size: i32,
    /// The kinds it covers (all by default).
    kinds: &'static [&'static str],
}

/// `cargo xtask worldgen sweep [--seed N] [--seeds N] [--world-seed N]... [--size N]
/// [--kinds a,b] [--area <min chunk x>,<min chunk z>,<size>]... [--keep]`; `--area` replaces
/// the origin and far areas.
pub fn sweep(root: &Path, args: &[&str]) -> Result<()> {
    run_sweep(
        root,
        args,
        &Sweep {
            name: "worldgen sweep",
            class: "WorldSweep",
            out: "worldgen-sweep",
            package: "hybrid-worldgen",
            test: "vanilla_sweep",
            size: 16,
            kinds: &WORLDGEN_KINDS,
        },
    )
}

/// `cargo xtask light sweep [--seed N] [--seeds N] [--world-seed N]... [--size N] [--kinds a,b]
/// [--keep]`.
pub fn light_sweep(root: &Path, args: &[&str]) -> Result<()> {
    run_sweep(
        root,
        args,
        &Sweep {
            name: "light sweep",
            class: "LightSweep",
            out: "light-sweep",
            package: "hybrid-light",
            test: "vanilla_light_sweep",
            size: 6,
            kinds: &KINDS,
        },
    )
}

fn run_sweep(root: &Path, args: &[&str], sweep: &Sweep) -> Result<()> {
    let name = sweep.name;
    let mut start: Option<u64> = None;
    let mut seeds = 3_usize;
    let mut size = sweep.size;
    let mut kinds: Vec<String> = sweep.kinds.iter().map(|k| (*k).to_owned()).collect();
    let mut explicit: Vec<i64> = Vec::new();
    let mut keep = false;
    let mut areas: Vec<(i32, i32, i32)> = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().copied().ok_or(format!("{name} needs a value"));
        match *arg {
            "--seed" => {
                start = Some(
                    value("--seed")?
                        .parse()
                        .map_err(|e| format!("--seed: {e}"))?,
                );
            }
            "--seeds" => {
                seeds = value("--seeds")?
                    .parse()
                    .map_err(|e| format!("--seeds: {e}"))?;
            }
            "--size" => {
                size = value("--size")?
                    .parse()
                    .map_err(|e| format!("--size: {e}"))?;
            }
            "--world-seed" => explicit.push(
                value("--world-seed")?
                    .parse()
                    .map_err(|e| format!("--world-seed: {e}"))?,
            ),
            "--kinds" => {
                kinds = value("--kinds")?.split(',').map(str::to_owned).collect();
                if let Some(k) = kinds.iter().find(|k| !sweep.kinds.contains(&k.as_str())) {
                    return Err(format!(
                        "unknown kind {k} (kinds: {})",
                        sweep.kinds.join(", ")
                    ));
                }
            }
            "--keep" => keep = true,
            "--area" => {
                let text = value("--area")?;
                let parts: Vec<i32> = text
                    .split(',')
                    .map(str::parse)
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|e| format!("--area {text}: {e}"))?;
                let &[x, z, n] = parts.as_slice() else {
                    return Err(format!(
                        "--area {text}: expected <min chunk x>,<min chunk z>,<size>"
                    ));
                };
                areas.push((x, z, n));
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if size < 1 {
        return Err("--size must be at least 1".to_owned());
    }
    let mut state = start.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() / 86_400)
    });
    let start_seed = state;
    println!("{name}: start seed {start_seed}");
    let mut world_seeds = explicit;
    if world_seeds.is_empty() {
        world_seeds = (0..seeds).map(|_| mix(&mut state) as i64).collect();
    }
    // Per seed: the area around the origin and a far one (half the size) up to 20000 chunks
    // out, in every kind.
    let mut jobs = Vec::new();
    for &seed in &world_seeds {
        let far = |state: &mut u64| (mix(state) % 40_001) as i32 - 20_000;
        let (fx, fz) = (far(&mut state), far(&mut state));
        for kind in &kinds {
            if !areas.is_empty() {
                for (x, z, n) in &areas {
                    jobs.push(format!("{kind}:{seed}:{x}:{z}:{n}"));
                }
                continue;
            }
            jobs.push(format!("{kind}:{seed}:{}:{}:{size}", -size / 2, -size / 2));
            jobs.push(format!("{kind}:{seed}:{fx}:{fz}:{}", (size / 2).max(1)));
        }
    }
    let seeds_text: Vec<String> = world_seeds.iter().map(i64::to_string).collect();
    println!(
        "{name}: seeds {}, kinds {}, {} areas",
        seeds_text.join(" "),
        kinds.join(","),
        jobs.len()
    );

    let out = root.join("target").join(sweep.out);
    let header = format!(
        "Seeds: {} (`--seed {start_seed}`). Kinds: {}.\n\n",
        seeds_text.join(", "),
        kinds.join(", ")
    );
    compare_areas(root, sweep, &jobs, &out, None, &header, keep)
}

/// Generates `jobs` (`<kind>:<seed>:<x>:<z>:<size>`) in Vanilla into `<out>/vanilla`, then lets
/// the sweep's test generate and compare them, with the world packs of the `datapacks` folder
/// `packs` on both sides; the report goes to `<out>/summary.md` with `header` after its title.
fn compare_areas(
    root: &Path,
    sweep: &Sweep,
    jobs: &[String],
    out: &Path,
    packs: Option<&Path>,
    header: &str,
    keep: bool,
) -> Result<()> {
    let name = sweep.name;
    let key = golden::Key::current(root)?;
    let (classes, cp, broken) = golden::harness(root, &key)?;
    if broken
        .files
        .iter()
        .any(|f| f.file_stem().and_then(|s| s.to_str()) == Some(sweep.class))
    {
        return Err(format!(
            "{} does not compile against {}:\n{}",
            sweep.class, key.minecraft, broken.errors
        ));
    }
    let work_dir = root.join("target/vanilla").join(&key.minecraft);
    let vanilla = out.join("vanilla");
    remove_dir(out)?;
    std::fs::create_dir_all(&vanilla).map_err(|e| format!("{}: {e}", vanilla.display()))?;
    let sep = if cfg!(windows) { ";" } else { ":" };
    let classpath = format!("{}{sep}{cp}", classes.display());

    // A few JVMs, each with its share of the areas.
    let started = std::time::Instant::now();
    let jvms = std::thread::available_parallelism()
        .map_or(1, |n| (n.get() / 4).max(1))
        .min(3)
        .min(jobs.len());
    let reference = |mode: &str| {
        sweep.class == "WorldSweep"
            && packs.is_none()
            && std::env::var_os("SWEEP_REFERENCES").is_some()
            && Command::new("python3")
                .current_dir(root)
                .args(["scripts/sweep-cache.py", mode])
                .arg(&vanilla)
                .arg(java_tool("java"))
                .args([&classpath, INLINE_DIMENSION, &jvms.to_string()])
                .args(jobs)
                .status()
                .is_ok_and(|s| s.success())
    };
    if reference("restore") {
        println!("{name}: restored verified Vanilla reference for diagnosis");
    } else {
        std::thread::scope(|s| {
            let handles: Vec<_> = (0..jvms)
                .map(|i| {
                    let part: Vec<&String> = jobs.iter().skip(i).step_by(jvms).collect();
                    let (classpath, vanilla, work_dir) = (&classpath, &vanilla, &work_dir);
                    s.spawn(move || {
                        let mut java = Command::new(java_tool("java"));
                        if let Some(packs) = packs {
                            java.arg(format!("-Dhybrid.datapacks={}", packs.display()));
                        }
                        run(java
                            .current_dir(work_dir)
                            .arg("-Xmx3G")
                            .arg(format!(
                                "-Dhybrid.inline.dimension={}",
                                root.join(INLINE_DIMENSION).display()
                            ))
                            .arg("-cp")
                            .arg(classpath)
                            .arg(format!("dev.hybrid.extractor.golden.{}", sweep.class))
                            .arg(vanilla)
                            .args(part))
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().map_err(|_| "sweep thread panicked".to_owned())?)
                .collect::<Result<Vec<()>>>()
        })?;
        reference("store");
    }
    println!(
        "{name}: Vanilla reference for {} areas in {:.0} s",
        jobs.len(),
        started.elapsed().as_secs_f64()
    );

    let summary = out.join("summary.md");
    let result = run(
        Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
            .current_dir(root)
            .args([
                "test",
                "-q",
                "--release",
                "-p",
                sweep.package,
                "--test",
                sweep.test,
                "--",
                "--ignored",
                "--nocapture",
            ])
            .env("HYBRID_SWEEP_DIR", &vanilla)
            .env("HYBRID_SWEEP_REPORT", &summary)
            .envs(packs.map(|p| ("HYBRID_SWEEP_PACKS", p))),
    );
    if let Ok(text) = std::fs::read_to_string(&summary) {
        let text = text.replacen("\n\n", &format!("\n\n{header}"), 1);
        std::fs::write(&summary, text).map_err(|e| format!("{}: {e}", summary.display()))?;
    }
    if !keep {
        remove_dir(&vanilla)?;
    }
    println!("{name}: {}", summary.display());
    result
}

/// The pack sets of `cargo xtask worldgen packs`: name, Modrinth projects and sweep kinds.
const PACK_SETS: [(&str, &[&str], &str); 7] = [
    ("vanilla", &[], "overworld,nether,end"),
    ("terralith", &["terralith"], "overworld"),
    ("tectonic", &["tectonic"], "overworld"),
    (
        "terralith+tectonic",
        &["terralith", "tectonic"],
        "overworld",
    ),
    ("incendium", &["incendium"], "nether"),
    ("nullscape", &["nullscape"], "end"),
    ("structory", &["structory"], "overworld"),
];

/// `cargo xtask worldgen packs [--sets a,b] [--world-seed N] [--size N]
/// [--area <min chunk x>,<min chunk z>,<size>]... [--keep]`: the worldgen sweep with popular
/// worldgen data packs (#514). Each set's newest pack versions for the pinned Minecraft version
/// are downloaded from Modrinth at run time (SHA-1 checked, cached in `<cache>/worldgen-packs/`,
/// never committed), put into a `datapacks` folder and loaded on both sides like a new world's
/// packs. The set `vanilla` (no packs, same areas) gives the speed without packs. Reports go to
/// `target/worldgen-packs/<set>/summary.md`, an overview with load errors, differing areas and
/// Hybrid's chunks per second to `target/worldgen-packs/summary.md`.
pub fn packs(root: &Path, args: &[&str]) -> Result<()> {
    let mut sets: Vec<&str> = PACK_SETS.iter().map(|s| s.0).collect();
    let mut seed = 514_i64;
    let mut size = 8_i32;
    let mut keep = false;
    let mut areas: Vec<(i32, i32, i32)> = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().copied().ok_or(format!("{name} needs a value"));
        match *arg {
            "--sets" => {
                sets = value("--sets")?.split(',').collect();
                if let Some(s) = sets.iter().find(|s| !PACK_SETS.iter().any(|p| p.0 == **s)) {
                    let names: Vec<&str> = PACK_SETS.iter().map(|p| p.0).collect();
                    return Err(format!("unknown set {s} (sets: {})", names.join(", ")));
                }
            }
            "--world-seed" => {
                seed = value("--world-seed")?
                    .parse()
                    .map_err(|e| format!("--world-seed: {e}"))?;
            }
            "--size" => {
                size = value("--size")?
                    .parse()
                    .map_err(|e| format!("--size: {e}"))?;
            }
            "--keep" => keep = true,
            "--area" => {
                let text = value("--area")?;
                let parts: Vec<i32> = text
                    .split(',')
                    .map(str::parse)
                    .collect::<std::result::Result<_, _>>()
                    .map_err(|e| format!("--area {text}: {e}"))?;
                let &[x, z, n] = parts.as_slice() else {
                    return Err(format!(
                        "--area {text}: expected <min chunk x>,<min chunk z>,<size>"
                    ));
                };
                areas.push((x, z, n));
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if size < 1 {
        return Err("--size must be at least 1".to_owned());
    }
    if areas.is_empty() {
        // The origin and one far area (half the size) up to 2000 chunks out.
        let mut state = seed.cast_unsigned();
        let mut far = || (mix(&mut state) % 4_001) as i32 - 2_000;
        let (fx, fz) = (far(), far());
        areas = vec![(-size / 2, -size / 2, size), (fx, fz, (size / 2).max(1))];
    }
    let key = golden::Key::current(root)?;
    let cache = hybrid_datagen::cache::cache_root(root).join("worldgen-packs");
    std::fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let base = root.join("target/worldgen-packs");
    let sweep = Sweep {
        name: "worldgen packs",
        class: "WorldSweep",
        out: "worldgen-packs",
        package: "hybrid-worldgen",
        test: "vanilla_sweep",
        size,
        kinds: &WORLDGEN_KINDS,
    };
    let mut overview = String::from(
        "# Worldgen data packs against Vanilla\n\n| set | packs | result | areas differing | Hybrid chunks/s |\n|---|---|---|---|---|\n",
    );
    let mut failed = Vec::new();
    let mut baseline: Vec<(String, f64)> = Vec::new();
    for set in &sets {
        let Some(&(name, projects, kinds)) = PACK_SETS.iter().find(|p| p.0 == *set) else {
            continue;
        };
        let out = base.join(name.replace('+', "-"));
        let folder = base.join(format!("{}.datapacks", name.replace('+', "-")));
        remove_dir(&folder)?;
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let mut files = Vec::new();
        for project in projects {
            let file = modrinth_pack(&cache, project, &key.minecraft)?;
            let name = file.file_name().ok_or("pack file name")?;
            std::fs::copy(&file, folder.join(name))
                .map_err(|e| format!("{}: {e}", file.display()))?;
            files.push(name.to_string_lossy().into_owned());
        }
        let jobs: Vec<String> = kinds
            .split(',')
            .flat_map(|kind| {
                areas
                    .iter()
                    .map(move |(x, z, n)| format!("{kind}:{seed}:{x}:{z}:{n}"))
            })
            .collect();
        println!("worldgen packs: {name} ({})", files.join(", "));
        let header = format!(
            "Set {name}: {}. Seed {seed}. Kinds: {kinds}.\n\n",
            if files.is_empty() {
                "no packs".to_owned()
            } else {
                files.join(", ")
            }
        );
        let packs = (!projects.is_empty()).then_some(folder.as_path());
        let result = compare_areas(root, &sweep, &jobs, &out, packs, &header, keep);
        let summary = std::fs::read_to_string(out.join("summary.md")).unwrap_or_default();
        let (differing, rates) = summary_numbers(&summary);
        if *set == "vanilla" {
            baseline.clone_from(&rates);
        }
        let rate_list: Vec<String> = rates
            .iter()
            .map(|(kind, v)| match baseline.iter().find(|b| b.0 == *kind) {
                Some((_, base)) if *set != "vanilla" => {
                    format!("{kind} {v:.1} (no packs {base:.1})")
                }
                _ => format!("{kind} {v:.1}"),
            })
            .collect();
        let rate_text = if rate_list.is_empty() {
            "–".to_owned()
        } else {
            rate_list.join(", ")
        };
        let status = match &result {
            Ok(()) => "identical".to_owned(),
            Err(_) if summary.is_empty() => "load or generation error".to_owned(),
            Err(_) => "differs".to_owned(),
        };
        if let Err(e) = &result {
            failed.push(format!("{name}: {e}"));
        }
        let _ = writeln!(
            overview,
            "| {name} | {} | {status} | {differing} | {rate_text} |",
            files.join(", ")
        );
        if !keep {
            remove_dir(&folder)?;
        }
    }
    let path = base.join("summary.md");
    std::fs::write(&path, &overview).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{overview}\nworldgen packs: {}", path.display());
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("worldgen packs differ:\n{}", failed.join("\n")))
    }
}

/// From a sweep summary: "<differing> of <areas>" and Hybrid's chunks per second by kind
/// (`Chunks/s: overworld 25.0, nether 40.1`).
fn summary_numbers(summary: &str) -> (String, Vec<(String, f64)>) {
    let differing = summary
        .lines()
        .find(|l| l.contains(" with differences"))
        .and_then(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let areas = words.first()?;
            let diff = words.get(2)?;
            Some(format!("{diff} of {areas}"))
        })
        .unwrap_or_else(|| "–".to_owned());
    let speeds = summary
        .lines()
        .find_map(|l| l.strip_prefix("Chunks/s: "))
        .map(|list| {
            list.trim_end_matches('.')
                .split(", ")
                .filter_map(|entry| {
                    let (kind, speed) = entry.split_once(' ')?;
                    Some((kind.to_owned(), speed.parse().ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    (differing, speeds)
}

/// The newest data pack file of Modrinth project `project` for Minecraft `version`, downloaded
/// into `cache` (SHA-1 checked); the newest cached one when Modrinth cannot be reached.
fn modrinth_pack(cache: &Path, project: &str, version: &str) -> Result<std::path::PathBuf> {
    let url = format!(
        "https://api.modrinth.com/v2/project/{project}/version?loaders=%5B%22datapack%22%5D&game_versions=%5B%22{version}%22%5D"
    );
    let dir = cache.join(project);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let versions = match http_json(&url) {
        Ok(v) => v,
        Err(e) => {
            println!("worldgen packs: {e}; using the cached {project} pack");
            let cached = std::fs::read_dir(&dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "zip"))
                .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok());
            return cached.ok_or(format!("no cached {project} pack"));
        }
    };
    let files = versions
        .get(0)
        .and_then(|v| v["files"].as_array())
        .ok_or(format!("{project}: no data pack for Minecraft {version}"))?;
    let file = files
        .iter()
        .find(|f| f["primary"].as_bool() == Some(true))
        .or_else(|| files.first())
        .ok_or(format!("{project}: no file"))?;
    let (Some(name), Some(sha1), Some(file_url)) = (
        file["filename"].as_str(),
        file["hashes"]["sha1"].as_str(),
        file["url"].as_str(),
    ) else {
        return Err(format!("{project}: incomplete file entry"));
    };
    if name.contains(['/', '\\'])
        || !Path::new(name)
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("zip"))
    {
        return Err(format!("{project}: unexpected file name {name}"));
    }
    let path = dir.join(name);
    if !path.exists() || sha1_file(&path)? != sha1 {
        println!("worldgen packs: downloading {file_url}");
        download(file_url, &path)?;
        let actual = sha1_file(&path)?;
        if actual != sha1 {
            return Err(format!("{name}: SHA-1 {actual}, expected {sha1}"));
        }
    }
    Ok(path)
}
