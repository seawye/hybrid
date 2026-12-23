//! Permission checks: the provider slot's answer, else the default a plugin registered, else
//! operators.

use std::sync::PoisonError;
use std::sync::atomic::Ordering;

use hybrid_abi::{self as abi, status};

use crate::api::{Error, Result};
use crate::{Inner, Location, PermissionCheck, Plugin};

/// The permission provider's answer, or the default (operators have every node).
pub(crate) fn has_permission(
    inner: &Inner,
    player: u128,
    node: &str,
    operator: bool,
    at: Option<Location>,
) -> bool {
    provider_answer(inner, player, node, at)
        .unwrap_or_else(|| default_permission(inner, node, operator))
}

/// The provider's explicit answer, else a registered default; `None` when nobody decides.
pub(crate) fn permission_answer(
    inner: &Inner,
    player: u128,
    node: &str,
    operator: bool,
    at: Option<Location>,
) -> Option<bool> {
    provider_answer(inner, player, node, at).or_else(|| registered_default(inner, node, operator))
}

/// What the permission provider answers, if it decides the node. A `hybrid.command.<sub>`
/// node it does not decide falls back to the node of the old name, `vanillite.command.<sub>`
/// (#480), so existing permission setups keep working.
pub(crate) fn provider_answer(
    inner: &Inner,
    player: u128,
    node: &str,
    at: Option<Location>,
) -> Option<bool> {
    if let Some(granted) = inner.grants.answer(player, node) {
        return Some(granted);
    }
    provider_answer_exact(inner, player, node, at).or_else(|| {
        let sub = node.strip_prefix("hybrid.command.")?;
        provider_answer_exact(inner, player, &format!("vanillite.command.{sub}"), at)
    })
}

/// What the permission provider answers for exactly `node`.
pub(crate) fn provider_answer_exact(
    inner: &Inner,
    player: u128,
    node: &str,
    at: Option<Location>,
) -> Option<bool> {
    // Copied out: no lock is held while the provider runs (another thread may wait for it).
    let (plugin, check, user) = {
        let provider = inner
            .permission
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let provider = provider.as_ref()?;
        (
            inner.plugin(provider.plugin)?,
            provider.check,
            provider.user,
        )
    };
    let mut answer = abi::commands::permission::UNDEFINED;
    // A pure query: it may nest into a call of the provider running on this thread (a command
    // its task dispatches for a player). A refused or failed check denies.
    let s = plugin.call_query("permission check", || {
        let uuid = abi::Uuid::from_u128(player);
        let node = abi::Str::new(node);
        let location = at.and_then(|at| {
            let [x, y, z] = at.pos;
            Some(abi::Location {
                world: inner.server()?.api().current_handle(at.world)?,
                pos: abi::Vec3 { x, y, z },
                yaw: at.yaw,
                pitch: at.pitch,
            })
        });
        let ptr = location
            .as_ref()
            .map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: the provider owns both functions' user data. The optional location,
        // node and output stay valid until the selected function returns.
        unsafe {
            match check {
                PermissionCheck::Plain(f) => f(user.0, uuid, node, &raw mut answer),
                PermissionCheck::Located(f) => f(user.0, uuid, node, ptr, &raw mut answer),
            }
        }
    });
    match (s, answer) {
        (status::OK, abi::commands::permission::ALLOW) => Some(true),
        (status::OK, abi::commands::permission::UNDEFINED) => None,
        _ => Some(false),
    }
}

/// Who has a node without a provider's answer: its registered default, else operators.
/// Bukkit's command permissions with the default `TRUE` (`CommandPermissions`): everyone has
/// them unless a plugin registers the node otherwise or the permission provider decides.
pub(crate) const DEFAULT_TRUE: [&str; 2] = ["bukkit.command.plugins", "bukkit.command.version"];

pub(crate) fn default_permission(inner: &Inner, node: &str, operator: bool) -> bool {
    registered_default(inner, node, operator)
        .unwrap_or_else(|| DEFAULT_TRUE.contains(&node) || operator)
}

/// Who has a registered permission node when no provider decides.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeDefault {
    /// The plugin that registered it.
    pub(crate) plugin: u32,
    /// One of [`abi::commands::permission_default`].
    pub(crate) fallback: u32,
}

/// The first parts of the nodes the server itself checks, as [`namespace`] writes them.
const SERVER_NODES: [&str; 6] = [
    "minecraft",
    "bukkit",
    "spigot",
    "paper",
    "hybrid",
    "vanillite",
];

/// A plugin's name or a node's first part without what authors write in different ways:
/// `My-Plugin`, `my_plugin` and `myplugin` are one.
fn namespace(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric() || *c == '*')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether `plugin` may decide who has `node`: a child plugin (one that runs in a sandbox) may
/// not for the server's nodes, wildcards and nodes named after another plugin.
pub(crate) fn check_node(inner: &Inner, plugin: &Plugin, node: &str) -> Result<()> {
    if plugin.parent.is_none() {
        return Ok(());
    }
    let first = namespace(node.split('.').next().unwrap_or_default());
    let denied = |whose: &str| {
        Err(Error::new(
            status::DENIED,
            format!("the permission node {node} belongs to {whose}"),
        ))
    };
    if first.is_empty() || first.contains('*') || SERVER_NODES.contains(&first.as_str()) {
        return denied("the server");
    }
    let named = |name: &str| namespace(name) == first;
    let other = inner
        .plugins
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .filter(|p| p.local != plugin.local && !p.removed.load(Ordering::Acquire))
        .any(|p| named(p.id()) || named(&p.manifest.name));
    let hosted = || {
        let hosted = inner.hosted.read().unwrap_or_else(PoisonError::into_inner);
        hosted.iter().flat_map(|(_, h)| h).any(|p| named(&p.name))
    };
    if other || hosted() {
        return denied("another plugin");
    }
    Ok(())
}

impl Inner {
    /// Forgets the defaults plugin `local` registered.
    pub(crate) fn drop_permission_defaults(&self, local: u32) {
        self.permission_defaults
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|_, d| d.plugin != local);
    }
}

/// The default a plugin registered for a node.
pub(crate) fn registered_default(inner: &Inner, node: &str, operator: bool) -> Option<bool> {
    let defaults = inner
        .permission_defaults
        .read()
        .unwrap_or_else(PoisonError::into_inner);
    match defaults.get(node)?.fallback {
        abi::commands::permission_default::TRUE => Some(true),
        abi::commands::permission_default::FALSE => Some(false),
        abi::commands::permission_default::NOT_OP => Some(!operator),
        _ => Some(operator),
    }
}

/// A permission a plugin granted or denied a player (`commands.grant`).
#[derive(Debug, Clone)]
struct Grant {
    id: u64,
    plugin: String,
    player: u128,
    node: String,
    value: bool,
    /// The server tick it runs out at; `None`: until revoked.
    until: Option<u64>,
}

/// The plugins' grants: answered before the permission provider. Without grants a check costs
/// one atomic load.
#[derive(Debug)]
pub(crate) struct Grants {
    any: std::sync::atomic::AtomicBool,
    next: std::sync::atomic::AtomicU64,
    list: crate::lockcheck::CheckedRwLock<Vec<Grant>>,
}

/// A grant that ended: the player and the node.
pub type EndedGrant = (u128, String);

impl Default for Grants {
    fn default() -> Self {
        Grants {
            any: std::sync::atomic::AtomicBool::new(false),
            next: std::sync::atomic::AtomicU64::new(1),
            list: crate::lockcheck::CheckedRwLock::new("host.grants", Vec::new()),
        }
    }
}

impl Grants {
    /// The newest grant's answer for a node of a player.
    pub(crate) fn answer(&self, player: u128, node: &str) -> Option<bool> {
        use std::sync::atomic::Ordering;
        if !self.any.load(Ordering::Acquire) {
            return None;
        }
        let list = self.list.read().unwrap_or_else(PoisonError::into_inner);
        list.iter()
            .rev()
            .find(|g| g.player == player && g.node == node)
            .map(|g| g.value)
    }

    fn changed(&self, list: &[Grant]) {
        self.any
            .store(!list.is_empty(), std::sync::atomic::Ordering::Release);
    }

    /// How many grants a plugin has.
    pub(crate) fn count(&self, plugin: &str) -> usize {
        let list = self.list.read().unwrap_or_else(PoisonError::into_inner);
        list.iter().filter(|g| g.plugin == plugin).count()
    }

    /// Adds a grant; its handle.
    pub(crate) fn add(
        &self,
        plugin: &str,
        player: u128,
        node: &str,
        value: bool,
        until: Option<u64>,
    ) -> u64 {
        let id = self.next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut list = self.list.write().unwrap_or_else(PoisonError::into_inner);
        list.push(Grant {
            id,
            plugin: plugin.to_owned(),
            player,
            node: node.to_owned(),
            value,
            until,
        });
        self.changed(&list);
        id
    }

    /// Removes the grants `keep` refuses; what they granted.
    fn remove_where(&self, mut drop: impl FnMut(&Grant) -> bool) -> Vec<EndedGrant> {
        if !self.any.load(std::sync::atomic::Ordering::Acquire) {
            return Vec::new();
        }
        let mut list = self.list.write().unwrap_or_else(PoisonError::into_inner);
        let mut ended = Vec::new();
        list.retain(|g| {
            let gone = drop(g);
            if gone {
                ended.push((g.player, g.node.clone()));
            }
            !gone
        });
        self.changed(&list);
        ended
    }

    /// Removes a plugin's grant by its handle.
    pub(crate) fn revoke(&self, plugin: &str, id: u64) -> Option<EndedGrant> {
        self.remove_where(|g| g.id == id && g.plugin == plugin)
            .into_iter()
            .next()
    }

    /// Removes the grants that run out at or before `tick`.
    pub(crate) fn expire(&self, tick: u64) -> Vec<EndedGrant> {
        self.remove_where(|g| g.until.is_some_and(|t| t <= tick))
    }

    /// Removes a plugin's grants.
    pub(crate) fn drop_plugin(&self, plugin: &str) -> Vec<EndedGrant> {
        self.remove_where(|g| g.plugin == plugin)
    }

    /// Removes a player's grants (it left).
    pub(crate) fn drop_player(&self, player: u128) {
        self.remove_where(|g| g.player == player);
    }
}
