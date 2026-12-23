//! `cargo xtask config-docs`: the configuration reference `docs/configuration.md`, generated
//! from the typed configuration schema of `hybrid-config` (every `server.properties` key and
//! every `hybrid.toml` rule with its values in each profile), so it never goes stale.
//! `cargo xtask egg` writes it as well and `egg --check` (and its test) checks it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use hybrid_config::{
    Kind, Profile, PropertyKind, RuleSet, ServerProperties, ServerRules, ValueType, WorldRules,
    env_name,
};

use crate::Result;

/// The reference, relative to the repository root.
pub const DOC_PATH: &str = "docs/configuration.md";

/// `cargo xtask config-docs [--check]`.
pub fn run(root: &Path, args: &[&str]) -> Result<()> {
    match args {
        [] => {
            crate::write(&root.join(DOC_PATH), &render())?;
            println!("wrote {DOC_PATH}");
            Ok(())
        }
        ["--check"] => check(root),
        _ => Err(crate::USAGE.to_owned()),
    }
}

/// Fails if the committed reference differs from the generated one.
pub fn check(root: &Path) -> Result<()> {
    let committed = crate::read(&root.join(DOC_PATH)).unwrap_or_default();
    if committed != render() {
        return Err(format!(
            "{DOC_PATH} is out of date with the configuration schema; run `cargo xtask config-docs`"
        ));
    }
    Ok(())
}

/// The section on `multiversion-blocks.toml`, after the extra worlds.
const STAND_IN_BLOCKS: &str = "\n\
         ### Stand-in blocks for older clients\n\n\
         Clients of an older version (`[multiversion]`) see each block their version lacks as \
         a similar block it has. The optional `multiversion-blocks.toml` next to \
         `hybrid.toml` changes that choice for single blocks; every other block keeps its \
         built-in stand-in. The server never creates or rewrites the file: blocks of a new \
         Minecraft version get their stand-ins from the built-in list with the Hybrid \
         update. It is read at the start and by `/hybrid reload config` (players see a \
         change when they join again); [`/hybrid multiversion blocks [<version>]`](commands.md) \
         shows what applies.\n\n\
         ```toml\n\
         [blocks]\n\
         # Every older version that lacks the block (`minecraft:` may be left out).\n\
         \"minecraft:snow_bricks\" = \"minecraft:snow_block\"\n\
         # Property names that differ: <property of the block> = \"<property of the stand-in>\".\n\
         \"minecraft:icicle\" = { block = \"minecraft:amethyst_cluster\", properties = { vertical_direction = \"facing\" } }\n\n\
         # Only clients of one version (any of its release names); wins over [blocks] there.\n\
         [versions.\"1.21.4\".blocks]\n\
         \"minecraft:icicle\" = \"minecraft:pointed_dripstone\"\n\
         ```\n\n\
         Each state of the block shows as the stand-in with the same values of the properties \
         it shares by name (or by the mapped name); other properties take the stand-in's \
         default. An entry is skipped with one warning in the log and in the answer of the \
         reload when the server does not know a block (also one a newer Minecraft version \
         removed), a mapped property does not exist, the version has the block, or the version \
         lacks the stand-in too (its clients keep the built-in one). Items keep their built-in \
         stand-ins.\n";

/// The section on `multiversion-resource-packs.toml`, after the stand-in blocks.
const VERSION_PACKS: &str = "\n\
         ### Resource packs per Minecraft version\n\n\
         By default every player gets the same resource pack: `resource-pack` in \
         `server.properties`. If that pack does not work in some Minecraft versions, you can \
         give those versions their own pack, or none.\n\n\
         **Do you need this?** Often one pack is enough: from Minecraft 1.20.2 on, a pack can \
         contain [overlays](https://minecraft.wiki/w/Pack.mcmeta), folders that only some \
         versions use. Use this file when one pack cannot cover all your players, for example \
         for 1.20 and 1.20.1.\n\n\
         1. Create the file `multiversion-resource-packs.toml` next to `hybrid.toml`.\n\
         2. Add an entry for each version that needs something else than the normal pack. \
         Write the version in quotes:\n\n\
         ```toml\n\
         # Players on 1.21.4 get this pack.\n\
         [\"1.21.4\"]\n\
         url = \"https://example.com/pack-1.21.4.zip\"\n\
         sha1 = \"0123456789abcdef0123456789abcdef01234567\"\n\n\
         # Players on 1.20.1 get no pack.\n\
         [\"1.20.1\"]\n\
         send = false\n\
         ```\n\n\
         3. Run `/hybrid reload config` or restart the server. Players get the new pack when \
         they join again.\n\n\
         | Key | Description |\n\
         |---|---|\n\
         | `url` | Where players download the pack (`https://` or `http://`). |\n\
         | `sha1` | The SHA-1 of the zip file, 40 characters (`sha1sum pack.zip`). Optional, but \
         without it players keep an old copy when you change the file under the same URL. |\n\
         | `send` | `false`: these players get no pack and can join even with \
         `require-resource-pack=true`. |\n\n\
         - Versions without an entry get the normal pack from `server.properties`.\n\
         - `require-resource-pack` and `resource-pack-prompt` count for the packs of this file \
         too.\n\
         - Some releases look the same to the server, such as 1.21 and 1.21.1. One entry covers \
         both.\n\
         - An entry with a mistake is skipped, and its players get the normal pack. The log and \
         the answer of the reload name the entry and the mistake.\n\
         - It also works behind the [Hybrid proxy](proxy.md) (update the proxy too) and \
         behind other proxies. Only if another proxy translates older versions itself, the \
         server sees every player on the proxy's version.\n\
         - Packs that plugins send are not changed, and neither are Bedrock players. Hybrid \
         does not convert packs between versions.\n";

/// The reference as Markdown.
pub fn render() -> String {
    let mut out = String::from(
        "# Configuration reference\n\n\
         <!-- Generated by `cargo xtask config-docs` from crates/hybrid-config. Do not edit. -->\n\n\
         Hybrid reads two files from the server directory, both created with every key on \
         the first start:\n\n\
         - [`server.properties`](#serverproperties): Vanilla's keys with Vanilla's meaning and \
         defaults. Unknown keys are kept.\n\
         - [`hybrid.toml`](#hybridtoml): everything Hybrid-specific: the `profile` and \
         the rules below. Every rule is written commented out with its documentation; \
         uncomment a key to override the profile. Started in the folder of a Paper, Spigot or \
         Bukkit server, the first start writes that server's settings into it instead (see \
         [Moving from Paper or Spigot](migration.md)).\n\n\
         Every key of `hybrid.toml` can also be viewed and changed while the server runs \
         with [`/hybrid config`](commands.md) (`get`, `set`, `reset`, `search`, with tab \
         completion): it writes the file with its comments kept and applies the change at \
         once, or after a restart for the keys marked in the *Restart* column.\n\n\
         Every key of both files can also be set with an environment variable for one run \
         (it is not written to the files): `HYBRID_` plus the key in upper case, `-` \
         becomes `_` and `.` becomes `__`, e.g. `HYBRID_MAX_PLAYERS=50` or \
         `HYBRID_PERFORMANCE__TICK__PARALLEL_DIMENSIONS=false`. A variable wins over the \
         file, the file over the profile. Empty variables are ignored, and so is `default` for \
         `HYBRID_PROFILE` and for keys with a fixed set of values: that is how the variables \
         of hosting panels (the Pterodactyl eggs) let the files decide. Every start logs each \
         key where a variable replaces a different value of a file (a warning when the \
         variable only holds the default, as a panel may have filled in), and a change that \
         an in-game command saves to `server.properties` (`/whitelist on`) warns when a \
         variable will replace it again on the next start: clear the variable to let the file \
         decide. With Bedrock on the Java port (`bedrock.port` = `server-port`, the eggs' \
         default) Bedrock uses UDP there and the Java listener hands the Bedrock handshake \
         (HTTP over TCP) on. `HYBRID_EULA=true` accepts the \
         [Minecraft EULA](https://aka.ms/MinecraftEULA). `HYBRID_LOG` sets the log level \
         (`error` to `trace`, default `info`). The console shows colours (time and thread dim, \
         WARN yellow, ERROR red, the start, plugins, logins and the stop marked like the \
         commands, `§` colour codes of chat, plugin messages and command output, and the ANSI \
         colours plugins print themselves) on a terminal and in Pterodactyl's console, \
         otherwise plain text; `logs/latest.log` is always plain. Other control characters in \
         messages show as escapes (`\\u{1b}[2K`) instead of acting on the terminal; the \
         carriage returns of Windows line ends are left out. \
         `HYBRID_COLOR=always` or `never` overrides that, `NO_COLOR` or `TERM=dumb` turns \
         colours off, `FORCE_COLOR` or `CLICOLOR_FORCE` on (a panel that reads a pipe).\n\n\
         ## Profiles\n\n\
         `profile` in `hybrid.toml` presets every rule; single keys override it. The \
         default is `balanced`; set `profile = \"vanilla\"` for the most exact Vanilla behaviour. \
         A `hybrid.toml` without `profile` (written before a non-Vanilla default existed) \
         gets `profile = \"vanilla\"` written into it once, so the server keeps its behaviour. \
         Retired profile names are rewritten once on start: `paper` to `balanced` (renamed, \
         same values), `technical` to `vanilla` (it had Vanilla's values); \
         `HYBRID_PROFILE` still accepts them with a warning.\n\n\
         | Profile | What |\n|---|---|\n",
    );
    for profile in Profile::ALL {
        let what = match profile {
            Profile::Vanilla => {
                "Vanilla behaviour, tick for tick: the most exact Vanilla behaviour. Deviates only \
                 to close security holes."
            }
            Profile::Balanced => {
                "The default: faster than Vanilla without changing anything players notice. \
                 Redstone, farms and plugins keep working; known exploits (TNT, rail and carpet \
                 duplication, ...) are off."
            }
            Profile::Spigot => "Spigot's defaults, including Spigot's world folder layout.",
            Profile::Performance => {
                "`balanced` plus Hybrid's strongest optimisations that change Vanilla behaviour \
                 only a little (activation range, merge radii, spawn intervals and despawn \
                 tuning, overload protection, only the chunks of the \
                 client's view circle loaded fully: farms and redstone in the corners of the \
                 simulation distance stop while the player is away). The simulation distance \
                 stays Vanilla's, also under overload; who lowers it \
                 (`performance.distances.simulation-distance`, \
                 `performance.overload.min-simulation-distance`) stops farms, redstone and chunk \
                 loaders outside it. Rules it does not set take the `balanced` value."
            }
            Profile::Crowd => {
                "`performance` plus crowd mode (`performance.crowd`) for thousands of players in \
                 one place: far players move less smoothly, each player sees only the nearest \
                 players, the locator bar updates less often."
            }
        };
        let _ = writeln!(out, "| `{}` | {what} |", profile.name());
    }
    out.push_str(
        "\n## server.properties\n\n\
         | Key | Default | Values | Description |\n|---|---|---|---|\n",
    );
    let mut defaults = BTreeMap::new();
    ServerProperties::default().write_to_map(&mut defaults);
    for info in ServerProperties::INFO {
        let values = match info.kind {
            PropertyKind::Bool => "`true`, `false`".to_owned(),
            PropertyKind::Integer => match info.range {
                Some((min, max)) => format!("integer, {min} to {max}"),
                None => "integer".to_owned(),
            },
            PropertyKind::Text => "text".to_owned(),
            PropertyKind::Enum(names) => names
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", "),
        };
        let default = defaults.get(info.key).map_or("", String::as_str);
        let default = if default.is_empty() {
            "(empty)".to_owned()
        } else {
            format!("`{default}`")
        };
        let _ = writeln!(
            out,
            "| `{}` | {default} | {values} | {} |",
            info.key,
            cell(info.doc)
        );
    }
    out.push_str(
        "\n## hybrid.toml\n\n\
         Columns: the rule's value in each profile; *Restart*: a change takes effect after a \
         restart (all other rules are reloaded while the server runs). *Kind* says what a \
         rule is about: `security` (closes a security hole, always on, only its limits are \
         tunable), `exploit` (a Vanilla mechanic commonly called an exploit; Vanilla behaviour \
         by default), `fix` (a Vanilla bug fix), `gameplay`, `performance` (changes observable \
         behaviour for speed), `limit` (a limit Vanilla lacks that normal play does not reach) \
         and `setting` (no effect on game behaviour).\n\n\
         ### Server rules\n\n\
         These apply to the whole server.\n",
    );
    rules::<ServerRules>(&mut out);
    out.push_str(
        "\n### World rules\n\n\
         These can also be set per dimension in a section with the same keys, e.g.\n\n\
         ```toml\n[worlds.\"minecraft:the_nether\".performance.distances]\nview-distance = 8\n```\n",
    );
    rules::<WorldRules>(&mut out);
    out.push_str(
        "\n### Extra worlds\n\n\
         Worlds besides `level-name`, each with its own folder, `level.dat`, seed and generator \
         (see [Worlds](worlds.md#extra-worlds)), are loaded at startup from one section each. \
         Their rules come from `[worlds.\"minecraft:<name>\"]`.\n\n\
         ```toml\n[extra-worlds.lobby]\nenvironment = \"normal\"\ngenerator = \"flat\"\n\
         seed = \"\"\ngenerate-structures = true\n```\n\n\
         | Key | Default | Values | Description |\n|---|---|---|---|\n\
         | `environment` | `normal` | `normal`, `nether`, `the_end` | Its dimension type. |\n\
         | `generator` | `normal` | `normal`, `flat`, `void`, `amplified`, `large_biomes`, a dimension key, `plugin:<name>[:<id>]`, `bukkit:<Plugin>[:<id>]` | The terrain of a new world; a dimension key takes that dimension's generator, a plugin generator is stored in the world like `generation.generator`. |\n\
         | `seed` | (empty) | text | The seed of a new world, like `level-seed`; empty for a random one. |\n\
         | `generate-structures` | `true` | `true`, `false` | Whether a new world gets structures. |\n",
    );
    out.push_str(STAND_IN_BLOCKS);
    out.push_str(VERSION_PACKS);
    out
}

/// One table per rule group.
fn rules<R: RuleSet>(out: &mut String) {
    let values: Vec<R> = Profile::ALL.into_iter().map(R::for_profile).collect();
    let mut group = "";
    for info in R::RULES {
        if info.group != group {
            group = info.group;
            let _ = write!(out, "\n#### `[{group}]`\n\n| Key | Kind | Restart |");
            for profile in Profile::ALL {
                let _ = write!(out, " `{profile}` |");
            }
            out.push_str(" Description |\n|---|---|---|");
            for _ in Profile::ALL {
                out.push_str("---|");
            }
            out.push_str("---|\n");
        }
        let kind = match info.kind {
            Kind::Security => "security",
            Kind::Exploit => "exploit",
            Kind::Fix => "fix",
            Kind::Gameplay => "gameplay",
            Kind::Performance => "performance",
            Kind::Limit => "limit",
            Kind::Setting => "setting",
        };
        let restart = if info.restart { "yes" } else { "" };
        let _ = write!(out, "| `{}` | {kind} | {restart} |", info.name);
        for rules in &values {
            let value = rules
                .get(info.key)
                .map(|v| format!("`{v}`"))
                .unwrap_or_default();
            let _ = write!(out, " {} |", value.replace('|', "\\|"));
        }
        let mut description = cell(info.doc);
        let ty = match info.value.ty {
            ValueType::Bool | ValueType::Text => "",
            ValueType::Integer => "Integer",
            ValueType::Number => "Number",
        };
        if !info.value.choices.is_empty() {
            let choices = info
                .value
                .choices
                .iter()
                .map(|c| format!("`\"{c}\"`"))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = write!(description, " Values: {choices}.");
        } else if let Some((min, max)) = info.range {
            let _ = write!(description, " {ty} from {min} to {max}.");
        }
        if let Some(keyword) = info.value.keyword {
            let _ = write!(description, " Also accepts `\"{keyword}\"`.");
        }
        let _ = writeln!(
            out,
            " {} Environment: `{}`. |",
            description.trim(),
            env_name(info.key)
        );
    }
}

/// A doc comment as one table cell.
fn cell(doc: &str) -> String {
    doc.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
}
