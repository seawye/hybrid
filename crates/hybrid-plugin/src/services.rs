//! Standard contracts between plugins (`hybrid.services`): placeholders, an economy, groups
//! with their meta, and protection. A provider registers with a [`ServicePriority`]; a
//! consumer asks the host, which asks the provider of the highest priority (the later
//! registration of equal priorities). On a server with the Open Bukkit Layer, providers also
//! serve Paper plugins (Vault, `PlaceholderAPI`, `WorldGuard`) and theirs serve native plugins.
//!
//! Providers answer from their own data, from any thread and several at once: they read no
//! world. Every consumer call answers [`ErrorCode::NotFound`] when no plugin provides the
//! contract (protection: allowed).
//!
//! ```no_run
//! use hybrid_plugin::prelude::*;
//! use hybrid_plugin::services::{self, Economy, ServicePriority};
//!
//! fn greet(player: Uuid) -> Result<String> {
//!     services::register_placeholders("hello", ServicePriority::Normal, |_, params| {
//!         (params == "world").then(|| "Hello, world".to_owned())
//!     })?;
//!     let balance = Economy::balance(player, "")?;
//!     services::resolve_placeholders(Some(player), &format!("%hello_world%: {balance}"))
//! }
//! ```

use std::ffi::c_void;

use hybrid_abi::services::{
    EconomyResult, EconomySpec, GroupsListener, GroupsSpec, PlaceholderSpec, ProtectionQuery,
    ProtectionSpec, contract, economy_change, economy_reason, economy_text, group_value,
    placeholder_flag, protection_action, protection_answer, service_priority,
};
use hybrid_abi::{self as abi, BlockPos, ByteSink, ListSink, Status, Str, Uuid, status};

use crate::entry::guard;
use crate::error::{ErrorCode, Result};
use crate::raw;
use crate::text::str;
use crate::world::World;

/// The order of providers of a contract, as Bukkit's `ServicePriority`: the highest answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ServicePriority {
    /// Asked last.
    Lowest,
    /// Below normal.
    Low,
    /// The usual priority.
    #[default]
    Normal,
    /// Above normal.
    High,
    /// Asked first.
    Highest,
}

impl ServicePriority {
    pub(crate) fn raw(self) -> u32 {
        match self {
            Self::Lowest => service_priority::LOWEST,
            Self::Low => service_priority::LOW,
            Self::Normal => service_priority::NORMAL,
            Self::High => service_priority::HIGH,
            Self::Highest => service_priority::HIGHEST,
        }
    }
}

/// Frees a boxed provider when the host lets go of it.
unsafe extern "C" fn drop_box<T>(user: *mut c_void) {
    let _ = guard(|| {
        // SAFETY: `user` is the box this module made for the registration, freed once.
        drop(unsafe { Box::from_raw(user.cast::<T>()) });
        status::OK
    });
}

/// Writes a text to a host sink.
fn write(out: *const ByteSink, text: &str) -> Status {
    // SAFETY: the host's sink is valid for the call, or null.
    let Some(out) = (unsafe { out.as_ref() }) else {
        return status::INVALID_ARGUMENT;
    };
    // SAFETY: the sink's function takes its own state and bytes valid for the call.
    unsafe { (out.write)(out.state, abi::Bytes::new(text.as_bytes())) };
    status::OK
}

/// `Ok(None)` for a not-found error.
fn optional<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.code() == ErrorCode::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

// Placeholders.

type PlaceholderBox = Box<dyn Fn(Option<Uuid>, &str) -> Option<String> + Send + Sync>;

/// Provides the placeholders `%<namespace>_<params>%` (and `%<namespace>%`, with empty
/// params): `f(player, params)` answers the value, `None` for a placeholder it does not know.
/// The namespace has ASCII letters, digits, `-` and `.`, compared without case; a later
/// registration of the same namespace by this plugin replaces the earlier one.
pub fn register_placeholders(
    namespace: &str,
    priority: ServicePriority,
    f: impl Fn(Option<Uuid>, &str) -> Option<String> + Send + Sync + 'static,
) -> Result<()> {
    unsafe extern "C" fn resolve(
        user: *mut c_void,
        player: *const Uuid,
        params: Str,
        out: *const ByteSink,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the provider; the arguments are valid for the call.
            let (f, player, params) = unsafe {
                (
                    &*user.cast::<PlaceholderBox>(),
                    player.as_ref().copied(),
                    str(params),
                )
            };
            match f(player, params) {
                Some(value) => write(out, &value),
                None => status::NOT_FOUND,
            }
        })
    }
    let user: *mut PlaceholderBox = Box::into_raw(Box::new(Box::new(f)));
    let spec = PlaceholderSpec {
        size: abi::size_of::<PlaceholderSpec>(),
        priority: priority.raw(),
        namespace: Str::new(namespace),
        user: user.cast(),
        drop: Some(drop_box::<PlaceholderBox>),
        resolve,
    };
    let result = raw::services::placeholder_register(&spec);
    if result.is_err() {
        // SAFETY: refused: the host never frees it, so it is still this call's.
        drop(unsafe { Box::from_raw(user) });
    }
    result
}

/// Removes this plugin's provider of a namespace.
pub fn unregister_placeholders(namespace: &str) -> Result<()> {
    raw::services::placeholder_unregister(namespace)
}

/// Replaces the placeholders `%<namespace>_<params>%` in `text` for `player`; those nobody
/// resolves stay as they are.
pub fn resolve_placeholders(player: Option<Uuid>, text: &str) -> Result<String> {
    raw::services::placeholder_resolve(player.as_ref(), text, 0)
}

/// [`resolve_placeholders`] for placeholders in braces: `{<namespace>_<params>}`.
pub fn resolve_bracket_placeholders(player: Option<Uuid>, text: &str) -> Result<String> {
    raw::services::placeholder_resolve(player.as_ref(), text, placeholder_flag::BRACKETS)
}

/// The value of one placeholder; `None` when nobody resolves it.
pub fn placeholder(namespace: &str, params: &str, player: Option<Uuid>) -> Result<Option<String>> {
    optional(raw::services::placeholder_value(
        namespace,
        params,
        player.as_ref(),
    ))
}

// Economy.

/// Why a balance change was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The account has too little.
    InsufficientFunds,
    /// An account does not exist.
    NoAccount,
    /// The amount is negative or not a number.
    InvalidAmount,
    /// A balance would pass the economy's limit.
    Limit,
    /// Refused for another reason.
    Failed,
}

/// The outcome of a balance change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outcome {
    /// Why it was refused; `None`: done.
    pub refused: Option<Refusal>,
    /// The balance of the account afterwards, when known.
    pub balance: Option<f64>,
}

impl Outcome {
    /// Done, with the balance afterwards.
    pub fn done(balance: f64) -> Outcome {
        Outcome {
            refused: None,
            balance: Some(balance),
        }
    }

    /// Refused.
    pub fn refused(why: Refusal, balance: Option<f64>) -> Outcome {
        Outcome {
            refused: Some(why),
            balance,
        }
    }

    fn from_raw(r: &EconomyResult) -> Outcome {
        let refused = match r.reason {
            economy_reason::SUCCESS => None,
            economy_reason::INSUFFICIENT_FUNDS => Some(Refusal::InsufficientFunds),
            economy_reason::NO_ACCOUNT => Some(Refusal::NoAccount),
            economy_reason::INVALID_AMOUNT => Some(Refusal::InvalidAmount),
            economy_reason::LIMIT => Some(Refusal::Limit),
            _ => Some(Refusal::Failed),
        };
        Outcome {
            refused,
            balance: (!r.balance.is_nan()).then_some(r.balance),
        }
    }

    fn to_raw(self) -> EconomyResult {
        EconomyResult {
            size: abi::size_of::<EconomyResult>(),
            reason: match self.refused {
                None => economy_reason::SUCCESS,
                Some(Refusal::InsufficientFunds) => economy_reason::INSUFFICIENT_FUNDS,
                Some(Refusal::NoAccount) => economy_reason::NO_ACCOUNT,
                Some(Refusal::InvalidAmount) => economy_reason::INVALID_AMOUNT,
                Some(Refusal::Limit) => economy_reason::LIMIT,
                Some(Refusal::Failed) => economy_reason::FAILED,
            },
            balance: self.balance.unwrap_or(f64::NAN),
        }
    }

    /// Whether the change was done.
    pub fn is_done(&self) -> bool {
        self.refused.is_none()
    }
}

/// An economy: accounts by player UUID, a default currency (the empty name) and optionally
/// more. Called from any thread, also several at once: answer from memory.
pub trait EconomyProvider: Send + Sync + 'static {
    /// The economy's name.
    fn name(&self) -> String;
    /// Digits after the decimal point amounts have; -1: any.
    fn fractional_digits(&self) -> i32 {
        -1
    }
    /// The name of one (`plural` false) or several units of a currency.
    fn currency_name(&self, currency: &str, plural: bool) -> String;
    /// An amount formatted for players.
    fn format(&self, currency: &str, amount: f64) -> String;
    /// Whether `account` has an account.
    fn has_account(&self, account: Uuid) -> bool;
    /// Creates the account of `account` (`Ok` also when it exists).
    fn create_account(&self, account: Uuid) -> Result<()>;
    /// The balance of `account`; [`ErrorCode::NotFound`] without an account.
    fn balance(&self, account: Uuid, currency: &str) -> Result<f64>;
    /// Adds `amount` (finite, not negative) to `account`.
    fn deposit(&self, account: Uuid, currency: &str, amount: f64) -> Result<Outcome>;
    /// Takes `amount` (finite, not negative) from `account`.
    fn withdraw(&self, account: Uuid, currency: &str, amount: f64) -> Result<Outcome>;
    /// Moves `amount` from `from` to `to` at once; `None` (the default): the host withdraws
    /// and deposits, and pays the withdrawal back when the deposit fails.
    fn transfer(
        &self,
        from: Uuid,
        to: Uuid,
        currency: &str,
        amount: f64,
    ) -> Option<Result<Outcome>> {
        let _ = (from, to, currency, amount);
        None
    }
}

type EconomyBox = Box<dyn EconomyProvider>;

fn economy_of<'a>(user: *mut c_void) -> &'a dyn EconomyProvider {
    // SAFETY: `user` is the box `register_economy` made; it lives while the host calls it.
    unsafe { &**user.cast::<EconomyBox>() }
}

/// Becomes an economy provider; replaces this plugin's earlier one.
pub fn register_economy(priority: ServicePriority, provider: impl EconomyProvider) -> Result<()> {
    unsafe extern "C" fn has_account(user: *mut c_void, account: Uuid, out: *mut u32) -> Status {
        guard(|| {
            // SAFETY: the host's output is valid for the call.
            let Some(out) = (unsafe { out.as_mut() }) else {
                return status::INVALID_ARGUMENT;
            };
            *out = u32::from(economy_of(user).has_account(account));
            status::OK
        })
    }
    unsafe extern "C" fn create_account(user: *mut c_void, account: Uuid) -> Status {
        guard(|| match economy_of(user).create_account(account) {
            Ok(()) => status::OK,
            Err(e) => e.status(),
        })
    }
    unsafe extern "C" fn balance(
        user: *mut c_void,
        account: Uuid,
        currency: Str,
        out: *mut f64,
    ) -> Status {
        guard(|| {
            // SAFETY: the host's arguments are valid for the call.
            let (currency, out) = unsafe { (str(currency), out.as_mut()) };
            let Some(out) = out else {
                return status::INVALID_ARGUMENT;
            };
            match economy_of(user).balance(account, currency) {
                Ok(b) => {
                    *out = b;
                    status::OK
                }
                Err(e) => e.status(),
            }
        })
    }
    unsafe extern "C" fn change(
        user: *mut c_void,
        kind: u32,
        account: Uuid,
        other: Uuid,
        currency: Str,
        amount: f64,
        result: *mut EconomyResult,
    ) -> Status {
        guard(|| {
            // SAFETY: the host's arguments are valid for the call.
            let (currency, result) = unsafe { (str(currency), result.as_mut()) };
            let Some(result) = result else {
                return status::INVALID_ARGUMENT;
            };
            let economy = economy_of(user);
            let outcome = match kind {
                economy_change::DEPOSIT => economy.deposit(account, currency, amount),
                economy_change::WITHDRAW => economy.withdraw(account, currency, amount),
                economy_change::TRANSFER => {
                    match economy.transfer(account, other, currency, amount) {
                        Some(outcome) => outcome,
                        None => return status::UNSUPPORTED,
                    }
                }
                _ => return status::UNSUPPORTED,
            };
            match outcome {
                Ok(outcome) => {
                    *result = outcome.to_raw();
                    status::OK
                }
                Err(e) => e.status(),
            }
        })
    }
    unsafe extern "C" fn text(
        user: *mut c_void,
        kind: u32,
        currency: Str,
        amount: f64,
        out: *const ByteSink,
    ) -> Status {
        guard(|| {
            // SAFETY: the host's string is valid for the call.
            let currency = unsafe { str(currency) };
            let economy = economy_of(user);
            let text = match kind {
                economy_text::NAME => economy.name(),
                economy_text::CURRENCY_SINGULAR => economy.currency_name(currency, false),
                economy_text::CURRENCY_PLURAL => economy.currency_name(currency, true),
                economy_text::FORMAT => economy.format(currency, amount),
                _ => return status::UNSUPPORTED,
            };
            write(out, &text)
        })
    }
    let digits = provider.fractional_digits();
    let user: *mut EconomyBox = Box::into_raw(Box::new(Box::new(provider)));
    let spec = EconomySpec {
        size: abi::size_of::<EconomySpec>(),
        priority: priority.raw(),
        fractional_digits: digits,
        user: user.cast(),
        drop: Some(drop_box::<EconomyBox>),
        has_account,
        create_account,
        balance,
        change,
        text,
    };
    let result = raw::services::economy_register(&spec);
    if result.is_err() {
        // SAFETY: refused: the host never frees it, so it is still this call's.
        drop(unsafe { Box::from_raw(user) });
    }
    result
}

/// Removes this plugin's economy provider.
pub fn unregister_economy() -> Result<()> {
    raw::services::economy_unregister()
}

/// The server's economy: the provider of the highest priority. Amounts of the default
/// currency take the empty currency name.
#[derive(Debug)]
pub struct Economy;

impl Economy {
    /// Whether an economy is provided.
    pub fn available() -> bool {
        Economy::name().is_ok()
    }

    /// The economy's name.
    pub fn name() -> Result<String> {
        raw::services::economy_text(economy_text::NAME, "", 0.0)
    }

    /// Digits after the decimal point amounts have; -1: any.
    pub fn fractional_digits() -> Result<i32> {
        raw::services::economy_digits()
    }

    /// The name of one or several units of a currency.
    pub fn currency_name(currency: &str, plural: bool) -> Result<String> {
        let kind = if plural {
            economy_text::CURRENCY_PLURAL
        } else {
            economy_text::CURRENCY_SINGULAR
        };
        raw::services::economy_text(kind, currency, 0.0)
    }

    /// An amount formatted for players.
    pub fn format(currency: &str, amount: f64) -> Result<String> {
        raw::services::economy_text(economy_text::FORMAT, currency, amount)
    }

    /// Whether `account` has an account.
    pub fn has_account(account: Uuid) -> Result<bool> {
        raw::services::economy_has_account(account)
    }

    /// Creates the account of `account`.
    pub fn create_account(account: Uuid) -> Result<()> {
        raw::services::economy_create_account(account)
    }

    /// The balance of `account`.
    pub fn balance(account: Uuid, currency: &str) -> Result<f64> {
        raw::services::economy_balance(account, currency)
    }

    /// Adds `amount` to `account`.
    pub fn deposit(account: Uuid, currency: &str, amount: f64) -> Result<Outcome> {
        Economy::change(economy_change::DEPOSIT, account, account, currency, amount)
    }

    /// Takes `amount` from `account`.
    pub fn withdraw(account: Uuid, currency: &str, amount: f64) -> Result<Outcome> {
        Economy::change(economy_change::WITHDRAW, account, account, currency, amount)
    }

    /// Moves `amount` from `from` to `to`; the outcome's balance is that of `from`.
    pub fn transfer(from: Uuid, to: Uuid, currency: &str, amount: f64) -> Result<Outcome> {
        Economy::change(economy_change::TRANSFER, from, to, currency, amount)
    }

    fn change(
        kind: u32,
        account: Uuid,
        other: Uuid,
        currency: &str,
        amount: f64,
    ) -> Result<Outcome> {
        raw::services::economy_change(kind, account, other, currency, amount)
            .map(|r| Outcome::from_raw(&r))
    }
}

// Groups.

/// A value of a player or a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupValue<'a> {
    /// A player's primary group.
    PrimaryGroup,
    /// The chat prefix.
    Prefix,
    /// The chat suffix.
    Suffix,
    /// The meta value with this key.
    Meta(&'a str),
}

impl<'a> GroupValue<'a> {
    fn raw(self) -> (u32, &'a str) {
        match self {
            Self::PrimaryGroup => (group_value::PRIMARY_GROUP, ""),
            Self::Prefix => (group_value::PREFIX, ""),
            Self::Suffix => (group_value::SUFFIX, ""),
            Self::Meta(key) => (group_value::META, key),
        }
    }
}

/// Whose value: a player's or a group's.
#[derive(Clone, Copy, Debug)]
pub enum Holder<'a> {
    /// A player.
    Player(Uuid),
    /// A group by name.
    Group(&'a str),
}

/// Groups of players, their prefixes, suffixes and meta values. It adds to the permission
/// provider ([`crate::slots::permission_provider`]), which still answers permission checks.
/// Called from any thread, also several at once: answer from memory. `world` names the world
/// values apply in; empty: everywhere.
pub trait GroupsProvider: Send + Sync + 'static {
    /// The groups of `player`, its primary group first.
    fn groups(&self, player: Uuid, world: &str) -> Vec<String>;
    /// Every group.
    fn all_groups(&self) -> Vec<String>;
    /// A value of a player or group; `None` when it has none.
    fn value(&self, holder: Holder<'_>, world: &str, value: GroupValue<'_>) -> Option<String>;
}

type GroupsBox = Box<dyn GroupsProvider>;

/// Becomes a groups provider; replaces this plugin's earlier one. Report changes with
/// [`groups_changed`].
pub fn register_groups(priority: ServicePriority, provider: impl GroupsProvider) -> Result<()> {
    unsafe extern "C" fn list(
        user: *mut c_void,
        player: *const Uuid,
        world: Str,
        out: *const ListSink<Str>,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the provider; the arguments are valid for the call.
            let (groups, player, world, out) = unsafe {
                (
                    &**user.cast::<GroupsBox>(),
                    player.as_ref().copied(),
                    str(world),
                    out.as_ref(),
                )
            };
            let Some(out) = out else {
                return status::INVALID_ARGUMENT;
            };
            let names = match player {
                Some(player) => groups.groups(player, world),
                None => groups.all_groups(),
            };
            for name in &names {
                let name = Str::new(name);
                // SAFETY: the host's sink is valid for the call and copies the string.
                unsafe { (out.push)(out.state, &raw const name) };
            }
            status::OK
        })
    }
    unsafe extern "C" fn value(
        user: *mut c_void,
        player: *const Uuid,
        group: Str,
        world: Str,
        kind: u32,
        key: Str,
        out: *const ByteSink,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the provider; the arguments are valid for the call.
            let (groups, player, group, world, key) = unsafe {
                (
                    &**user.cast::<GroupsBox>(),
                    player.as_ref().copied(),
                    str(group),
                    str(world),
                    str(key),
                )
            };
            let holder = player.map_or(Holder::Group(group), Holder::Player);
            let value = match kind {
                group_value::PRIMARY_GROUP => GroupValue::PrimaryGroup,
                group_value::PREFIX => GroupValue::Prefix,
                group_value::SUFFIX => GroupValue::Suffix,
                group_value::META => GroupValue::Meta(key),
                _ => return status::UNSUPPORTED,
            };
            match groups.value(holder, world, value) {
                Some(text) => write(out, &text),
                None => status::NOT_FOUND,
            }
        })
    }
    let user: *mut GroupsBox = Box::into_raw(Box::new(Box::new(provider)));
    let spec = GroupsSpec {
        size: abi::size_of::<GroupsSpec>(),
        priority: priority.raw(),
        user: user.cast(),
        drop: Some(drop_box::<GroupsBox>),
        list,
        value,
    };
    let result = raw::services::groups_register(&spec);
    if result.is_err() {
        // SAFETY: refused: the host never frees it, so it is still this call's.
        drop(unsafe { Box::from_raw(user) });
    }
    result
}

/// Removes this plugin's groups provider.
pub fn unregister_groups() -> Result<()> {
    raw::services::groups_unregister()
}

/// Tells the listeners that the groups or meta of a player (or a group; `Holder::Group("")`:
/// of anyone) changed. Only for a plugin with a groups provider.
pub fn groups_changed(holder: Holder<'_>) -> Result<()> {
    match holder {
        Holder::Player(player) => raw::services::groups_changed(Some(&player), ""),
        Holder::Group(group) => raw::services::groups_changed(None, group),
    }
}

type ChangedBox = Box<dyn Fn(Holder<'_>) + Send + Sync>;

/// Calls `f` when the groups or meta of a player or group change, on the thread that reports
/// it (any thread).
pub fn on_groups_changed(f: impl Fn(Holder<'_>) + Send + Sync + 'static) -> Result<()> {
    unsafe extern "C" fn changed(user: *mut c_void, player: *const Uuid, group: Str) {
        let _ = guard(|| {
            // SAFETY: `user` is the listener; the arguments are valid for the call.
            let (f, player, group) = unsafe {
                (
                    &*user.cast::<ChangedBox>(),
                    player.as_ref().copied(),
                    str(group),
                )
            };
            f(player.map_or(Holder::Group(group), Holder::Player));
            status::OK
        });
    }
    let user: *mut ChangedBox = Box::into_raw(Box::new(Box::new(f)));
    let listener = GroupsListener {
        size: abi::size_of::<GroupsListener>(),
        user: user.cast(),
        drop: Some(drop_box::<ChangedBox>),
        changed,
    };
    let result = raw::services::groups_listen(&listener);
    if result.is_err() {
        // SAFETY: refused: the host never frees it, so it is still this call's.
        drop(unsafe { Box::from_raw(user) });
    }
    result
}

/// The server's groups: the provider of the highest priority.
#[derive(Debug)]
pub struct Groups;

impl Groups {
    /// The groups of `player` in `world` (empty: everywhere), its primary group first.
    pub fn of(player: Uuid, world: &str) -> Result<Vec<String>> {
        let mut out = Vec::new();
        raw::services::groups_list(Some(&player), world, &mut |s| {
            // SAFETY: the host's string is valid during the push.
            out.push(unsafe { str(*s) }.to_owned());
        })?;
        Ok(out)
    }

    /// Every group.
    pub fn all() -> Result<Vec<String>> {
        let mut out = Vec::new();
        raw::services::groups_list(None, "", &mut |s| {
            // SAFETY: the host's string is valid during the push.
            out.push(unsafe { str(*s) }.to_owned());
        })?;
        Ok(out)
    }

    /// A value of a player or group in `world` (empty: everywhere); `None` when it has none.
    pub fn value(holder: Holder<'_>, world: &str, value: GroupValue<'_>) -> Result<Option<String>> {
        let (kind, key) = value.raw();
        let result = match holder {
            Holder::Player(player) => {
                raw::services::groups_value(Some(&player), "", world, kind, key)
            }
            Holder::Group(group) => raw::services::groups_value(None, group, world, kind, key),
        };
        optional(result)
    }

    /// The primary group of `player`.
    pub fn primary(player: Uuid) -> Result<Option<String>> {
        Groups::value(Holder::Player(player), "", GroupValue::PrimaryGroup)
    }

    /// The chat prefix of `player`.
    pub fn prefix(player: Uuid) -> Result<Option<String>> {
        Groups::value(Holder::Player(player), "", GroupValue::Prefix)
    }

    /// The chat suffix of `player`.
    pub fn suffix(player: Uuid) -> Result<Option<String>> {
        Groups::value(Holder::Player(player), "", GroupValue::Suffix)
    }

    /// The meta value `key` of `player`.
    pub fn meta(player: Uuid, key: &str) -> Result<Option<String>> {
        Groups::value(Holder::Player(player), "", GroupValue::Meta(key))
    }
}

// Protection.

/// What a protection query asks about.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    /// Placing a block.
    Place,
    /// Breaking a block.
    Break,
    /// Using a block (doors, buttons, containers).
    Interact,
    /// Damaging this entity, which stands at the position.
    Damage(Uuid),
    /// Entering the position.
    Enter,
}

/// A protection provider's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    /// The provider does not decide; the next one is asked.
    Abstain,
    /// Allowed.
    Allow,
    /// Denied.
    Deny,
}

/// Protection of places: asked by priority until one allows or denies. Called from any
/// thread, also several at once: answer from the provider's own data (it reads no world).
pub trait ProtectionProvider: Send + Sync + 'static {
    /// Whether `player` (`None`: no player, e.g. an explosion) may do `action` at `pos`.
    fn check(
        &self,
        player: Option<Uuid>,
        action: Action,
        world: World,
        pos: BlockPos,
    ) -> Protection;
}

type ProtectionBox = Box<dyn ProtectionProvider>;

/// Becomes a protection provider; replaces this plugin's earlier one.
pub fn register_protection(
    priority: ServicePriority,
    provider: impl ProtectionProvider,
) -> Result<()> {
    unsafe extern "C" fn check(
        user: *mut c_void,
        query: *const ProtectionQuery,
        out: *mut u32,
    ) -> Status {
        guard(|| {
            // SAFETY: `user` is the provider; the arguments are valid for the call.
            let (provider, query, out) = unsafe {
                (
                    &**user.cast::<ProtectionBox>(),
                    query.as_ref(),
                    out.as_mut(),
                )
            };
            let (Some(q), Some(out)) = (query, out) else {
                return status::INVALID_ARGUMENT;
            };
            let action = match q.action {
                protection_action::PLACE => Action::Place,
                protection_action::BREAK => Action::Break,
                protection_action::INTERACT => Action::Interact,
                protection_action::DAMAGE => Action::Damage(q.target),
                protection_action::ENTER => Action::Enter,
                _ => return status::UNSUPPORTED,
            };
            let player = (q.player.to_u128() != 0).then_some(q.player);
            *out = match provider.check(player, action, World(q.world), q.pos) {
                Protection::Abstain => protection_answer::ABSTAIN,
                Protection::Allow => protection_answer::ALLOW,
                Protection::Deny => protection_answer::DENY,
            };
            status::OK
        })
    }
    let user: *mut ProtectionBox = Box::into_raw(Box::new(Box::new(provider)));
    let spec = ProtectionSpec {
        size: abi::size_of::<ProtectionSpec>(),
        priority: priority.raw(),
        user: user.cast(),
        drop: Some(drop_box::<ProtectionBox>),
        check,
    };
    let result = raw::services::protection_register(&spec);
    if result.is_err() {
        // SAFETY: refused: the host never frees it, so it is still this call's.
        drop(unsafe { Box::from_raw(user) });
    }
    result
}

/// Removes this plugin's protection provider.
pub fn unregister_protection() -> Result<()> {
    raw::services::protection_unregister()
}

/// Whether `player` (`None`: no player) may do `action` at `pos`: allowed unless a provider
/// denies before one allows; also allowed without providers.
pub fn may(player: Option<Uuid>, action: Action, world: World, pos: BlockPos) -> Result<bool> {
    let zero = Uuid::from_u128(0);
    let (action, target) = match action {
        Action::Place => (protection_action::PLACE, zero),
        Action::Break => (protection_action::BREAK, zero),
        Action::Interact => (protection_action::INTERACT, zero),
        Action::Damage(target) => (protection_action::DAMAGE, target),
        Action::Enter => (protection_action::ENTER, zero),
    };
    raw::services::may(&ProtectionQuery {
        size: abi::size_of::<ProtectionQuery>(),
        action,
        player: player.unwrap_or(zero),
        world: world.0,
        pos,
        target,
    })
}

/// A registered provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderInfo {
    /// The id of the plugin that provides it.
    pub plugin: String,
    /// Its priority.
    pub priority: ServicePriority,
    /// The namespace of a placeholder provider; empty otherwise.
    pub name: String,
}

/// The contracts of [`providers`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Contract {
    /// Placeholders.
    Placeholders,
    /// The economy.
    Economy,
    /// Groups.
    Groups,
    /// Protection.
    Protection,
}

/// The providers of a contract, the one that answers first.
pub fn providers(of: Contract) -> Result<Vec<ProviderInfo>> {
    let which = match of {
        Contract::Placeholders => contract::PLACEHOLDERS,
        Contract::Economy => contract::ECONOMY,
        Contract::Groups => contract::GROUPS,
        Contract::Protection => contract::PROTECTION,
    };
    let mut out = Vec::new();
    raw::services::providers(which, &mut |p| {
        // SAFETY: the host's strings are valid during the push.
        let (plugin, name) = unsafe { (str(p.plugin), str(p.name)) };
        out.push(ProviderInfo {
            plugin: plugin.to_owned(),
            priority: match p.priority {
                service_priority::LOWEST => ServicePriority::Lowest,
                service_priority::LOW => ServicePriority::Low,
                service_priority::HIGH => ServicePriority::High,
                service_priority::HIGHEST => ServicePriority::Highest,
                _ => ServicePriority::Normal,
            },
            name: name.to_owned(),
        });
    })?;
    Ok(out)
}
