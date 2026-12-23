//! `plugins.required` at the door: while a required plugin is not running only operators can
//! join, and while one is being reloaded joining players wait for it. The plugin host knows the
//! state ([`hybrid_plugin_host::PluginHost::review_required`]); no plugin can overrule it.

use hybrid_plugin_host::Admission;
use hybrid_protocol::text::Component;

use super::Server;

/// What a refused player reads. It does not name the plugin: that is for the console.
const REFUSAL: &str = "Only operators can join right now, because a plugin this server needs is \
                       not running. Please try again later.";

/// Ticks between two looks at the required plugins while nobody joins, for the console.
const REVIEW_TICKS: u64 = 20;

impl Server {
    /// Whether the players who are joining wait this tick: a required plugin is being
    /// reloaded. Tells the console about required plugins that failed or run again.
    pub(super) fn holds_joins(&self) -> bool {
        let plugins = &self.global.plugin.plugins;
        plugins.has_required()
            && (self.plugin_reload.is_some() || self.tick_count.is_multiple_of(REVIEW_TICKS))
            && plugins.review_required() == Admission::Wait
    }

    /// Why the player may not join for a required plugin that is not running; `None` for
    /// operators and while all of them run.
    pub(super) fn required_refusal(&self, uuid: u128, test_bot: bool) -> Option<Component> {
        let plugins = &self.global.plugin.plugins;
        (plugins.has_required()
            && !test_bot
            && self.global.roster.access.op_level(uuid).is_none()
            && plugins.review_required() == Admission::Operators)
            .then(|| Component::text(REFUSAL))
    }

    /// The first look, once the plugins are enabled.
    pub(super) fn review_required_at_start(&self) {
        let plugins = &self.global.plugin.plugins;
        if !plugins.has_required() {
            return;
        }
        let proxy = &self.config.server.proxy;
        if !self.config.properties.online_mode
            && proxy.velocity_secret.is_empty()
            && !proxy.bungeecord
        {
            log::warn!(
                "plugins.required is set, but online-mode is off: anyone can join under an \
                 operator's name, also while a required plugin is not running"
            );
        }
        plugins.review_required();
    }
}
