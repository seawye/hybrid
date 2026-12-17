//! `cargo xtask parity farms`: the farm-rate and dupe check for non-`vanilla` profiles (#799).
//!
//! Prepares the farm and contraption worlds of the parity corpus (like `parity worlds`, into
//! `target/parity-farms/`), then runs `parity_farms` (`hybrid_test::farm`): Vanilla's items
//! after the last tick (bulk store), Hybrid in the `vanilla` profile and in the checked
//! profile, and by default the checked profile once more under a forced overload (the overload
//! regulators at 1 ms, so every level they have is in force).

use std::path::Path;
use std::process::Command;

use crate::Result;
use crate::vanilla::{java_tool, run};

/// The worlds of the check: farms, mob and villager farms, item sorters and storage. Dupers are
/// left out (`balanced` turns their Vanilla dupes off on purpose), and so are worlds that produce no
/// items on their own (flying machines, trading halls, farms whose kill chamber is not in the
/// file or whose mobs get stuck; the reason is in their corpus entry).
const WORLDS: &[&str] = &[
    "gold_farm_gnembon",
    "raid_farm_413k",
    "guardian_farm_15k",
    "creeper_farm_72k",
    "sugarcane_8x8x8",
    "sugarcane_ilmango",
    "kelp_8x8x8",
    "kelp_module_vexed",
    "bamboo_8x8x8",
    "villager_breeder",
    "lithium_item_sorter",
    "item_sorter_mis_v5",
    "box_sorter_8gt",
    "scorpio_mis_base",
    "yams_storage",
];

/// Ticks per world (3 minutes): long enough for the slow farms to produce.
const TICKS: u32 = 3600;

/// The extra configuration of the overload run.
const OVERLOAD: &str = "\n[performance.overload]\ntick-millis = 1\n\n\
                        [performance.entity-tracking]\noverload-tick-millis = 1\n";

/// `cargo xtask parity farms [--profile NAME] [--config FILE] [--no-overload] [--ticks N]
/// [--tolerance PERCENT] [--slack ITEMS] [--jobs N] [--heap SIZE] [<world>...]`.
pub fn farms(root: &Path, args: &[&str]) -> Result<()> {
    let mut profile = "balanced".to_owned();
    let mut config = String::new();
    let mut overload = true;
    let mut ticks = TICKS;
    let mut pass: Vec<String> = Vec::new();
    let mut only: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().copied().ok_or(format!("{name} needs a value"));
        match *arg {
            "--profile" => value("--profile")?.clone_into(&mut profile),
            "--config" => {
                let file = value("--config")?;
                config = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
            }
            "--no-overload" => overload = false,
            "--ticks" => {
                ticks = value("--ticks")?
                    .parse()
                    .map_err(|e| format!("--ticks: {e}"))?;
            }
            "--tolerance" | "--slack" | "--jobs" | "--heap" => {
                let v = value(arg)?;
                pass.push((*arg).to_owned());
                pass.push(v.to_owned());
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            name => only.push(name.to_owned()),
        }
    }
    if only.is_empty() {
        only = WORLDS.iter().map(|w| (*w).to_owned()).collect();
    }
    let out = root.join("target/parity-farms");
    let p = crate::parity_worlds::prepare_all(root, &only, Some(ticks), &out)?;
    if p.prepared == 0 {
        return Err("no world could be prepared".to_owned());
    }
    let mut variants = Vec::new();
    let mut add = |name: String, toml: String| -> Result<()> {
        let file = out.join(format!("{name}.toml"));
        std::fs::write(&file, toml).map_err(|e| format!("{}: {e}", file.display()))?;
        variants.push(format!("{name}={profile}:{}", file.display()));
        Ok(())
    };
    add(profile.clone(), config.clone())?;
    if overload {
        add(format!("{profile}-overload"), format!("{config}{OVERLOAD}"))?;
    }
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()));
    cmd.current_dir(root)
        .args([
            "run",
            "-q",
            "--profile",
            "release-fast",
            "-p",
            "hybrid-test",
            "--bin",
            "parity_farms",
            "--",
        ])
        .arg("--java")
        .arg(java_tool("java"))
        .arg("--agent")
        .arg(&p.agent)
        .arg("--classpath")
        .arg(&p.classpath)
        .arg("--work-dir")
        .arg(&p.work_dir)
        .arg("--out")
        .arg(&out)
        .arg("--dir")
        .arg(&p.scenarios)
        .args(&pass);
    for v in &variants {
        cmd.arg("--variant").arg(v);
    }
    let result = run(&mut cmd);
    let summary = out.join("summary.md");
    let mut text = std::fs::read_to_string(&summary).unwrap_or_default();
    text.push_str(&p.corpus);
    std::fs::write(&summary, text).map_err(|e| format!("{}: {e}", summary.display()))?;
    println!("parity farms: {}", summary.display());
    result?;
    if p.prepared == p.total {
        Ok(())
    } else {
        Err("not every world could be prepared".to_owned())
    }
}
