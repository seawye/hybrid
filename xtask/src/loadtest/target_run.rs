//! The per-target steps of `cargo xtask loadtest`.

use std::path::Path;

use serde_json::{Value, json};

use super::{
    Options, PLAYERS, PLUGINS, RULES_DROPIN, Session, StagedPlugin, Target, bench_cmd, clear_rules,
    deploy_or_restart, folia_threads, install_plugins, ramp, ssh,
};
use crate::Result;

/// Prepares `target` once its limits are set and ramps the bots up through the steps.
pub(super) fn prepare_and_ramp(
    host: &str,
    target: Target,
    o: &Options,
    limits: &Result<Value>,
    plugins: &[StagedPlugin],
    with_plugins: bool,
    bin_dir: &Path,
) -> Result<Vec<Value>> {
    limits
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|_| {
            if target == Target::Hybrid && o.fresh_players {
                ssh(
                    host,
                    &format!("systemctl stop {} && rm -rf {PLAYERS}", target.unit()),
                )
            } else {
                Ok(())
            }
        })
        .and_then(|()| {
            if with_plugins {
                install_plugins(host, plugins)?;
                o.bukkit.install(host)
            } else {
                Ok(())
            }
        })
        .and_then(|()| {
            if target == Target::Folia {
                bench_cmd(host, &["folia-threads", &folia_threads(limits).to_string()]).map(drop)
            } else {
                Ok(())
            }
        })
        .and_then(|()| deploy_or_restart(target, o, host, bin_dir))
        .and_then(|()| Session::open(host, target, o, &[]))
        .and_then(|mut session| {
            let steps = ramp(o, &mut session);
            session.close();
            steps
        })
}

/// Stops `target` and removes what the run put on the host.
pub(super) fn stop_target(
    host: &str,
    target: Target,
    o: &Options,
    plugins: &[StagedPlugin],
    with_plugins: bool,
) {
    // The instance is offline mode: never leave it running.
    let stop = match target {
        Target::Hybrid => format!("systemctl disable --now {}", target.unit()),
        _ => format!("systemctl stop {}", target.unit()),
    };
    if let Err(e) = ssh(host, &stop) {
        eprintln!("warning: cannot stop {}: {e}", target.unit());
    }
    if with_plugins {
        let names: Vec<&str> = plugins.iter().map(|p| p.name.as_str()).collect();
        if let Err(e) = ssh(
            host,
            &format!("cd {PLUGINS} && rm -rf -- {}", names.join(" ")),
        ) {
            eprintln!("warning: cannot remove the plugins from {PLUGINS}: {e}");
        }
        o.bukkit.remove(host);
    }
    // Always written for Hybrid (at least the profile): a drop-in left behind would
    // override the rule profile of every later start of the instance, `xtask bench` too.
    if target == Target::Hybrid
        && let Err(e) = clear_rules(host)
    {
        eprintln!("warning: cannot remove {RULES_DROPIN}: {e}");
    }
}

/// Records the run's settings beyond the common ones; true when rules were set.
pub(super) fn run_settings(
    run: &mut Value,
    o: &Options,
    target: Target,
    limits: &Result<Value>,
    plugins: &[StagedPlugin],
    with_plugins: bool,
) -> bool {
    // A previous scenario can leave both terrain and saved bot positions behind.
    run["settings"]["start_state"] = json!(if o.fresh_world {
        "fresh_world"
    } else if target == Target::Hybrid && o.fresh_players {
        "fresh_players"
    } else {
        "reuse"
    });
    run["settings"]["settle_s"] = json!(o.settle.as_secs_f64());
    if o.movements.iter().any(|m| m != "random") {
        run["settings"]["movement"] = json!(o.movements);
    }
    if target == Target::Folia {
        run["settings"]["folia_tick_threads"] = json!(folia_threads(limits));
    }
    if with_plugins {
        run["settings"]["plugins"] = plugins.iter().map(|p| p.info.clone()).collect();
        if !o.bukkit.is_empty() {
            run["settings"]["bukkit"] = o.bukkit.info();
        }
    }
    if let (Target::Hybrid, Some(binary)) = (target, &o.binary) {
        run["settings"]["binary"] = json!(binary.display().to_string());
    }
    // Runs with rules set are experiments: they neither gate nor become a baseline.
    let with_rules = target == Target::Hybrid && !o.rules.is_empty();
    if with_rules {
        run["settings"]["rules"] = json!(
            o.rules
                .iter()
                .map(|(key, value)| format!("{key}={value}"))
                .collect::<Vec<_>>()
        );
    }
    with_rules
}
