//! `hybrid.services`: standard contracts plugins offer each other: placeholders, an economy,
//! groups with their meta, and protection. A provider registers a record of functions with a
//! [`service_priority`]; a consumer calls the host, which asks the provider of the highest
//! priority (of equal priorities the later registration), as Bukkit's services manager orders
//! them. A provider registered in `load` answers from then on, also before its plugin's
//! `enable`; a plugin's providers and listeners go away when it is disabled.
//!
//! The contracts are passive: nothing runs until a consumer calls, and nothing holds a server
//! awake. Providers answer from their own data: every provider function may be called from any
//! thread, also from several at once, and reads no world. A provider that is slow to answer
//! slows the caller (a tick, when a handler asks): answer from memory.

use super::prelude::*;

decl! {
    types {
        /// Writes the value of a placeholder of the provider's namespace to `out`: `params` is
        /// what follows `<namespace>_` (`%<namespace>_<params>%`, empty for `%<namespace>%`),
        /// `player` the player it is resolved for, null without one.
        /// [`status::NOT_FOUND`]: no such placeholder (the text stays as it is).
        pub type PlaceholderFn = unsafe extern "C" fn(
            user: *mut c_void,
            player: *const Uuid,
            params: Str,
            out: *const ByteSink,
        ) -> Status;
        /// Writes whether `account` has an account to `out`.
        pub type EconomyHasFn =
            unsafe extern "C" fn(user: *mut c_void, account: Uuid, out: *mut Bool) -> Status;
        /// Creates the account of `account`; [`status::OK`] also when it exists.
        pub type EconomyCreateFn = unsafe extern "C" fn(user: *mut c_void, account: Uuid) -> Status;
        /// Writes the balance of `account` in `currency` (empty: the default currency) to
        /// `out`; [`status::NOT_FOUND`] without an account.
        pub type EconomyBalanceFn = unsafe extern "C" fn(
            user: *mut c_void,
            account: Uuid,
            currency: Str,
            out: *mut f64,
        ) -> Status;
        /// Changes balances (`kind`, one of [`economy_change`]; `other` receives a transfer)
        /// and writes the outcome to `result`. [`status::OK`] also for a refused change (its
        /// [`EconomyResult::reason`] says why); [`status::UNSUPPORTED`] for a kind the provider
        /// does not offer.
        pub type EconomyChangeFn = unsafe extern "C" fn(
            user: *mut c_void,
            kind: u32,
            account: Uuid,
            other: Uuid,
            currency: Str,
            amount: f64,
            result: *mut EconomyResult,
        ) -> Status;
        /// Writes a text (`kind`, one of [`economy_text`]) to `out`: `amount` is read by
        /// [`economy_text::FORMAT`], `currency` (empty: the default) by every kind but
        /// [`economy_text::NAME`].
        pub type EconomyTextFn = unsafe extern "C" fn(
            user: *mut c_void,
            kind: u32,
            currency: Str,
            amount: f64,
            out: *const ByteSink,
        ) -> Status;
        /// Pushes the groups of `player` to `out`, its primary group first; with a null
        /// `player` every group. `world` names the world they apply in, empty: everywhere.
        pub type GroupsListFn = unsafe extern "C" fn(
            user: *mut c_void,
            player: *const Uuid,
            world: Str,
            out: *const ListSink<Str>,
        ) -> Status;
        /// Writes a value (`kind`, one of [`group_value`]; `key` names a meta value) of
        /// `player`, or with a null `player` of the group `group`, to `out`.
        /// [`status::NOT_FOUND`]: it has none.
        pub type GroupsValueFn = unsafe extern "C" fn(
            user: *mut c_void,
            player: *const Uuid,
            group: Str,
            world: Str,
            kind: u32,
            key: Str,
            out: *const ByteSink,
        ) -> Status;
        /// The groups or meta of `player` changed; with a null `player` those of the group
        /// `group`, with an empty `group` too: of anyone.
        pub type GroupsChangedFn =
            unsafe extern "C" fn(user: *mut c_void, player: *const Uuid, group: Str);
        /// Answers a protection query: writes one of [`protection_answer`] to `out`.
        pub type ProtectionFn = unsafe extern "C" fn(
            user: *mut c_void,
            query: *const ProtectionQuery,
            out: *mut u32,
        ) -> Status;
    }
    consts {
        /// The order of providers of a contract, as Bukkit's `ServicePriority`: the highest
        /// answers.
        pub mod service_priority: u32 {
            /// Asked last.
            LOWEST = 0,
            /// Below normal.
            LOW = 1,
            /// The usual priority.
            NORMAL = 2,
            /// Above normal.
            HIGH = 3,
            /// Asked first.
            HIGHEST = 4,
        }
        /// The contracts ([`ServiceProvider::contract`]).
        pub mod contract: u32 {
            /// Placeholders in texts.
            PLACEHOLDERS = 1,
            /// An economy.
            ECONOMY = 2,
            /// Groups and their meta.
            GROUPS = 3,
            /// Protection of places.
            PROTECTION = 4,
            /// Audio for the players of a voice chat (`hybrid.audio`; since 1.1).
            AUDIO = 5,
        }
        /// Flags of `placeholder_resolve`.
        pub mod placeholder_flag: u32 {
            /// Placeholders in braces, `{<namespace>_<params>}`, instead of percent signs.
            BRACKETS = 1,
        }
        /// Balance changes.
        pub mod economy_change: u32 {
            /// Adds `amount` to `account`.
            DEPOSIT = 1,
            /// Takes `amount` from `account`.
            WITHDRAW = 2,
            /// Moves `amount` from `account` to `other`.
            TRANSFER = 3,
        }
        /// Why a balance change was refused ([`EconomyResult::reason`]).
        pub mod economy_reason: u32 {
            /// Done.
            SUCCESS = 0,
            /// The account has too little.
            INSUFFICIENT_FUNDS = 1,
            /// An account does not exist.
            NO_ACCOUNT = 2,
            /// The amount is negative or not a number.
            INVALID_AMOUNT = 3,
            /// A balance would pass the economy's limit.
            LIMIT = 4,
            /// Refused for another reason.
            FAILED = 5,
        }
        /// Texts of an economy.
        pub mod economy_text: u32 {
            /// The economy's name.
            NAME = 1,
            /// The name of one unit of the currency.
            CURRENCY_SINGULAR = 2,
            /// The name of several units of the currency.
            CURRENCY_PLURAL = 3,
            /// `amount` formatted for players, e.g. `$1,250.00`.
            FORMAT = 4,
        }
        /// Values of a player or group.
        pub mod group_value: u32 {
            /// The player's primary group.
            PRIMARY_GROUP = 1,
            /// The chat prefix.
            PREFIX = 2,
            /// The chat suffix.
            SUFFIX = 3,
            /// The meta value named `key`.
            META = 4,
        }
        /// What a protection query asks about ([`ProtectionQuery::action`]).
        pub mod protection_action: u32 {
            /// Placing a block at the position.
            PLACE = 1,
            /// Breaking the block at the position.
            BREAK = 2,
            /// Using the block at the position (doors, buttons, containers).
            INTERACT = 3,
            /// Damaging `target`, which stands at the position.
            DAMAGE = 4,
            /// Entering the position.
            ENTER = 5,
        }
        /// A protection provider's answer.
        pub mod protection_answer: u32 {
            /// The provider does not decide; the next provider is asked.
            ABSTAIN = 0,
            /// Allowed.
            ALLOW = 1,
            /// Denied.
            DENY = 2,
        }
    }
    structs {
        /// A placeholder namespace.
        pub struct PlaceholderSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`service_priority`].
            pub priority: u32,
            /// The namespace: 1 to 64 bytes of ASCII letters, digits, `-` and `.`, compared
            /// without case (`%<namespace>_<params>%`).
            pub namespace: Str,
            /// Passed to `resolve`.
            pub user: *mut c_void,
            /// Frees `user` when the namespace goes away; null: nothing to free.
            pub drop: Option<DropFn>,
            /// Resolves a placeholder.
            pub resolve: PlaceholderFn,
        }
        /// An economy provider.
        pub struct EconomySpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`service_priority`].
            pub priority: u32,
            /// Digits after the decimal point amounts have; -1: any.
            pub fractional_digits: i32,
            /// Passed to every function.
            pub user: *mut c_void,
            /// Frees `user` when the provider goes away; null: nothing to free.
            pub drop: Option<DropFn>,
            /// Whether an account exists.
            pub has_account: EconomyHasFn,
            /// Creates an account.
            pub create_account: EconomyCreateFn,
            /// A balance.
            pub balance: EconomyBalanceFn,
            /// Changes balances.
            pub change: EconomyChangeFn,
            /// The economy's texts.
            pub text: EconomyTextFn,
        }
        /// The outcome of a balance change.
        pub struct EconomyResult {
            /// Size of this record in bytes (set by the host).
            pub size: u32,
            /// One of [`economy_reason`].
            pub reason: u32,
            /// The balance of `account` afterwards; NaN when unknown.
            pub balance: f64,
        }
        /// A groups provider: groups, prefixes, suffixes and meta values of players and groups.
        /// It adds to the permission provider of `hybrid.slots`, which still answers
        /// permission checks.
        pub struct GroupsSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`service_priority`].
            pub priority: u32,
            /// Passed to every function.
            pub user: *mut c_void,
            /// Frees `user` when the provider goes away; null: nothing to free.
            pub drop: Option<DropFn>,
            /// Lists groups.
            pub list: GroupsListFn,
            /// A value.
            pub value: GroupsValueFn,
        }
        /// A listener for changes of groups and meta (`groups_changed`).
        pub struct GroupsListener {
            /// Size of this record in bytes.
            pub size: u32,
            /// Passed to `changed`.
            pub user: *mut c_void,
            /// Frees `user` when the listener goes away; null: nothing to free.
            pub drop: Option<DropFn>,
            /// Called on the thread that reports the change.
            pub changed: GroupsChangedFn,
        }
        /// A protection query.
        pub struct ProtectionQuery {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`protection_action`].
            pub action: u32,
            /// The player who acts; all zero for none (a machine, an explosion).
            pub player: Uuid,
            /// The world.
            pub world: WorldHandle,
            /// The block position.
            pub pos: BlockPos,
            /// The entity a [`protection_action::DAMAGE`] hits; all zero otherwise.
            pub target: Uuid,
        }
        /// A protection provider.
        pub struct ProtectionSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`service_priority`].
            pub priority: u32,
            /// Passed to `check`.
            pub user: *mut c_void,
            /// Frees `user` when the provider goes away; null: nothing to free.
            pub drop: Option<DropFn>,
            /// Answers a query.
            pub check: ProtectionFn,
        }
        /// A registered provider (`providers`).
        pub struct ServiceProvider {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`contract`].
            pub contract: u32,
            /// One of [`service_priority`].
            pub priority: u32,
            /// The id of the plugin that provides it.
            pub plugin: Str,
            /// The namespace of a placeholder provider; empty for the other contracts.
            pub name: Str,
        }
    }
}

output_by_pointer!(EconomyResult);

interface! {
    /// Standard contracts between plugins: placeholders, economy, groups, protection.
    pub interface Services = "hybrid.services" (1, 1), export hybrid_services {
        /// Registers a placeholder namespace; replaces the plugin's earlier provider of it.
        fn placeholder_register(plugin: PluginId, spec: In<PlaceholderSpec>) [host];
        /// Removes the plugin's provider of a namespace.
        fn placeholder_unregister(plugin: PluginId, namespace: Str) [host];
        /// Replaces the placeholders in `text` (`%<namespace>_<params>%`, with
        /// [`placeholder_flag::BRACKETS`] `{<namespace>_<params>}`) for `player` (null: none).
        /// Placeholders nobody resolves stay as they are.
        fn placeholder_resolve(plugin: PluginId, player: Opt<Uuid>, text: Str, flags: u32) -> Str [host];
        /// The value of one placeholder; [`status::NOT_FOUND`] when nobody resolves it.
        fn placeholder_value(plugin: PluginId, namespace: Str, params: Str, player: Opt<Uuid>) -> Str [host];
        /// Becomes an economy provider; replaces the plugin's earlier one.
        fn economy_register(plugin: PluginId, spec: In<EconomySpec>) [host];
        /// Removes the plugin's economy provider.
        fn economy_unregister(plugin: PluginId) [host];
        /// Whether `account` has an account. [`status::NOT_FOUND`] for every economy call
        /// without a provider.
        fn economy_has_account(plugin: PluginId, account: Uuid) -> Bool [host];
        /// Creates the account of `account`.
        fn economy_create_account(plugin: PluginId, account: Uuid) [host];
        /// The balance of `account` in `currency` (empty: the default currency).
        fn economy_balance(plugin: PluginId, account: Uuid, currency: Str) -> f64 [host];
        /// Changes balances (one of [`economy_change`]; `other` receives a transfer). A
        /// negative or non-finite amount is refused with [`economy_reason::INVALID_AMOUNT`].
        /// A provider without its own transfer gets a withdrawal and a deposit; when the
        /// deposit fails, the withdrawal is paid back.
        fn economy_change(plugin: PluginId, kind: u32, account: Uuid, other: Uuid, currency: Str, amount: f64) -> EconomyResult [host];
        /// A text of the economy (one of [`economy_text`]).
        fn economy_text(plugin: PluginId, kind: u32, currency: Str, amount: f64) -> Str [host];
        /// Digits after the decimal point amounts have; -1: any.
        fn economy_digits(plugin: PluginId) -> i32 [host];
        /// Becomes a groups provider; replaces the plugin's earlier one.
        fn groups_register(plugin: PluginId, spec: In<GroupsSpec>) [host];
        /// Removes the plugin's groups provider.
        fn groups_unregister(plugin: PluginId) [host];
        /// The groups of `player` (primary first), with null every group, in `world` (empty:
        /// everywhere). [`status::NOT_FOUND`] for every groups call without a provider.
        fn groups_list(plugin: PluginId, player: Opt<Uuid>, world: Str) -> Each<Str> [host];
        /// A value (one of [`group_value`]) of `player`, with null of the group `group`.
        fn groups_value(plugin: PluginId, player: Opt<Uuid>, group: Str, world: Str, kind: u32, key: Str) -> Str [host];
        /// Adds a listener for changes of groups and meta.
        fn groups_listen(plugin: PluginId, listener: In<GroupsListener>) [host];
        /// Tells the listeners that the groups or meta of `player` (null: of the group
        /// `group`; empty too: of anyone) changed, on this thread. Only for a plugin with a
        /// groups provider ([`status::DENIED`] otherwise).
        fn groups_changed(plugin: PluginId, player: Opt<Uuid>, group: Str) [host];
        /// Becomes a protection provider; replaces the plugin's earlier one.
        fn protection_register(plugin: PluginId, spec: In<ProtectionSpec>) [host];
        /// Removes the plugin's protection provider.
        fn protection_unregister(plugin: PluginId) [host];
        /// Whether the query's action is allowed: the providers are asked by priority until one
        /// allows or denies; allowed when none decides (also without providers). A provider
        /// that fails denies.
        fn may(plugin: PluginId, query: In<ProtectionQuery>) -> Bool [host];
        /// The providers of a contract (one of [`contract`]), the one that answers first.
        fn providers(plugin: PluginId, contract: u32) -> Each<ServiceProvider> [host];
    }
}

unit!(Services);
