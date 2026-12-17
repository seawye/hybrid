//! The proxy settings of a Bukkit, Spigot or Paper server: Paper's Velocity forwarding,
//! Spigot's `BungeeCord` forwarding and the tokens of the `BungeeGuard` plugin.

use super::{BUNGEEGUARD, Migrator, PAPER_GLOBAL, SPIGOT_YML, Scope, Yaml};

impl Migrator {
    /// `proxies.velocity` of `paper-global.yml`: the secret of modern forwarding.
    pub(super) fn velocity(&mut self, yml: &Yaml) {
        let enabled = yml.at(&["proxies", "velocity", "enabled"]);
        let secret = yml
            .at(&["proxies", "velocity", "secret"])
            .and_then(Yaml::text);
        if enabled.is_none() {
            return;
        }
        self.mark(PAPER_GLOBAL, "proxies.velocity.enabled");
        self.mark(PAPER_GLOBAL, "proxies.velocity.secret");
        if enabled.and_then(Yaml::bool) != Some(true) {
            return;
        }
        match secret {
            Some(secret) if !secret.is_empty() => {
                let value = toml::Value::String(secret.to_owned());
                let source = format!("{PAPER_GLOBAL} proxies.velocity.secret (forwarding enabled)");
                self.set(&Scope::Global, &["proxy.velocity-secret"], &value, &source);
            }
            _ => self.problems.push(format!(
                "{PAPER_GLOBAL}: proxies.velocity is enabled without a secret: not migrated"
            )),
        }
    }

    /// `settings.bungeecord` of `spigot.yml`, with the accepted tokens of the `BungeeGuard`
    /// plugin's `config.yml` (`guard`) if there is one.
    pub(super) fn bungeecord(&mut self, spigot: &Yaml, guard: Option<&Yaml>) {
        let Some(on) = spigot.at(&["settings", "bungeecord"]).and_then(Yaml::bool) else {
            return;
        };
        self.mark(SPIGOT_YML, "settings.bungeecord");
        if !on {
            return;
        }
        let source = format!("{SPIGOT_YML} settings.bungeecord: true");
        self.set(
            &Scope::Global,
            &["proxy.bungeecord"],
            &toml::Value::Boolean(true),
            &source,
        );
        let Some(Yaml::List(tokens)) = guard.and_then(|g| g.at(&["allowed-tokens"])) else {
            return;
        };
        let tokens: Vec<toml::Value> = tokens
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .map(|t| toml::Value::String(t.to_owned()))
            .collect();
        if !tokens.is_empty() {
            let source = format!("{BUNGEEGUARD} allowed-tokens");
            self.set(
                &Scope::Global,
                &["proxy.bungeeguard-tokens"],
                &toml::Value::Array(tokens),
                &source,
            );
        }
    }
}
