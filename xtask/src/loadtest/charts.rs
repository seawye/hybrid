//! Markdown and SVG reports of load test runs.

use super::{movement, show};
use serde_json::Value;
use std::fmt::Write as _;

pub(super) fn markdown(runs: &[Value]) -> String {
    let mut s = String::new();
    let first = &runs[0];
    let _ = write!(
        s,
        "# Load test {}\n\nCommit `{}`{}; hold {} s per step, {} joins/s, view distance {}, chat {}.\n\
         Server: test server ({}), alone, limits {}; bots: development container.\n",
        first["date"].as_str().unwrap_or("?"),
        first["commit"].as_str().unwrap_or("?"),
        if first["dirty"].as_bool() == Some(true) {
            " (with local changes)"
        } else {
            ""
        },
        first["settings"]["hold_s"],
        first["settings"]["join_rate"],
        first["settings"]["view_distance"],
        match first["settings"]["chat_interval_s"].as_f64() {
            Some(c) if c > 0.0 => format!("every {c} s per bot"),
            _ => "off".to_owned(),
        },
        first["hardware"]["baseline"]
            .as_str()
            .unwrap_or("hardware not recorded"),
        first["limits"]["profile"]
            .as_str()
            .unwrap_or("not recorded"),
    );
    for run in runs {
        let _ = write!(
            s,
            "\n## {} ({}, run {})\n\nMSPT source: {}. Most players with p95 MSPT under 50 ms: {}.\n\n\
             | Players | MSPT p50 | p95 | p99 | max | RSS MiB | RSS/player KiB | CPU % | Net out MB/s | Net in MB/s | Join p50/p95 ms | RTT p50/p95 ms | In KB/s per bot | Failed / dropped |\n\
             |---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n",
            run["server"].as_str().unwrap_or("?"),
            run["profile"].as_str().unwrap_or("?"),
            run["date"].as_str().unwrap_or("?"),
            run["steps"][0]["mspt"]["source"].as_str().unwrap_or("-"),
            run["max_players_under_50ms"],
        );
        if run["load"]["unreliable"] == true {
            let _ = write!(
                s,
                "**Unreliable:** the host was overloaded during this run (load {} per CPU).\n\n",
                run["load"]["host_load_per_cpu"]
            );
        }
        for st in run["steps"].as_array().into_iter().flatten() {
            let _ = writeln!(
                s,
                "| {} / {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} / {} | {} / {} | {} | {} / {} |",
                st["players"],
                st["target"],
                show(&st["mspt"]["p50"]),
                show(&st["mspt"]["p95"]),
                show(&st["mspt"]["p99"]),
                show(&st["mspt"]["max"]),
                show(&st["server"]["rss_mib"]),
                show(&st["server"]["rss_per_player_kib"]),
                show(&st["server"]["cpu_percent"]),
                show(&st["server"]["net_tx_mbps"]),
                show(&st["server"]["net_rx_mbps"]),
                show(&st["bots"]["join_ms_p50"]),
                show(&st["bots"]["join_ms_p95"]),
                show(&st["bots"]["rtt_ms_p50"]),
                show(&st["bots"]["rtt_ms_p95"]),
                show(&st["bots"]["in_kbps_per_bot"]),
                st["bots"]["failed"],
                st["bots"]["disconnected"],
            );
        }
        s.push_str(
            "\nChunk loading (chunks: received by the bots; disk: the server process's storage \
             I/O; read calls include socket reads):\n\n\
             | Players | Movement | Chunks/s | Chunks/s per bot | Forgotten/s | Teleports | \
             Disk read MB/s | Disk read KB/s per player | Read calls/s per player | \
             Disk write MB/s | RSS/player KiB |\n\
             |---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n",
        );
        for st in run["steps"].as_array().into_iter().flatten() {
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                st["players"],
                movement(st),
                show(&st["bots"]["chunks_per_s"]),
                show(&st["bots"]["chunks_per_s_per_bot"]),
                show(&st["bots"]["chunks_forgotten_per_s"]),
                show(&st["bots"]["teleports"]),
                show(&st["server"]["disk_read_mbps"]),
                show(&st["server"]["disk_read_kbps_per_player"]),
                show(&st["server"]["read_syscalls_per_s_per_player"]),
                show(&st["server"]["disk_write_mbps"]),
                show(&st["server"]["rss_per_player_kib"]),
            );
        }
        let errors: Vec<String> = run["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|st| st["errors"].as_object().cloned().unwrap_or_default())
            .map(|(k, v)| format!("{v} × {k}"))
            .collect();
        if !errors.is_empty() {
            let _ = write!(s, "\nBot errors: {}\n", errors.join("; "));
        }
    }
    s
}

/// Small multiples over the player count (log scale): MSPT p95, RSS and outgoing traffic,
/// one line per server.
pub(super) fn svg(runs: &[Value]) -> String {
    const SERIES: [(&str, &str); 2] = [("hybrid", "#2a78d6"), ("paper", "#eb6834")];
    const PANELS: [(&str, [&str; 2], &str); 3] = [
        ("MSPT p95 (ms)", ["mspt", "p95"], "ms"),
        ("RSS (MiB)", ["server", "rss_mib"], "MiB"),
        ("Network out (MB/s)", ["server", "net_tx_mbps"], "MB/s"),
    ];
    let (pw, ph, left, top, gap) = (300.0, 220.0, 56.0, 84.0, 40.0);
    let width = left + 3.0 * pw + 2.0 * gap + 24.0;
    let height = top + ph + 72.0;
    let points = |run: &Value, path: [&str; 2]| -> Vec<(f64, f64)> {
        run["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| Some((s["players"].as_f64()?, s[path[0]][path[1]].as_f64()?)))
            .filter(|(p, _)| *p > 0.0)
            .collect()
    };
    let all: Vec<f64> = runs
        .iter()
        .flat_map(|r| points(r, ["mspt", "p95"]))
        .map(|p| p.0)
        .collect();
    let xmin = all
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min)
        .clamp(1.0, 50.0);
    let xmax = all.iter().copied().fold(0.0, f64::max).max(xmin * 10.0);
    let (lx0, lx1) = (xmin.log10(), xmax.log10());

    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
         viewBox=\"0 0 {width} {height}\" font-family=\"system-ui, sans-serif\" font-size=\"12\">\n\
         <rect width=\"100%\" height=\"100%\" fill=\"#fcfcfb\"/>\n\
         <text x=\"{left}\" y=\"22\" font-size=\"15\" font-weight=\"600\" fill=\"#0b0b0b\">\
         Hybrid load test: server cost by player count</text>\n"
    );
    // Legend.
    let mut lx = left;
    for (name, color) in SERIES {
        if runs.iter().any(|r| r["server"] == name) {
            let _ = writeln!(
                s,
                "<rect x=\"{lx}\" y=\"34\" width=\"14\" height=\"3\" rx=\"1.5\" fill=\"{color}\"/>\
                 <text x=\"{}\" y=\"40\" fill=\"#52514e\">{name}</text>",
                lx + 20.0
            );
            lx += 100.0;
        }
    }
    for (i, (title, path, unit)) in PANELS.iter().enumerate() {
        let x0 = left + i as f64 * (pw + gap);
        let ymax = runs
            .iter()
            .flat_map(|r| points(r, *path))
            .map(|p| p.1)
            .fold(0.0, f64::max);
        let ymax = nice_ceiling(ymax);
        let px = |p: f64| x0 + (p.log10() - lx0) / (lx1 - lx0) * pw;
        let py = |v: f64| top + ph - v / ymax * ph;
        let _ = writeln!(
            s,
            "<text x=\"{x0}\" y=\"{}\" font-weight=\"600\" fill=\"#0b0b0b\">{title}</text>",
            top - 10.0
        );
        for k in 0..=4 {
            let v = ymax * f64::from(k) / 4.0;
            let y = py(v);
            let _ = writeln!(
                s,
                "<line x1=\"{x0}\" x2=\"{}\" y1=\"{y}\" y2=\"{y}\" stroke=\"#e4e3df\" stroke-width=\"1\"/>\
                 <text x=\"{}\" y=\"{}\" text-anchor=\"end\" fill=\"#52514e\">{}</text>",
                x0 + pw,
                x0 - 6.0,
                y + 4.0,
                trim(v)
            );
        }
        for tick in [
            10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0,
        ] {
            if tick < xmin * 0.99 || tick > xmax * 1.01 {
                continue;
            }
            let _ = writeln!(
                s,
                "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"#52514e\">{}</text>",
                px(tick),
                top + ph + 18.0,
                trim(tick)
            );
        }
        let _ = writeln!(
            s,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" fill=\"#52514e\">players (log scale)</text>",
            x0 + pw / 2.0,
            top + ph + 38.0
        );
        if *unit == "ms" {
            let y = py(50.0);
            if y >= top {
                let _ = writeln!(
                    s,
                    "<line x1=\"{x0}\" x2=\"{}\" y1=\"{y}\" y2=\"{y}\" stroke=\"#52514e\" \
                     stroke-dasharray=\"4 4\"/><text x=\"{}\" y=\"{}\" text-anchor=\"end\" \
                     fill=\"#52514e\">50 ms budget</text>",
                    x0 + pw,
                    x0 + pw,
                    y - 4.0
                );
            }
        }
        for (name, color) in SERIES {
            let Some(run) = runs.iter().find(|r| r["server"] == name) else {
                continue;
            };
            let pts = points(run, *path);
            let line: Vec<String> = pts
                .iter()
                .map(|(p, v)| format!("{:.1},{:.1}", px(*p), py(*v)))
                .collect();
            let _ = writeln!(
                s,
                "<polyline points=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"2\" \
                 stroke-linejoin=\"round\"/>",
                line.join(" ")
            );
            for (p, v) in &pts {
                let _ = writeln!(
                    s,
                    "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"4\" fill=\"{color}\" stroke=\"#fcfcfb\" \
                     stroke-width=\"2\"><title>{name}: {p} players, {} {unit}</title></circle>",
                    px(*p),
                    py(*v),
                    trim(*v)
                );
            }
        }
    }
    s.push_str("</svg>\n");
    s
}

/// A round axis maximum at or above `v`.
fn nice_ceiling(v: f64) -> f64 {
    if v <= 0.0 {
        return 1.0;
    }
    let magnitude = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * magnitude)
        .find(|c| *c >= v)
        .unwrap_or(10.0 * magnitude)
}

fn trim(v: f64) -> String {
    if v >= 100.0 || v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}
