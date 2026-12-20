//! Operators, the whitelist and the ban lists: Vanilla's `ops.json`, `whitelist.json`,
//! `banned-players.json` (keyed by UUID, SEC-13) and `banned-ips.json`, and the `white-list`
//! and `player-idle-timeout` settings of `server.properties`.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

pub use hybrid_base::date::{parse_date, utc};

use crate::player_list::Uuid;

/// File of the operators.
pub const OPS_FILE: &str = "ops.json";
/// File of the whitelist.
pub const WHITELIST_FILE: &str = "whitelist.json";
/// File of the banned players (`PlayerList.USERBANLIST_FILE`).
pub const BANNED_PLAYERS_FILE: &str = "banned-players.json";
/// File of the banned IP addresses (`PlayerList.IPBANLIST_FILE`).
pub const BANNED_IPS_FILE: &str = "banned-ips.json";
/// File of the known player names (`Services.USERID_CACHE_FILE`).
pub const USERCACHE_FILE: &str = "usercache.json";

/// `CachedUserNameToIdResolver`: at most this many names, each kept for a month.
const USERCACHE_SIZE: usize = 1000;
const USERCACHE_SECS: u64 = 30 * 24 * 60 * 60;

/// The canonical text of an IP address (`InetAddresses` parse and print): IPv6 shortened and
/// in lower case, an IPv4-mapped IPv6 address as IPv4; anything else as given.
pub fn canonical_ip(ip: &str) -> String {
    let text = ip.trim();
    let text = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(text);
    match text.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(v6)) => v6
            .to_ipv4_mapped()
            .map_or_else(|| v6.to_string(), |v4| v4.to_string()),
        Ok(addr) => addr.to_string(),
        Err(_) => text.to_owned(),
    }
}

fn unix_now() -> u64 {
    hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// What every ban has (`BanListEntry`): dates as written (`yyyy-MM-dd HH:mm:ss Z`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ban {
    /// `created`.
    pub created: String,
    /// `source`: who banned (`(Unknown)` when missing).
    pub source: String,
    /// `expires`; `None` is `forever`.
    pub expires: Option<String>,
    /// `reason`.
    pub reason: Option<String>,
}

impl Ban {
    /// A ban from now on, forever.
    pub fn now(source: &str, reason: Option<String>) -> Ban {
        Ban {
            created: hybrid_base::date::format_date(unix_now()),
            source: source.to_owned(),
            expires: None,
            reason,
        }
    }

    /// `hasExpired`.
    fn expired(&self) -> bool {
        self.expires
            .as_deref()
            .and_then(parse_date)
            .is_some_and(|t| t < unix_now())
    }

    /// The expiry in `PlayerList.BAN_DATE_FORMAT` (`yyyy-MM-dd 'at' HH:mm:ss z`, local time), if
    /// any.
    pub fn expiry_text(&self) -> Option<String> {
        let at = self.expires.as_deref().and_then(parse_date)?;
        let (y, mo, d, h, mi, s) = hybrid_base::date::local(at);
        let zone = hybrid_platform::time::local_zone_name(i64::try_from(at).unwrap_or(0));
        Some(format!(
            "{y:04}-{mo:02}-{d:02} at {h:02}:{mi:02}:{s:02} {zone}"
        ))
    }

    fn to_json(&self, out: &mut serde_json::Map<String, serde_json::Value>) {
        out.insert("created".into(), self.created.clone().into());
        out.insert("source".into(), self.source.clone().into());
        out.insert(
            "expires".into(),
            self.expires
                .clone()
                .unwrap_or_else(|| "forever".into())
                .into(),
        );
        if let Some(reason) = &self.reason {
            out.insert("reason".into(), reason.clone().into());
        }
    }

    fn from_json(v: &serde_json::Value) -> Ban {
        let text = |key: &str| v.get(key).and_then(serde_json::Value::as_str);
        let created = text("created")
            .filter(|t| parse_date(t).is_some())
            .map_or_else(|| Ban::now("", None).created, str::to_owned);
        Ban {
            created,
            source: text("source").unwrap_or("(Unknown)").to_owned(),
            expires: text("expires")
                .filter(|t| parse_date(t).is_some())
                .map(str::to_owned),
            reason: text("reason").map(str::to_owned),
        }
    }
}

/// One banned player (`UserBanListEntry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserBan {
    /// UUID.
    pub uuid: Uuid,
    /// Name when banned.
    pub name: String,
    /// The ban.
    pub ban: Ban,
}

/// One banned IP address (`IpBanListEntry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IpBan {
    /// The address.
    pub ip: String,
    /// The ban.
    pub ban: Ban,
}

/// One operator (`ServerOpListEntry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpEntry {
    /// UUID.
    pub uuid: Uuid,
    /// Last known name.
    pub name: String,
    /// Permission level 1..=4.
    pub level: u8,
    /// May join a full server.
    pub bypasses_player_limit: bool,
}

/// One known player name (`CachedUserNameToIdResolver.GameProfileInfo`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct CachedUser {
    uuid: Uuid,
    name: String,
    /// Unix seconds.
    expires: u64,
}

/// One whitelisted player (`UserWhiteListEntry`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhitelistEntry {
    /// UUID.
    pub uuid: Uuid,
    /// Last known name.
    pub name: String,
}

#[derive(Debug, Default)]
struct Lists {
    ops: Vec<OpEntry>,
    whitelist: Vec<WhitelistEntry>,
    whitelist_enabled: bool,
    bans: Vec<UserBan>,
    ip_bans: Vec<IpBan>,
    /// Known names, most recently used first.
    users: Vec<CachedUser>,
    /// Files that could not be read: never overwritten, so nothing in them is lost.
    unreadable: Vec<&'static str>,
    /// Admins of the Hybrid proxy in front (its signed standing at their last login):
    /// operators of the highest level while they play, never written to `ops.json`.
    proxy_admins: hybrid_base::hash::FxHashSet<u128>,
}

/// Operators and whitelist. Cold data behind a mutex; every change is written at once like
/// Vanilla.
#[derive(Debug)]
pub struct Access {
    dir: PathBuf,
    lists: Mutex<Lists>,
    /// `op-permission-level`: the level of new operators.
    pub op_permission_level: u8,
    /// `enforce-whitelist`: kick players who are not whitelisted when the list changes.
    enforce_whitelist: AtomicBool,
    /// `player-idle-timeout` in minutes (0 = off).
    idle_timeout: AtomicI32,
}

impl Access {
    /// Loads both files from `dir` (missing files are empty lists).
    pub fn load(
        dir: &Path,
        whitelist_enabled: bool,
        op_permission_level: i32,
        enforce_whitelist: bool,
    ) -> Access {
        let mut unreadable = Vec::new();
        let mut users = read_list(dir, USERCACHE_FILE, parse_cached_user, &mut unreadable);
        let now = unix_now();
        users.retain(|u| u.expires > now);
        let lists = Lists {
            ops: read_list(dir, OPS_FILE, parse_op, &mut unreadable),
            whitelist: read_list(dir, WHITELIST_FILE, parse_whitelisted, &mut unreadable),
            whitelist_enabled,
            bans: read_list(dir, BANNED_PLAYERS_FILE, parse_user_ban, &mut unreadable),
            ip_bans: read_list(dir, BANNED_IPS_FILE, parse_ip_ban, &mut unreadable),
            users,
            unreadable,
            proxy_admins: hybrid_base::hash::FxHashSet::default(),
        };
        let idle_timeout =
            hybrid_platform::fs::read_to_string(dir.join(hybrid_config::PROPERTIES_FILE))
                .ok()
                .and_then(|t| {
                    hybrid_config::properties::parse(&t)
                        .get("player-idle-timeout")
                        .and_then(|v| v.trim().parse().ok())
                })
                .unwrap_or(0);
        Access {
            dir: dir.to_owned(),
            lists: Mutex::new(lists),
            op_permission_level: u8::try_from(op_permission_level.clamp(1, 4)).unwrap_or(4),
            enforce_whitelist: AtomicBool::new(enforce_whitelist),
            idle_timeout: AtomicI32::new(idle_timeout),
        }
    }

    /// `enforce-whitelist`.
    pub fn enforce_whitelist(&self) -> bool {
        self.enforce_whitelist.load(Ordering::Relaxed)
    }

    /// Sets `enforce-whitelist` until the server stops.
    pub fn set_enforce_whitelist(&self, on: bool) {
        self.enforce_whitelist.store(on, Ordering::Relaxed);
    }

    fn lock(&self) -> MutexGuard<'_, Lists> {
        self.lists.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The operator level of a player, if it is an operator.
    pub fn op_level(&self, uuid: u128) -> Option<u8> {
        let lists = self.lock();
        let op = lists.ops.iter().find(|o| o.uuid.0 == uuid).map(|o| o.level);
        if lists.proxy_admins.contains(&uuid) {
            return Some(4);
        }
        op
    }

    /// `canBypassPlayerLimit`.
    pub fn bypasses_player_limit(&self, uuid: u128) -> bool {
        let lists = self.lock();
        lists.proxy_admins.contains(&uuid)
            || lists
                .ops
                .iter()
                .any(|o| o.uuid.0 == uuid && o.bypasses_player_limit)
    }

    /// Whether the proxy in front vouched for the player as one of its admins at its login.
    pub fn is_proxy_admin(&self, uuid: u128) -> bool {
        self.lock().proxy_admins.contains(&uuid)
    }

    /// Records what the proxy vouched for at a login: an admin is an operator of the highest
    /// level until a login without it, in memory only.
    pub fn set_proxy_admin(&self, uuid: u128, admin: bool) {
        let mut lists = self.lock();
        if admin {
            lists.proxy_admins.insert(uuid);
        } else {
            lists.proxy_admins.remove(&uuid);
        }
    }

    /// All operators.
    pub fn ops(&self) -> Vec<OpEntry> {
        self.lock().ops.clone()
    }

    /// Makes a player an operator with `op-permission-level`. `false` if it already is one.
    pub fn op(&self, uuid: u128, name: &str) -> bool {
        let mut lists = self.lock();
        if lists.ops.iter().any(|o| o.uuid.0 == uuid) {
            return false;
        }
        lists.ops.push(OpEntry {
            uuid: Uuid(uuid),
            name: name.to_owned(),
            level: self.op_permission_level,
            bypasses_player_limit: false,
        });
        self.save_ops(&lists);
        true
    }

    /// Removes an operator. `false` if it was none.
    pub fn deop(&self, uuid: u128) -> bool {
        let mut lists = self.lock();
        let before = lists.ops.len();
        lists.ops.retain(|o| o.uuid.0 != uuid);
        let removed = lists.ops.len() != before;
        if removed {
            self.save_ops(&lists);
        }
        removed
    }

    /// Whether the whitelist is on.
    pub fn whitelist_enabled(&self) -> bool {
        self.lock().whitelist_enabled
    }

    /// Turns the whitelist on or off and writes `white-list` into `server.properties`.
    pub fn set_whitelist_enabled(&self, on: bool) {
        self.lock().whitelist_enabled = on;
        self.write_property("white-list", &on.to_string());
    }

    /// Writes one setting into `server.properties`.
    fn write_property(&self, key: &str, value: &str) {
        let path = self.dir.join(hybrid_config::PROPERTIES_FILE);
        let mut map = hybrid_platform::fs::read_to_string(&path)
            .map(|t| hybrid_config::properties::parse(&t))
            .unwrap_or_default();
        map.insert(key.to_owned(), value.to_owned());
        if let Err(e) =
            hybrid_config::write_private(&path, hybrid_config::properties::render(&map))
        {
            log::error!("Failed to write {}: {e}", path.display());
        }
        if let Some(env) = hybrid_config::property_override(key)
            && env != value
        {
            log::warn!(
                "{key}={value} is saved in server.properties, but {}={env:?} replaces it on \
                 the next start. Clear the variable (in a panel: empty or \"{}\") to keep \
                 this change",
                hybrid_config::env_name(key),
                hybrid_config::KEEP
            );
        }
    }

    /// `player-idle-timeout` in minutes.
    pub fn idle_timeout(&self) -> i32 {
        self.idle_timeout.load(Ordering::Relaxed)
    }

    /// `DedicatedServer.setPlayerIdleTimeout`: keeps and writes `player-idle-timeout`.
    pub fn set_idle_timeout(&self, minutes: i32) {
        self.idle_timeout.store(minutes, Ordering::Relaxed);
        self.write_property("player-idle-timeout", &minutes.to_string());
    }

    /// The ban of a player, unless it expired (`UserBanList.get`).
    pub fn ban_of(&self, uuid: u128) -> Option<UserBan> {
        let mut lists = self.lock();
        lists.bans.retain(|b| !b.ban.expired());
        lists.bans.iter().find(|b| b.uuid.0 == uuid).cloned()
    }

    /// The ban of an IP address, unless it expired (`IpBanList.get`).
    pub fn ip_ban_of(&self, ip: &str) -> Option<IpBan> {
        let ip = canonical_ip(ip);
        let mut lists = self.lock();
        lists.ip_bans.retain(|b| !b.ban.expired());
        lists.ip_bans.iter().find(|b| b.ip == ip).cloned()
    }

    /// `UserBanList.isBanned`.
    pub fn is_banned(&self, uuid: u128) -> bool {
        self.lock().bans.iter().any(|b| b.uuid.0 == uuid)
    }

    /// `IpBanList.isBanned`.
    pub fn is_ip_banned(&self, ip: &str) -> bool {
        let ip = canonical_ip(ip);
        self.lock().ip_bans.iter().any(|b| b.ip == ip)
    }

    /// A snapshot of the live ban list in its list file format.
    pub fn ban_entries(&self, ip: bool) -> Vec<serde_json::Value> {
        let lists = self.lock();
        if ip {
            Self::ip_bans_json(&lists)
        } else {
            Self::bans_json(&lists)
        }
    }

    /// The banned players in list order.
    pub fn bans(&self) -> Vec<UserBan> {
        self.lock().bans.clone()
    }

    /// The banned IP addresses in list order.
    pub fn ip_bans(&self) -> Vec<IpBan> {
        self.lock().ip_bans.clone()
    }

    /// `UserBanList.add`: replaces an existing ban of the player.
    pub fn ban(&self, entry: UserBan) {
        let mut lists = self.lock();
        match lists.bans.iter_mut().find(|b| b.uuid == entry.uuid) {
            Some(existing) => *existing = entry,
            None => lists.bans.push(entry),
        }
        self.save_bans(&lists);
    }

    /// `UserBanList.remove`. `false` if the player was not banned.
    pub fn pardon(&self, uuid: u128) -> bool {
        let mut lists = self.lock();
        let before = lists.bans.len();
        lists.bans.retain(|b| b.uuid.0 != uuid);
        let removed = lists.bans.len() != before;
        if removed {
            self.save_bans(&lists);
        }
        removed
    }

    /// `IpBanList.add`: replaces an existing ban of the address.
    pub fn ban_ip(&self, mut entry: IpBan) {
        entry.ip = canonical_ip(&entry.ip);
        let mut lists = self.lock();
        match lists.ip_bans.iter_mut().find(|b| b.ip == entry.ip) {
            Some(existing) => *existing = entry,
            None => lists.ip_bans.push(entry),
        }
        self.save_ip_bans(&lists);
    }

    /// `IpBanList.remove`. `false` if the address was not banned.
    pub fn pardon_ip(&self, ip: &str) -> bool {
        let ip = canonical_ip(ip);
        let mut lists = self.lock();
        let before = lists.ip_bans.len();
        lists.ip_bans.retain(|b| b.ip != ip);
        let removed = lists.ip_bans.len() != before;
        if removed {
            self.save_ip_bans(&lists);
        }
        removed
    }

    /// `PlayerList.isWhiteListed`: the whitelist is off, or the player is listed or an operator.
    pub fn is_whitelisted(&self, uuid: u128) -> bool {
        let lists = self.lock();
        !lists.whitelist_enabled
            || lists.proxy_admins.contains(&uuid)
            || lists.whitelist.iter().any(|w| w.uuid.0 == uuid)
            || lists.ops.iter().any(|o| o.uuid.0 == uuid)
    }

    /// UUIDs on the whitelist, in list order.
    pub fn whitelisted(&self) -> Vec<u128> {
        self.lock().whitelist.iter().map(|w| w.uuid.0).collect()
    }

    /// Names on the whitelist, in list order.
    pub fn whitelisted_names(&self) -> Vec<String> {
        self.lock()
            .whitelist
            .iter()
            .map(|w| w.name.clone())
            .collect()
    }

    /// Adds a player to the whitelist. `false` if it is already listed.
    pub fn whitelist_add(&self, uuid: u128, name: &str) -> bool {
        let mut lists = self.lock();
        if lists.whitelist.iter().any(|w| w.uuid.0 == uuid) {
            return false;
        }
        lists.whitelist.push(WhitelistEntry {
            uuid: Uuid(uuid),
            name: name.to_owned(),
        });
        self.save_whitelist(&lists);
        true
    }

    /// Removes a player from the whitelist. `false` if it was not listed.
    pub fn whitelist_remove(&self, uuid: u128) -> bool {
        let mut lists = self.lock();
        let before = lists.whitelist.len();
        lists.whitelist.retain(|w| w.uuid.0 != uuid);
        let removed = lists.whitelist.len() != before;
        if removed {
            self.save_whitelist(&lists);
        }
        removed
    }

    /// `whitelist reload`: reads `whitelist.json` (and `ops.json`) again.
    pub fn reload(&self) {
        let mut lists = self.lock();
        let mut unreadable = std::mem::take(&mut lists.unreadable);
        unreadable.retain(|f| *f != OPS_FILE && *f != WHITELIST_FILE);
        lists.ops = read_list(&self.dir, OPS_FILE, parse_op, &mut unreadable);
        lists.whitelist = read_list(
            &self.dir,
            WHITELIST_FILE,
            parse_whitelisted,
            &mut unreadable,
        );
        lists.unreadable = unreadable;
    }

    /// `CachedUserNameToIdResolver.add` at a login: the name is known from now on (written
    /// when it is new, changed or half way to expiring).
    pub fn remember_user(&self, uuid: u128, name: &str) {
        let mut lists = self.lock();
        let now = unix_now();
        let index = lists.users.iter().position(|u| u.uuid.0 == uuid);
        let fresh = index.is_some_and(|i| {
            lists.users[i].name == name && lists.users[i].expires > now + USERCACHE_SECS / 2
        });
        if let Some(i) = index {
            lists.users.remove(i);
        }
        lists.users.insert(
            0,
            CachedUser {
                uuid: Uuid(uuid),
                name: name.to_owned(),
                expires: now + USERCACHE_SECS,
            },
        );
        lists.users.truncate(USERCACHE_SIZE);
        if !fresh {
            self.save_users(&lists);
        }
    }

    /// A known player by name (`nameToIdCache().get`): the user cache, operators, whitelist
    /// and bans; an exact spelling wins over others, and differing spellings of other
    /// players find nobody.
    pub fn find_name(&self, name: &str) -> Option<(u128, String)> {
        let lists = self.lock();
        let now = unix_now();
        let known = || {
            lists
                .users
                .iter()
                .filter(move |u| u.expires > now)
                .map(|u| (u.uuid.0, u.name.as_str()))
                .chain(lists.ops.iter().map(|o| (o.uuid.0, o.name.as_str())))
                .chain(lists.whitelist.iter().map(|w| (w.uuid.0, w.name.as_str())))
                .chain(lists.bans.iter().map(|b| (b.uuid.0, b.name.as_str())))
        };
        unique_name(known, name, |(_, n)| n, |(uuid, _)| *uuid)
            .map(|(uuid, n)| (uuid, n.to_owned()))
    }

    /// The names the user cache, operators, whitelist and bans know, by UUID (the cache's
    /// entries first), each with its last login as the user cache keeps it (`expiresOn` less
    /// the cache's month) in milliseconds since the Unix epoch, 0 for none.
    pub fn known_users(&self) -> std::collections::HashMap<u128, (String, i64)> {
        let lists = self.lock();
        let now = unix_now();
        let mut out = std::collections::HashMap::new();
        let login = |expires: u64| {
            i64::try_from(expires.saturating_sub(USERCACHE_SECS))
                .map_or(0, |s| s.saturating_mul(1000))
        };
        let all = lists
            .users
            .iter()
            .filter(|u| u.expires > now)
            .map(|u| (u.uuid.0, &u.name, login(u.expires)))
            .chain(lists.ops.iter().map(|o| (o.uuid.0, &o.name, 0)))
            .chain(lists.whitelist.iter().map(|w| (w.uuid.0, &w.name, 0)))
            .chain(lists.bans.iter().map(|b| (b.uuid.0, &b.name, 0)));
        for (uuid, name, seen) in all {
            out.entry(uuid).or_insert_with(|| (name.clone(), seen));
        }
        out
    }

    fn save_ops(&self, lists: &Lists) {
        let json: Vec<serde_json::Value> = lists
            .ops
            .iter()
            .map(|o| {
                serde_json::json!({
                    "uuid": o.uuid.to_string(),
                    "name": o.name,
                    "level": o.level,
                    "bypassesPlayerLimit": o.bypasses_player_limit,
                })
            })
            .collect();
        self.write_list(lists, OPS_FILE, &json);
    }

    fn save_bans(&self, lists: &Lists) {
        self.write_list(lists, BANNED_PLAYERS_FILE, &Self::bans_json(lists));
    }

    fn bans_json(lists: &Lists) -> Vec<serde_json::Value> {
        lists
            .bans
            .iter()
            .map(|b| {
                let mut out = serde_json::Map::new();
                out.insert("uuid".into(), b.uuid.to_string().into());
                out.insert("name".into(), b.name.clone().into());
                b.ban.to_json(&mut out);
                serde_json::Value::Object(out)
            })
            .collect()
    }

    fn save_ip_bans(&self, lists: &Lists) {
        self.write_list(lists, BANNED_IPS_FILE, &Self::ip_bans_json(lists));
    }

    fn ip_bans_json(lists: &Lists) -> Vec<serde_json::Value> {
        lists
            .ip_bans
            .iter()
            .map(|b| {
                let mut out = serde_json::Map::new();
                out.insert("ip".into(), b.ip.clone().into());
                b.ban.to_json(&mut out);
                serde_json::Value::Object(out)
            })
            .collect()
    }

    fn save_whitelist(&self, lists: &Lists) {
        let json: Vec<serde_json::Value> = lists
            .whitelist
            .iter()
            .map(|w| serde_json::json!({ "uuid": w.uuid.to_string(), "name": w.name }))
            .collect();
        self.write_list(lists, WHITELIST_FILE, &json);
    }

    fn save_users(&self, lists: &Lists) {
        let json: Vec<serde_json::Value> = lists
            .users
            .iter()
            .map(|u| {
                serde_json::json!({
                    "name": u.name,
                    "uuid": u.uuid.to_string(),
                    "expiresOn": hybrid_base::date::format_date(u.expires),
                })
            })
            .collect();
        self.write_list(lists, USERCACHE_FILE, &json);
    }

    /// Writes a list file, unless it could not be read (its entries would be lost).
    fn write_list(&self, lists: &Lists, file: &'static str, items: &[serde_json::Value]) {
        let path = self.dir.join(file);
        if lists.unreadable.contains(&file) {
            log::error!(
                "Not writing {}: it could not be read at startup; fix or remove it",
                path.display()
            );
            return;
        }
        write_list(&path, items);
    }
}

/// The entry `name` finds among `entries`: the one spelt exactly like it, else the only
/// player (by `key`) spelt like it in another case.
pub fn unique_name<T, I: Iterator<Item = T>>(
    entries: impl Fn() -> I,
    name: &str,
    name_of: impl Fn(&T) -> &str,
    key: impl Fn(&T) -> u128,
) -> Option<T> {
    if let Some(exact) = entries().find(|e| name_of(e) == name) {
        return Some(exact);
    }
    let mut found: Option<T> = None;
    for e in entries().filter(|e| name_of(e).eq_ignore_ascii_case(name)) {
        match &found {
            Some(f) if key(f) != key(&e) => return None,
            Some(_) => {}
            None => found = Some(e),
        }
    }
    found
}

/// Parses a dashed UUID.
pub fn parse_uuid(text: &str) -> Option<u128> {
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    (hex.len() == 32)
        .then(|| u128::from_str_radix(&hex, 16).ok())
        .flatten()
}

fn parse_op(v: &serde_json::Value) -> Option<OpEntry> {
    Some(OpEntry {
        uuid: Uuid(parse_uuid(v.get("uuid")?.as_str()?)?),
        name: v.get("name")?.as_str()?.to_owned(),
        // `ServerOpListEntry`: a missing `level` is 0 (`PermissionLevel.ALL`), other values
        // clamp to 0..=4 (`PermissionLevel.byId`); an unreadable one is 0, never more.
        level: v.get("level").map_or(0, op_level_of),
        bypasses_player_limit: v
            .get("bypassesPlayerLimit")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    })
}

/// The `level` of an ops entry: a whole number or a numeric string, clamped to 0..=4.
fn op_level_of(v: &serde_json::Value) -> u8 {
    let level = match v {
        serde_json::Value::Number(n) => n.as_i64(),
        serde_json::Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    };
    level.map_or(0, |l| u8::try_from(l.clamp(0, 4)).unwrap_or(0))
}

fn parse_whitelisted(v: &serde_json::Value) -> Option<WhitelistEntry> {
    Some(WhitelistEntry {
        uuid: Uuid(parse_uuid(v.get("uuid")?.as_str()?)?),
        name: v.get("name")?.as_str()?.to_owned(),
    })
}

fn parse_user_ban(v: &serde_json::Value) -> Option<UserBan> {
    Some(UserBan {
        uuid: Uuid(parse_uuid(v.get("uuid")?.as_str()?)?),
        name: v.get("name")?.as_str()?.to_owned(),
        ban: Ban::from_json(v),
    })
}

fn parse_ip_ban(v: &serde_json::Value) -> Option<IpBan> {
    Some(IpBan {
        ip: canonical_ip(v.get("ip")?.as_str()?),
        ban: Ban::from_json(v),
    })
}

fn parse_cached_user(v: &serde_json::Value) -> Option<CachedUser> {
    Some(CachedUser {
        uuid: Uuid(parse_uuid(v.get("uuid")?.as_str()?)?),
        name: v.get("name")?.as_str()?.to_owned(),
        expires: v
            .get("expiresOn")
            .and_then(serde_json::Value::as_str)
            .and_then(parse_date)?,
    })
}

/// Reads a list file of `dir`; a missing file is an empty list (and written), one that cannot
/// be read or parsed is noted in `unreadable` and kept as it is.
fn read_list<T>(
    dir: &Path,
    file: &'static str,
    parse: fn(&serde_json::Value) -> Option<T>,
    unreadable: &mut Vec<&'static str>,
) -> Vec<T> {
    let path = dir.join(file);
    let text = match hybrid_platform::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            write_list(&path, &[]);
            return Vec::new();
        }
        Err(e) => {
            log::error!(
                "Failed to read {}: {e}; it is left as it is",
                path.display()
            );
            unreadable.push(file);
            return Vec::new();
        }
    };
    if let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(&text) {
        items.iter().filter_map(parse).collect()
    } else {
        log::error!(
            "{} is not a JSON list; it is ignored and left as it is",
            path.display()
        );
        unreadable.push(file);
        Vec::new()
    }
}

/// Writes a list file through a temporary file that replaces it, so a crash or a full disk
/// never leaves half a list.
fn write_list(path: &Path, items: &[serde_json::Value]) {
    let text = serde_json::to_string_pretty(items).unwrap_or_else(|_| "[]".to_owned());
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let written = hybrid_platform::fs::write(&tmp, text)
        .and_then(|()| hybrid_platform::fs::rename(&tmp, path));
    if let Err(e) = written {
        log::error!("Failed to write {}: {e}", path.display());
        let _ = hybrid_platform::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ops_and_whitelist_round_trip() {
        let dir = std::env::temp_dir().join(format!("vl-access-{}", std::process::id()));
        hybrid_platform::fs::create_dir_all(&dir).ok();
        let access = Access::load(&dir, false, 4, false);
        let alice = 0x10920508_d5d8_3eed_93d2_92f193afe7d7;
        assert!(access.op(alice, "Alice"));
        assert!(!access.op(alice, "Alice"));
        assert!(access.whitelist_add(alice, "Alice"));
        let reloaded = Access::load(&dir, true, 4, false);
        assert_eq!(reloaded.op_level(alice), Some(4));
        assert_eq!(reloaded.whitelisted_names(), vec!["Alice".to_owned()]);
        assert!(reloaded.is_whitelisted(alice));
        assert!(!reloaded.is_whitelisted(1));
        assert!(reloaded.deop(alice));
        assert!(reloaded.whitelist_remove(alice));
        assert!(!reloaded.is_whitelisted(alice));
        hybrid_platform::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bans_round_trip() {
        let dir = std::env::temp_dir().join(format!("vl-bans-{}", std::process::id()));
        hybrid_platform::fs::create_dir_all(&dir).ok();
        let access = Access::load(&dir, false, 4, false);
        access.ban(UserBan {
            uuid: Uuid(7),
            name: "Bob".into(),
            ban: Ban::now("Server", Some("griefing".into())),
        });
        access.ban_ip(IpBan {
            ip: "10.0.0.1".into(),
            ban: Ban::now("Server", None),
        });
        let reloaded = Access::load(&dir, false, 4, false);
        assert_eq!(
            reloaded.ban_of(7).and_then(|b| b.ban.reason),
            Some("griefing".into())
        );
        assert!(reloaded.is_ip_banned("10.0.0.1"));
        assert!(reloaded.pardon(7));
        assert!(!reloaded.pardon(7));
        assert!(reloaded.pardon_ip("10.0.0.1"));
        hybrid_platform::fs::remove_dir_all(&dir).ok();
    }

    /// A hand-written ops entry never gets more than it says: no `level` is 0 like Vanilla.
    #[test]
    fn loose_op_levels_are_not_raised() {
        let entry = |level: serde_json::Value| {
            let mut v =
                serde_json::json!({"uuid": "10920508-d5d8-3eed-93d2-92f193afe7d7", "name": "A"});
            if !level.is_null() {
                v["level"] = level;
            }
            parse_op(&v).map(|o| o.level)
        };
        assert_eq!(entry(serde_json::Value::Null), Some(0));
        assert_eq!(entry(serde_json::json!(-1)), Some(0));
        assert_eq!(entry(serde_json::json!(0)), Some(0));
        assert_eq!(entry(serde_json::json!("2")), Some(2));
        assert_eq!(entry(serde_json::json!(2.5)), Some(0));
        assert_eq!(entry(serde_json::json!(9)), Some(4));
    }

    #[test]
    fn ip_addresses_compare_canonically() {
        assert_eq!(canonical_ip("2001:DB8:0:0:0:0:0:1"), "2001:db8::1");
        assert_eq!(canonical_ip("::ffff:10.0.0.1"), "10.0.0.1");
        assert_eq!(canonical_ip("[::1]"), "::1");
        let dir = std::env::temp_dir().join(format!("vl-ipban-{}", std::process::id()));
        hybrid_platform::fs::create_dir_all(&dir).ok();
        let access = Access::load(&dir, false, 4, false);
        access.ban_ip(IpBan {
            ip: "2001:db8:0::1".into(),
            ban: Ban::now("Server", None),
        });
        assert!(access.is_ip_banned("2001:db8::1"));
        assert!(access.ip_ban_of("2001:0db8:0000::0001").is_some());
        hybrid_platform::fs::remove_dir_all(&dir).ok();
    }

    /// A list that cannot be parsed is kept as it is, not overwritten with the next change.
    #[test]
    fn unreadable_lists_are_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("vl-broken-{}", std::process::id()));
        hybrid_platform::fs::create_dir_all(&dir).ok();
        hybrid_platform::fs::write(dir.join(OPS_FILE), "[{broken").ok();
        let access = Access::load(&dir, false, 4, false);
        assert!(access.op(7, "Bob"));
        assert_eq!(
            hybrid_platform::fs::read_to_string(dir.join(OPS_FILE))
                .ok()
                .as_deref(),
            Some("[{broken")
        );
        // The other lists are written through a temporary file.
        assert!(access.whitelist_add(7, "Bob"));
        assert!(!dir.join("whitelist.json.tmp").exists());
        assert_eq!(Access::load(&dir, true, 4, false).whitelisted(), vec![7]);
        hybrid_platform::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn names_resolve_exact_spelling_first() {
        let dir = std::env::temp_dir().join(format!("vl-names-{}", std::process::id()));
        hybrid_platform::fs::create_dir_all(&dir).ok();
        let access = Access::load(&dir, false, 4, false);
        access.remember_user(1, "Notch");
        access.remember_user(2, "notch");
        assert_eq!(access.find_name("notch"), Some((2, "notch".to_owned())));
        assert_eq!(access.find_name("Notch"), Some((1, "Notch".to_owned())));
        // Two players spelt like it in other cases: nobody.
        assert_eq!(access.find_name("NOTCH"), None);
        access.remember_user(3, "Alex");
        assert_eq!(
            Access::load(&dir, false, 4, false).find_name("alex"),
            Some((3, "Alex".to_owned()))
        );
        hybrid_platform::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn parses_uuids() {
        assert_eq!(
            parse_uuid("10920508-d5d8-3eed-93d2-92f193afe7d7"),
            Some(0x10920508_d5d8_3eed_93d2_92f193afe7d7)
        );
        assert_eq!(parse_uuid("nope"), None);
    }
}
