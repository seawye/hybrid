//! `cargo xtask bench pins [<minecraft version>]`: pins the benchmark's Paper reference to the
//! newest build of the pinned Minecraft version.

use crate::Result;
use std::path::Path;

const REFERENCES: &str = "scripts/bench/references.env";

/// Paper's build API (fill).
const FILL: &str = "https://fill.papermc.io/v3/projects/paper/versions";

/// The newest Paper build of a Minecraft version: (build, channel, sha256).
fn newest_build(version: &str) -> Result<(u64, String, String)> {
    let builds = hybrid_datagen::fetch::http_json(&format!("{FILL}/{version}/builds"))
        .map_err(|e| format!("PaperMC has no build of {version} yet ({e})"))?;
    let newest = builds
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["id"].is_u64())
        .max_by_key(|b| b["id"].as_u64())
        .ok_or_else(|| format!("PaperMC has no build of {version} yet"))?;
    let build = newest["id"].as_u64().unwrap_or_default();
    let download = &newest["downloads"]["server:default"];
    let name = download["name"].as_str().unwrap_or_default();
    let sha256 = download["checksums"]["sha256"].as_str().unwrap_or_default();
    // The scripts rebuild the URL from version, build and hash.
    let expected_url = format!("https://fill-data.papermc.io/v1/objects/{sha256}/{name}");
    if name != format!("paper-{version}-{build}.jar")
        || sha256.len() != 64
        || !sha256.chars().all(|c| c.is_ascii_hexdigit())
        || download["url"].as_str() != Some(expected_url.as_str())
    {
        return Err(format!(
            "Paper build {build} of {version}: unexpected download {download}"
        ));
    }
    let channel = newest["channel"]
        .as_str()
        .unwrap_or("unknown")
        .to_ascii_lowercase();
    Ok((build, channel, sha256.to_owned()))
}

/// Replaces the value of `key=` lines (whole lines only); the text is unchanged without one.
fn set(text: &str, key: &str, value: &str) -> String {
    let prefix = format!("{key}=");
    let mut out: String = text
        .lines()
        .map(|l| {
            if l.starts_with(&prefix) {
                format!("{prefix}{value}\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    if !text.ends_with('\n') {
        out.pop();
    }
    out
}

/// Pins the newest Paper build of `version` (default: the pinned Minecraft version) in the
/// benchmark references under `root`; returns what it pinned.
pub fn pin_paper(root: &Path, version: Option<&str>) -> Result<String> {
    let version = if let Some(v) = version {
        v.to_owned()
    } else {
        let path = root.join("data/vanilla/version.toml");
        let table: toml::Table = crate::read(&path)?
            .parse()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        table
            .get("id")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| format!("{}: no `id`", path.display()))?
            .to_owned()
    };
    let (build, channel, sha256) = newest_build(&version)?;
    let path = root.join(REFERENCES);
    let text = crate::read(&path)?;
    let mut out = set(&text, "PAPER_VERSION", &version);
    out = set(&out, "PAPER_BUILD", &build.to_string());
    out = set(&out, "PAPER_CHANNEL", &channel);
    out = set(&out, "PAPER_SHA256", &sha256);
    if out != text {
        crate::write(&path, &out)?;
    }
    Ok(format!("Paper {version} build {build} ({channel})"))
}

/// `cargo xtask bench pins [<minecraft version>]`.
pub(super) fn pins(root: &Path, args: &[&str]) -> Result<()> {
    let version = match args {
        [] => None,
        [v] if !v.starts_with('-') => Some(*v),
        _ => return Err(crate::USAGE.to_owned()),
    };
    let pinned = pin_paper(root, version)?;
    println!("pinned {pinned} in {REFERENCES}. Update the benchmark servers before the next run.");
    Ok(())
}
