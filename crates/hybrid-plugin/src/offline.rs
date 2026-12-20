//! [`OfflinePlayer`]: a player the server knows, online or not (Bukkit's `OfflinePlayer`):
//! its name, play times, saved data and its places on the operator, whitelist and ban
//! lists. Everything here works from any thread; reading saved data reads files on the
//! calling thread, so do it off the game ([`scheduler::run_async`](crate::scheduler::run_async)).

use hybrid_abi::players::KnownPlayer;
use hybrid_abi::server::{AccessEntry, access_list};
use hybrid_abi::{self as abi, Uuid};

use crate::error::{ErrorCode, Result};
use crate::player::Player;
use crate::raw;

/// When a player played, in milliseconds since the Unix epoch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlayTimes {
    /// The server had saved data of it before its current (offline: last) join
    /// (`hasPlayedBefore`).
    pub played_before: bool,
    /// Its first join.
    pub first_played: i64,
    /// The last save of its data before its current join (offline: the last one).
    pub last_played: i64,
    /// Its current (offline: last) join.
    pub last_login: i64,
    /// The last time it was online: now for an online player.
    pub last_seen: i64,
}

/// A player the server has data of or knows by name, online or not (Bukkit's
/// `OfflinePlayer`); cheap to keep.
#[derive(Clone, Copy, Debug)]
pub struct OfflinePlayer {
    /// Its UUID.
    pub uuid: Uuid,
    /// When the server last saw it in milliseconds since the Unix epoch: now when it is
    /// online, else its last login the user cache keeps; 0 when unknown.
    pub last_seen: i64,
}

fn not_found_none<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

impl OfflinePlayer {
    /// The player of a UUID (whether the server knows it or not).
    pub fn of(uuid: Uuid) -> OfflinePlayer {
        OfflinePlayer { uuid, last_seen: 0 }
    }

    fn known(k: &KnownPlayer) -> OfflinePlayer {
        let covers = k.size as usize >= std::mem::offset_of!(KnownPlayer, last_seen) + 8;
        OfflinePlayer {
            uuid: k.player,
            last_seen: if covers { k.last_seen } else { 0 },
        }
    }

    /// The players of a `KnownPlayer` list with their names.
    fn list(
        call: impl FnOnce(&mut dyn FnMut(&KnownPlayer)) -> Result<()>,
    ) -> Result<Vec<(OfflinePlayer, String)>> {
        let mut players = Vec::new();
        let names = raw::strings(|name| {
            call(&mut |k| {
                players.push(OfflinePlayer::known(k));
                name(&k.name);
            })
        })?;
        Ok(players.into_iter().zip(names).collect())
    }

    /// Every player with saved data in the default world, online ones included (Bukkit's
    /// `getOfflinePlayers`), each with its name as the server knows it (empty when unknown).
    pub fn all() -> Result<Vec<(OfflinePlayer, String)>> {
        OfflinePlayer::list(|out| raw::players::known(out))
    }

    /// A player by name as the server knows it (online players, the user cache, operators,
    /// whitelist and bans), with the name as it spells it; no request to the services.
    pub fn find(name: &str) -> Result<(OfflinePlayer, String)> {
        OfflinePlayer::list(|out| raw::players::find_known(name, out))?
            .into_iter()
            .next()
            .ok_or_else(|| crate::Error::new(ErrorCode::NotFound, "no player of that name"))
    }

    /// Its profile completed (`hybrid.players` `lookup_profile` by UUID): the session
    /// server's JSON object `{"id", "name", "properties"}`. With
    /// [`profile_flag::TEXTURES`](abi::players::profile_flag::TEXTURES) it carries the skin.
    /// Waits for Mojang's services: call it from a background task or an own thread, or pass
    /// [`profile_flag::CACHED`](abi::players::profile_flag::CACHED).
    pub fn profile(&self, flags: u32) -> Result<String> {
        raw::players::lookup_profile("", self.uuid, flags)
    }

    /// The profile of any name (`lookup_profile` by name), as [`OfflinePlayer::profile`]: in
    /// online mode the account service resolves a name the server does not know.
    pub fn lookup(name: &str, flags: u32) -> Result<String> {
        raw::players::lookup_profile(name, Uuid::from_u128(0), flags)
    }

    /// The online player, if it is online.
    pub fn online(self) -> Result<Option<Player>> {
        Ok(raw::values(raw::players::online)?
            .into_iter()
            .any(|p| p.to_u128() == self.uuid.to_u128())
            .then(|| Player::new(self.uuid)))
    }

    /// Its name: the online player's, else the one the server's user cache, operator,
    /// whitelist or ban lists know; `None` when none does.
    pub fn name(self) -> Result<Option<String>> {
        if self.online()?.is_some()
            && let Some(name) = not_found_none(raw::players::name(self.uuid))?
        {
            return Ok(Some(name));
        }
        Ok(OfflinePlayer::all()?
            .into_iter()
            .find(|(p, n)| p.uuid.to_u128() == self.uuid.to_u128() && !n.is_empty())
            .map(|(_, n)| n))
    }

    /// When it played; `None` for a player that never played.
    pub fn play_times(self) -> Result<Option<PlayTimes>> {
        Ok(
            not_found_none(raw::players::play_times(self.uuid))?.map(|t| PlayTimes {
                played_before: t.played_before != 0,
                first_played: t.first_played,
                last_played: t.last_played,
                last_login: t.last_login,
                last_seen: t.last_seen,
            }),
        )
    }

    /// Whether it ever played here (`hasPlayedBefore` of an offline player).
    pub fn has_played(self) -> Result<bool> {
        Ok(self.play_times()?.is_some())
    }

    /// Its saved data (`players/data/<uuid>.dat`) as uncompressed NBT with a named root
    /// compound, in this version's format; for an online player the last save. `None` for
    /// none.
    pub fn saved_data(self) -> Result<Option<Vec<u8>>> {
        not_found_none(raw::players::saved_data(self.uuid))
    }

    /// Replaces the top-level keys of its saved data with those of `nbt` (uncompressed, a
    /// named root compound); `WrongPhase` while it is online or joining.
    pub fn save_data(self, nbt: &[u8]) -> Result<()> {
        raw::players::save_data(self.uuid, nbt)
    }

    fn on(self, list: u32) -> Result<bool> {
        raw::server::access_get(list, self.uuid, "")
    }

    fn set_on(self, list: u32, on: bool, reason: &str) -> Result<()> {
        let name = self.name()?.unwrap_or_default();
        let entry = AccessEntry {
            size: abi::size_of::<AccessEntry>(),
            list,
            player: self.uuid,
            name: abi::Str::new(&name),
            reason: abi::Str::new(reason),
        };
        raw::server::access_set(&entry, on)
    }

    /// Whether it is an operator.
    pub fn is_op(self) -> Result<bool> {
        self.on(access_list::OPERATOR)
    }

    /// Makes it an operator (level 4) or takes that away.
    pub fn set_op(self, op: bool) -> Result<()> {
        self.set_on(access_list::OPERATOR, op, "")
    }

    /// Whether it is on the whitelist.
    pub fn is_whitelisted(self) -> Result<bool> {
        self.on(access_list::WHITELIST)
    }

    /// Puts it on the whitelist or takes it off.
    pub fn set_whitelisted(self, on: bool) -> Result<()> {
        self.set_on(access_list::WHITELIST, on, "")
    }

    /// Whether it is banned.
    pub fn is_banned(self) -> Result<bool> {
        self.on(access_list::BAN)
    }

    /// Bans it with a reason (empty: none). An online player stays until kicked.
    pub fn ban(self, reason: &str) -> Result<()> {
        self.set_on(access_list::BAN, true, reason)
    }

    /// Lifts its ban.
    pub fn pardon(self) -> Result<()> {
        self.set_on(access_list::BAN, false, "")
    }

    /// The operators.
    pub fn operators() -> Result<Vec<OfflinePlayer>> {
        OfflinePlayer::access_members(access_list::OPERATOR)
    }

    /// The players on the whitelist.
    pub fn whitelisted() -> Result<Vec<OfflinePlayer>> {
        OfflinePlayer::access_members(access_list::WHITELIST)
    }

    /// The banned players.
    pub fn banned() -> Result<Vec<OfflinePlayer>> {
        OfflinePlayer::access_members(access_list::BAN)
    }

    fn access_members(list: u32) -> Result<Vec<OfflinePlayer>> {
        Ok(raw::values(|out| raw::server::access_list(list, out))?
            .into_iter()
            .map(OfflinePlayer::of)
            .collect())
    }
}

impl From<Player> for OfflinePlayer {
    fn from(player: Player) -> OfflinePlayer {
        OfflinePlayer::of(player.uuid())
    }
}
