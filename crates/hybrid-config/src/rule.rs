//! Rule types: kinds, profiles, value types and the [`rules!`](crate::rules) catalogue macro.

use std::fmt;

/// What a rule is about. Decides how a deviation from Vanilla is judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Fixes a real security hole (crash, privilege escalation, resource exhaustion). Always on;
    /// only its limits are tunable.
    Security,
    /// A deterministic Vanilla mechanic that is commonly called an exploit (TNT duplication,
    /// headless pistons, …). Vanilla behaviour by default (decision D1).
    Exploit,
    /// A fix of a Vanilla bug that is not a security hole.
    Fix,
    /// A gameplay tunable (growth rates, despawn ranges, …).
    Gameplay,
    /// A performance deviation that changes observable behaviour (activation range, caps, …).
    Performance,
    /// A limit that Vanilla does not have but that does not change normal play.
    Limit,
    /// An operational setting without any effect on game behaviour (thread counts, watchdog).
    Setting,
}

/// A preset of rule values. The file selects one and overrides single keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Profile {
    /// Vanilla behaviour, as exact as possible. Deviates only for security.
    Vanilla,
    /// The default (#319, #1223): faster than Vanilla without changing anything players notice;
    /// redstone, farms and plugins keep working, known exploits are off.
    #[default]
    Balanced,
    /// Spigot's defaults.
    Spigot,
    /// `balanced` plus Hybrid's strongest optimizations that change Vanilla behaviour only a
    /// little (activation range, merge radii, spawn and despawn tuning, overload protection, ...).
    Performance,
    /// `performance` plus crowd mode (`performance.crowd`): far players move less smoothly and
    /// each player sees only the nearest players, so thousands fit into one place.
    Crowd,
}

/// Profile names that were renamed or removed, with the profile that has their values now.
/// A `hybrid.toml` that still selects one is rewritten on the next start; the variable
/// `HYBRID_PROFILE` is still accepted with a warning.
pub const RETIRED_PROFILES: &[(&str, Profile)] = &[
    // Renamed (#1223): not a copy of Paper's defaults, but Hybrid's balanced default.
    ("paper", Profile::Balanced),
    // Removed (#1223): it had Vanilla's value for every rule.
    ("technical", Profile::Vanilla),
];

impl Profile {
    /// All profiles, in documentation order.
    pub const ALL: [Profile; 5] = [
        Profile::Vanilla,
        Profile::Balanced,
        Profile::Spigot,
        Profile::Performance,
        Profile::Crowd,
    ];

    /// The name used in `hybrid.toml`.
    pub fn name(self) -> &'static str {
        match self {
            Profile::Vanilla => "vanilla",
            Profile::Balanced => "balanced",
            Profile::Spigot => "spigot",
            Profile::Performance => "performance",
            Profile::Crowd => "crowd",
        }
    }

    /// One line on how the profile behaves, for the startup log.
    pub fn summary(self) -> &'static str {
        match self {
            Profile::Vanilla => "reproduces Vanilla behaviour as exactly as possible",
            Profile::Balanced => "faster than Vanilla without changing anything players notice",
            Profile::Spigot => "behaves like a default Spigot server",
            Profile::Performance => {
                "balanced plus Hybrid's strongest optimizations, deviates a little from Vanilla"
            }
            Profile::Crowd => "performance plus crowd mode for very many players in one place",
        }
    }

    /// Parses a profile name (case-insensitive). Retired names are not accepted here, see
    /// [`Profile::retired`].
    pub fn parse(name: &str) -> Option<Profile> {
        Profile::ALL
            .into_iter()
            .find(|p| p.name().eq_ignore_ascii_case(name.trim()))
    }

    /// The profile that replaced the retired name `name` ([`RETIRED_PROFILES`]).
    pub fn retired(name: &str) -> Option<Profile> {
        RETIRED_PROFILES
            .iter()
            .find(|(old, _)| old.eq_ignore_ascii_case(name.trim()))
            .map(|&(_, profile)| profile)
    }

    /// Parses a profile name like [`Profile::parse`], also accepting a retired name.
    pub fn parse_or_retired(name: &str) -> Option<Profile> {
        Profile::parse(name).or_else(|| Profile::retired(name))
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The type of a rule's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    /// `true` or `false`.
    Bool,
    /// An integer.
    Integer,
    /// A number, integer or decimal.
    Number,
    /// A string.
    Text,
}

/// The accepted form of a rule's value, for documentation and generated configuration panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueShape {
    /// The type of a set value.
    pub ty: ValueType,
    /// A word accepted instead of a value (`vanilla`, `disabled`).
    pub keyword: Option<&'static str>,
    /// The complete set of accepted values, if it is fixed (enumerations); empty otherwise.
    pub choices: &'static [&'static str],
}

impl ValueShape {
    const fn of(ty: ValueType) -> ValueShape {
        ValueShape {
            ty,
            keyword: None,
            choices: &[],
        }
    }

    const fn one_of(choices: &'static [&'static str]) -> ValueShape {
        ValueShape {
            ty: ValueType::Text,
            keyword: None,
            choices,
        }
    }
}

/// Static description of one rule, generated by [`rules!`](crate::rules).
#[derive(Clone, Copy, Debug)]
pub struct RuleInfo {
    /// Full dotted TOML key, e.g. `performance.threads.compute`.
    pub key: &'static str,
    /// The TOML table of the rule, e.g. `performance.threads`.
    pub group: &'static str,
    /// The key inside its table, e.g. `compute`.
    pub name: &'static str,
    /// What the rule is about.
    pub kind: Kind,
    /// The accepted form of the value.
    pub value: ValueShape,
    /// Inclusive range of numeric values, if the rule has one.
    pub range: Option<(f64, f64)>,
    /// A change only takes effect after a restart; all other rules are hot-reloadable.
    pub restart: bool,
    /// The value is a secret (a password or shared key): logs show `<redacted>` instead.
    pub secret: bool,
    /// The documentation comment of the rule, one line per doc line.
    pub doc: &'static str,
}

impl RuleInfo {
    /// `value` as it may appear in a log: `<redacted>` for a secret rule.
    pub fn loggable(&self, value: &toml::Value) -> String {
        if self.secret {
            "<redacted>".to_owned()
        } else {
            value.to_string()
        }
    }

    /// An error about a value of this rule as it may appear in a log: without the value for a
    /// secret rule (the messages name the value they reject).
    pub fn redact_error(&self, error: String) -> String {
        if self.secret {
            "the value (<redacted>) is not valid for this rule".to_owned()
        } else {
            error
        }
    }

    /// Checks a value against the rule's range.
    pub fn check_range(&self, value: Option<f64>) -> Result<(), String> {
        match (self.range, value) {
            (Some((min, max)), Some(v)) if v < min || v > max => {
                Err(format!("{v} is out of range ({min}..={max})"))
            }
            _ => Ok(()),
        }
    }
}

/// A rule set generated by [`rules!`](crate::rules).
pub trait RuleSet: Clone + fmt::Debug + Send + Sync + 'static {
    /// Every rule of the set, in declaration order.
    const RULES: &'static [RuleInfo];

    /// The values of a profile.
    fn for_profile(profile: Profile) -> Self;

    /// Sets one rule by its dotted key. `Ok(false)` if the key is not part of this set.
    fn set(&mut self, key: &str, value: &toml::Value) -> Result<bool, String>;

    /// The current value of one rule by its dotted key.
    fn get(&self, key: &str) -> Option<toml::Value>;
}

/// A type that can be the value of a rule.
pub trait RuleValue: Sized {
    /// The accepted form of the value.
    const SHAPE: ValueShape;
    /// Parses the value from TOML.
    fn from_toml(value: &toml::Value) -> Result<Self, String>;
    /// Renders the value as TOML.
    fn to_toml(&self) -> toml::Value;
    /// The number to check against a rule's range, if the value is numeric.
    fn numeric(&self) -> Option<f64> {
        None
    }
}

impl RuleValue for bool {
    const SHAPE: ValueShape = ValueShape::of(ValueType::Bool);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        value
            .as_bool()
            .ok_or_else(|| format!("expected true or false, found {value}"))
    }
    fn to_toml(&self) -> toml::Value {
        toml::Value::Boolean(*self)
    }
}

macro_rules! integer_rule_value {
    ($($ty:ty),*) => {$(
        impl RuleValue for $ty {
            const SHAPE: ValueShape = ValueShape::of(ValueType::Integer);
            fn from_toml(value: &toml::Value) -> Result<Self, String> {
                let raw = value
                    .as_integer()
                    .ok_or_else(|| format!("expected an integer, found {value}"))?;
                <$ty>::try_from(raw).map_err(|_| {
                    format!("{raw} is out of range ({}..={})", <$ty>::MIN, <$ty>::MAX)
                })
            }
            fn to_toml(&self) -> toml::Value {
                toml::Value::Integer(i64::from(*self))
            }
            #[allow(
                clippy::cast_lossless,
                clippy::cast_precision_loss,
                reason = "one body for every integer type; the nearest double is the meant value"
            )]
            fn numeric(&self) -> Option<f64> {
                Some(*self as f64)
            }
        }
    )*};
}
integer_rule_value!(u8, u16, u32, i8, i16, i32, i64);

impl RuleValue for f64 {
    const SHAPE: ValueShape = ValueShape::of(ValueType::Number);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value {
            toml::Value::Float(f) => Ok(*f),
            #[allow(
                clippy::cast_precision_loss,
                reason = "an integer written for a number option means its nearest double"
            )]
            toml::Value::Integer(i) => Ok(*i as f64),
            _ => Err(format!("expected a number, found {value}")),
        }
    }
    fn to_toml(&self) -> toml::Value {
        toml::Value::Float(*self)
    }
    fn numeric(&self) -> Option<f64> {
        Some(*self)
    }
}

impl RuleValue for String {
    const SHAPE: ValueShape = ValueShape::of(ValueType::Text);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        value
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| format!("expected a string, found {value}"))
    }
    fn to_toml(&self) -> toml::Value {
        toml::Value::String(self.clone())
    }
}

/// A value that is either Vanilla's (written `"vanilla"`) or a custom one. Keeps Vanilla's
/// numbers out of config files and out of the catalogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum VanillaOr<T> {
    /// Vanilla's behaviour.
    #[default]
    Vanilla,
    /// A custom value.
    Value(T),
}

impl<T: Copy> VanillaOr<T> {
    /// The custom value, or `vanilla` for Vanilla's.
    pub fn or(self, vanilla: T) -> T {
        match self {
            VanillaOr::Vanilla => vanilla,
            VanillaOr::Value(v) => v,
        }
    }

    /// `vanilla` for Vanilla's value, else the custom value mapped by `f`.
    pub fn map_or<U>(self, vanilla: U, f: impl FnOnce(T) -> U) -> U {
        match self {
            VanillaOr::Vanilla => vanilla,
            VanillaOr::Value(v) => f(v),
        }
    }

    /// The custom value, `None` for Vanilla's.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Option<U> {
        match self {
            VanillaOr::Vanilla => None,
            VanillaOr::Value(v) => Some(f(v)),
        }
    }
}

impl<T: RuleValue> RuleValue for VanillaOr<T> {
    const SHAPE: ValueShape = ValueShape {
        ty: T::SHAPE.ty,
        keyword: Some("vanilla"),
        choices: &[],
    };
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str() {
            Some(s) if s.eq_ignore_ascii_case("vanilla") => Ok(VanillaOr::Vanilla),
            _ => T::from_toml(value)
                .map(VanillaOr::Value)
                .map_err(|e| format!("{e} (or \"vanilla\")")),
        }
    }
    fn to_toml(&self) -> toml::Value {
        match self {
            VanillaOr::Vanilla => toml::Value::String("vanilla".to_owned()),
            VanillaOr::Value(v) => v.to_toml(),
        }
    }
    fn numeric(&self) -> Option<f64> {
        match self {
            VanillaOr::Vanilla => None,
            VanillaOr::Value(v) => v.numeric(),
        }
    }
}

/// A value the server picks itself (written `"auto"`) or a fixed one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum AutoOr<T> {
    /// Picked by the server.
    #[default]
    Auto,
    /// This value.
    Value(T),
}

impl<T: Copy> AutoOr<T> {
    /// The fixed value, `None` for `auto`.
    pub fn get(self) -> Option<T> {
        match self {
            AutoOr::Auto => None,
            AutoOr::Value(v) => Some(v),
        }
    }
}

impl<T: RuleValue> RuleValue for AutoOr<T> {
    const SHAPE: ValueShape = ValueShape {
        ty: T::SHAPE.ty,
        keyword: Some("auto"),
        choices: &[],
    };
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str() {
            Some(s) if s.eq_ignore_ascii_case("auto") => Ok(AutoOr::Auto),
            _ => T::from_toml(value)
                .map(AutoOr::Value)
                .map_err(|e| format!("{e} (or \"auto\")")),
        }
    }
    fn to_toml(&self) -> toml::Value {
        match self {
            AutoOr::Auto => toml::Value::String("auto".to_owned()),
            AutoOr::Value(v) => v.to_toml(),
        }
    }
    fn numeric(&self) -> Option<f64> {
        match self {
            AutoOr::Auto => None,
            AutoOr::Value(v) => v.numeric(),
        }
    }
}

/// The folder layout of a world's dimensions (`storage.layout`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum StorageLayout {
    /// Vanilla's (also Paper's): every dimension in `<level>/dimensions/<namespace>/<path>`.
    #[default]
    Vanilla,
    /// Spigot's and CraftBukkit's: the nether in `<level>_nether/` and the end in
    /// `<level>_the_end/`, each with its own `dimensions/` tree.
    Spigot,
}

impl RuleValue for StorageLayout {
    const SHAPE: ValueShape = ValueShape::one_of(&["vanilla", "spigot"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str().map(str::trim) {
            Some(s) if s.eq_ignore_ascii_case("vanilla") => Ok(StorageLayout::Vanilla),
            Some(s) if s.eq_ignore_ascii_case("spigot") => Ok(StorageLayout::Spigot),
            _ => Err(format!("expected \"vanilla\" or \"spigot\", found {value}")),
        }
    }
    fn to_toml(&self) -> toml::Value {
        let name = match self {
            StorageLayout::Vanilla => "vanilla",
            StorageLayout::Spigot => "spigot",
        };
        toml::Value::String(name.to_owned())
    }
}

/// The redstone wire implementation (`performance.redstone.implementation`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum RedstoneImplementation {
    /// Vanilla's wire: tick-exact, with Vanilla's update order and redundant updates.
    #[default]
    Vanilla,
    /// An implementation after Alternate Current (MIT): every wire network is computed in one
    /// pass and each neighbour is updated at most once per change.
    AlternateCurrent,
}

impl RuleValue for RedstoneImplementation {
    const SHAPE: ValueShape = ValueShape::one_of(&["vanilla", "alternate-current"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str().map(str::trim) {
            Some(s) if s.eq_ignore_ascii_case("vanilla") => Ok(RedstoneImplementation::Vanilla),
            Some(s) if s.eq_ignore_ascii_case("alternate-current") => {
                Ok(RedstoneImplementation::AlternateCurrent)
            }
            _ => Err(format!(
                "expected \"vanilla\" or \"alternate-current\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        let name = match self {
            RedstoneImplementation::Vanilla => "vanilla",
            RedstoneImplementation::AlternateCurrent => "alternate-current",
        };
        toml::Value::String(name.to_owned())
    }
}

/// Which build loads the plugins (`plugins.runtime`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum PluginRuntime {
    /// The static build starts `hybrid-gnu` in its place when there are plugins (downloading
    /// it from its own release when it is missing; without it the server does not start).
    #[default]
    Auto,
    /// The static build always starts `hybrid-gnu`.
    Gnu,
    /// The static build never starts `hybrid-gnu`; plugins are not loaded.
    Static,
}

impl RuleValue for PluginRuntime {
    const SHAPE: ValueShape = ValueShape::one_of(&["auto", "gnu", "static"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str().map(str::trim) {
            Some(s) if s.eq_ignore_ascii_case("auto") => Ok(PluginRuntime::Auto),
            Some(s) if s.eq_ignore_ascii_case("gnu") => Ok(PluginRuntime::Gnu),
            Some(s) if s.eq_ignore_ascii_case("static") => Ok(PluginRuntime::Static),
            _ => Err(format!(
                "expected \"auto\", \"gnu\" or \"static\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        let name = match self {
            PluginRuntime::Auto => "auto",
            PluginRuntime::Gnu => "gnu",
            PluginRuntime::Static => "static",
        };
        toml::Value::String(name.to_owned())
    }
}

/// The format of the chunk, entity and POI files of a world (`storage.world-format`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum WorldFormat {
    /// Hybrid's own format (`.vwr`): smaller and faster; `hybrid export` writes Anvil.
    #[default]
    Hybrid,
    /// Vanilla's Anvil region files (`.mca`).
    Anvil,
}

impl RuleValue for WorldFormat {
    const SHAPE: ValueShape = ValueShape::one_of(&["hybrid", "anvil"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str().map(str::trim) {
            // `vanillite`: the name before the rename (#480).
            Some(s) if s.eq_ignore_ascii_case("hybrid") || s.eq_ignore_ascii_case("vanillite") => {
                Ok(WorldFormat::Hybrid)
            }
            Some(s) if s.eq_ignore_ascii_case("anvil") => Ok(WorldFormat::Anvil),
            _ => Err(format!("expected \"hybrid\" or \"anvil\", found {value}")),
        }
    }
    fn to_toml(&self) -> toml::Value {
        let name = match self {
            WorldFormat::Hybrid => "hybrid",
            WorldFormat::Anvil => "anvil",
        };
        toml::Value::String(name.to_owned())
    }
}

/// What a journal cut writes of the live entities and block entities
/// (`storage.journal-cut`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum JournalCut {
    /// Only the records whose items, inventories, chunk membership or riding changed since
    /// they were last written; save rounds between the ticks write the rest.
    #[default]
    Incremental,
    /// Every record, as before the incremental cut.
    Full,
}

impl RuleValue for JournalCut {
    const SHAPE: ValueShape = ValueShape::one_of(&["incremental", "full"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str().map(str::trim) {
            Some(s) if s.eq_ignore_ascii_case("incremental") => Ok(JournalCut::Incremental),
            Some(s) if s.eq_ignore_ascii_case("full") => Ok(JournalCut::Full),
            _ => Err(format!(
                "expected \"incremental\" or \"full\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        let name = match self {
            JournalCut::Incremental => "incremental",
            JournalCut::Full => "full",
        };
        toml::Value::String(name.to_owned())
    }
}

/// Whose keys hold the data Vanilla has no place for: when players played and the Nether's and
/// End's own spawn (`storage.extra-data`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ExtraData {
    /// Hybrid's own keys: a Vanilla world keeps only what Vanilla writes.
    Hybrid,
    /// Spigot's: `bukkit` in the player files.
    Spigot,
    /// Paper's: `bukkit` and `Paper` in the player files, `data/paper/level_overrides.dat`.
    #[default]
    Paper,
}

impl RuleValue for ExtraData {
    const SHAPE: ValueShape = ValueShape::one_of(&["hybrid", "spigot", "paper"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str().map(str::trim) {
            Some(s) if s.eq_ignore_ascii_case("hybrid") => Ok(ExtraData::Hybrid),
            Some(s) if s.eq_ignore_ascii_case("spigot") => Ok(ExtraData::Spigot),
            Some(s) if s.eq_ignore_ascii_case("paper") => Ok(ExtraData::Paper),
            _ => Err(format!(
                "expected \"hybrid\", \"spigot\" or \"paper\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        let name = match self {
            ExtraData::Hybrid => "hybrid",
            ExtraData::Spigot => "spigot",
            ExtraData::Paper => "paper",
        };
        toml::Value::String(name.to_owned())
    }
}

/// How backups are stored (`backup.format`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BackupFormat {
    /// A manifest per backup; unchanged files are stored once for all backups.
    #[default]
    Incremental,
    /// A zip archive per backup with every file.
    Zip,
}

impl RuleValue for BackupFormat {
    const SHAPE: ValueShape = ValueShape::one_of(&["incremental", "zip"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str().map(str::trim) {
            Some(s) if s.eq_ignore_ascii_case("incremental") => Ok(BackupFormat::Incremental),
            Some(s) if s.eq_ignore_ascii_case("zip") => Ok(BackupFormat::Zip),
            _ => Err(format!(
                "expected \"incremental\" or \"zip\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        let name = match self {
            BackupFormat::Incremental => "incremental",
            BackupFormat::Zip => "zip",
        };
        toml::Value::String(name.to_owned())
    }
}

/// Which builds the update check offers (`updates.channel`), ordered from the most stable: each
/// channel also gets everything of the more stable ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum UpdateChannel {
    /// Stable releases only (tags `v<version>+mc<minecraft>` without a pre-release part).
    Release,
    /// Also the pre-releases (`v0.1.0-beta.37+mc26.4`, `-rc.1`): every release so far is one.
    #[default]
    Beta,
    /// Also the development builds of `dev` (pre-releases tagged `dev-YYYYMMDD-HHMM`).
    Dev,
}

impl UpdateChannel {
    const NAMES: [(UpdateChannel, &'static str); 3] = [
        (UpdateChannel::Release, "release"),
        (UpdateChannel::Beta, "beta"),
        (UpdateChannel::Dev, "dev"),
    ];
}

impl RuleValue for UpdateChannel {
    const SHAPE: ValueShape = ValueShape::one_of(&["release", "beta", "dev"]);
    /// An unknown channel (one of a later version, say) is `beta` with a warning.
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        let text = value.as_str().map(str::trim).unwrap_or_default();
        Ok(Self::NAMES
            .iter()
            .find(|(_, name)| text.eq_ignore_ascii_case(name))
            .map_or_else(
                || {
                    log::warn!(
                        "updates.channel = {value} is no channel (\"release\", \"beta\" or \
                         \"dev\"): \"beta\" is used"
                    );
                    UpdateChannel::Beta
                },
                |(channel, _)| *channel,
            ))
    }
    fn to_toml(&self) -> toml::Value {
        let name = Self::NAMES
            .iter()
            .find(|(channel, _)| channel == self)
            .map_or("beta", |(_, name)| name);
        toml::Value::String(name.to_owned())
    }
}

/// Where Bedrock players see the attack cooldown (`bedrock.attack-indicator`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum AttackIndicator {
    /// In the action bar above the hotbar.
    #[default]
    ActionBar,
    /// As a title above the crosshair.
    Title,
    /// Not at all.
    Off,
}

impl RuleValue for AttackIndicator {
    const SHAPE: ValueShape = ValueShape::one_of(&["actionbar", "title", "off"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value.as_str().map(str::trim) {
            Some(s) if s.eq_ignore_ascii_case("actionbar") => Ok(AttackIndicator::ActionBar),
            Some(s) if s.eq_ignore_ascii_case("title") => Ok(AttackIndicator::Title),
            Some(s) if s.eq_ignore_ascii_case("off") => Ok(AttackIndicator::Off),
            _ => Err(format!(
                "expected \"actionbar\", \"title\" or \"off\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        let name = match self {
            AttackIndicator::ActionBar => "actionbar",
            AttackIndicator::Title => "title",
            AttackIndicator::Off => "off",
        };
        toml::Value::String(name.to_owned())
    }
}

/// How the built-in generator computes new chunks (`generation.engine`). Room for a faster
/// engine that is not bit-exact; only Vanilla's exact one exists so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum GeneratorEngine {
    /// Vanilla's terrain bit for bit.
    #[default]
    Exact,
}

impl GeneratorEngine {
    /// Its name, as in the configuration and in `level.dat`.
    pub fn name(self) -> &'static str {
        match self {
            GeneratorEngine::Exact => "exact",
        }
    }

    /// The engine of a name; `None` for an unknown one.
    pub fn parse(name: &str) -> Option<GeneratorEngine> {
        name.trim()
            .eq_ignore_ascii_case("exact")
            .then_some(GeneratorEngine::Exact)
    }
}

impl RuleValue for GeneratorEngine {
    const SHAPE: ValueShape = ValueShape::one_of(&["exact"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        value
            .as_str()
            .and_then(GeneratorEngine::parse)
            .ok_or_else(|| format!("expected \"exact\", found {value}"))
    }
    fn to_toml(&self) -> toml::Value {
        toml::Value::String(self.name().to_owned())
    }
}

/// How loaded chunks that do not tick are kept (`performance.memory.cold-chunks`, #298).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ColdChunks {
    /// Unpacked, like every other chunk.
    #[default]
    Off,
    /// Packed with LZ4: fastest to pack and unpack.
    Lz4,
    /// Packed with zstd: smaller, a little slower.
    Zstd,
}

impl ColdChunks {
    const NAMES: [&'static str; 3] = ["off", "lz4", "zstd"];

    /// Its name in the configuration.
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

impl RuleValue for ColdChunks {
    const SHAPE: ValueShape = ValueShape::one_of(&Self::NAMES);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value
            .as_str()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("off") => Ok(ColdChunks::Off),
            Some("lz4") => Ok(ColdChunks::Lz4),
            Some("zstd") => Ok(ColdChunks::Zstd),
            _ => Err(format!(
                "expected \"off\", \"lz4\" or \"zstd\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        toml::Value::String(self.name().to_owned())
    }
}

/// The shape of the full chunks around a player (`performance.chunks.full-ring-shape`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum FullRingShape {
    /// Vanilla's square.
    #[default]
    Square,
    /// The client's view circle.
    Circle,
}

impl FullRingShape {
    const NAMES: [&'static str; 2] = ["square", "circle"];

    /// Its name in the configuration.
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

impl RuleValue for FullRingShape {
    const SHAPE: ValueShape = ValueShape::one_of(&Self::NAMES);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value
            .as_str()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("square") => Ok(FullRingShape::Square),
            Some("circle") => Ok(FullRingShape::Circle),
            _ => Err(format!("expected \"square\" or \"circle\", found {value}")),
        }
    }
    fn to_toml(&self) -> toml::Value {
        toml::Value::String(self.name().to_owned())
    }
}

/// The hardware class of `performance.hardware.class`: measured at startup or set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum HardwareClass {
    /// Measured at startup.
    #[default]
    Auto,
    /// Slow cores, few cores or little memory (a Raspberry Pi, a small VPS).
    Weak,
    /// An ordinary server or desktop.
    Normal,
    /// Many fast cores and plenty of memory.
    Strong,
}

impl HardwareClass {
    const NAMES: [&'static str; 4] = ["auto", "weak", "normal", "strong"];

    /// Its name in the configuration.
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

impl fmt::Display for HardwareClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl RuleValue for HardwareClass {
    const SHAPE: ValueShape = ValueShape::one_of(&Self::NAMES);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value
            .as_str()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("auto") => Ok(HardwareClass::Auto),
            Some("weak") => Ok(HardwareClass::Weak),
            Some("normal") => Ok(HardwareClass::Normal),
            Some("strong") => Ok(HardwareClass::Strong),
            _ => Err(format!(
                "expected \"auto\", \"weak\", \"normal\" or \"strong\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        toml::Value::String(self.name().to_owned())
    }
}

/// Transparent huge pages of the process (`performance.memory.huge-pages`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum HugePages {
    /// Off below a memory budget and while the server is empty, else as the system sets them.
    #[default]
    Auto,
    /// As the system sets them (`/sys/kernel/mm/transparent_hugepage/enabled`).
    System,
    /// Off for the process.
    Off,
}

impl HugePages {
    const NAMES: [&'static str; 3] = ["auto", "system", "off"];

    /// Its name in the configuration.
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

impl RuleValue for HugePages {
    const SHAPE: ValueShape = ValueShape::one_of(&Self::NAMES);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value
            .as_str()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("auto") => Ok(HugePages::Auto),
            Some("system") => Ok(HugePages::System),
            Some("off") => Ok(HugePages::Off),
            _ => Err(format!(
                "expected \"auto\", \"system\" or \"off\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        toml::Value::String(self.name().to_owned())
    }
}

/// A list of strings (block ids, …), written as a TOML array or as one comma-separated string
/// (for environment variables and panels).
impl RuleValue for Vec<String> {
    const SHAPE: ValueShape = ValueShape::of(ValueType::Text);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value {
            toml::Value::Array(items) => items
                .iter()
                .map(|item| {
                    item.as_str()
                        .map(|s| s.trim().to_owned())
                        .ok_or_else(|| format!("expected a list of strings, found {item}"))
                })
                .collect(),
            toml::Value::String(s) => Ok(s
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()),
            _ => Err(format!("expected a list of strings, found {value}")),
        }
    }
    fn to_toml(&self) -> toml::Value {
        toml::Value::Array(self.iter().cloned().map(toml::Value::String).collect())
    }
}

/// How hidden blocks are kept from clients (`anticheat.anti-xray.engine-mode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum AntiXrayMode {
    /// Clients get the real blocks (Vanilla).
    #[default]
    Disabled,
    /// Hidden blocks that touch no transparent block are sent as the dimension's base stone.
    Hide,
    /// Hidden and replacement blocks that touch no transparent block are sent as random hidden
    /// blocks, so the client sees fake ores everywhere.
    Obfuscate,
}

impl RuleValue for AntiXrayMode {
    const SHAPE: ValueShape = ValueShape::one_of(&["disabled", "hide", "obfuscate"]);
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value {
            toml::Value::Boolean(false) => Ok(AntiXrayMode::Disabled),
            toml::Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
                "disabled" => Ok(AntiXrayMode::Disabled),
                "hide" => Ok(AntiXrayMode::Hide),
                "obfuscate" => Ok(AntiXrayMode::Obfuscate),
                _ => Err(format!(
                    "expected \"disabled\", \"hide\" or \"obfuscate\", found {value}"
                )),
            },
            _ => Err(format!(
                "expected \"disabled\", \"hide\" or \"obfuscate\", found {value}"
            )),
        }
    }
    fn to_toml(&self) -> toml::Value {
        let name = match self {
            AntiXrayMode::Disabled => "disabled",
            AntiXrayMode::Hide => "hide",
            AntiXrayMode::Obfuscate => "obfuscate",
        };
        toml::Value::String(name.to_owned())
    }
}

/// A value that is either switched off (written `"disabled"` or `false`) or set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum DisabledOr<T> {
    /// Switched off.
    #[default]
    Disabled,
    /// Switched on with this value.
    Value(T),
}

impl<T: Copy> DisabledOr<T> {
    /// The value, or `None` when disabled.
    pub fn get(self) -> Option<T> {
        match self {
            DisabledOr::Disabled => None,
            DisabledOr::Value(v) => Some(v),
        }
    }
}

impl<T: RuleValue> RuleValue for DisabledOr<T> {
    const SHAPE: ValueShape = ValueShape {
        ty: T::SHAPE.ty,
        keyword: Some("disabled"),
        choices: &[],
    };
    fn from_toml(value: &toml::Value) -> Result<Self, String> {
        match value {
            toml::Value::Boolean(false) => Ok(DisabledOr::Disabled),
            toml::Value::String(s) if s.eq_ignore_ascii_case("disabled") => {
                Ok(DisabledOr::Disabled)
            }
            _ => T::from_toml(value)
                .map(DisabledOr::Value)
                .map_err(|e| format!("{e} (or \"disabled\")")),
        }
    }
    fn to_toml(&self) -> toml::Value {
        match self {
            DisabledOr::Disabled => toml::Value::String("disabled".to_owned()),
            DisabledOr::Value(v) => v.to_toml(),
        }
    }
    fn numeric(&self) -> Option<f64> {
        match self {
            DisabledOr::Disabled => None,
            DisabledOr::Value(v) => v.numeric(),
        }
    }
}

/// Declares a rule set: a struct of groups, each a struct of rules, with per-profile defaults,
/// optional ranges, TOML access by dotted key and the [`RuleInfo`] table for documentation.
/// Adding a setting is one declaration:
///
/// ```ignore
/// rules! {
///     /// Rules of one world.
///     pub struct WorldRules {
///         /// Chunk loading.
///         chunks: ChunkRules = "performance.chunks" {
///             /// Chunks sent to one player per tick.
///             send_rate: u32 = "send-rate", Performance, range = [1, 1024],
///                 vanilla = 16, balanced = 8;
///             /// Worker threads; read once at startup.
///             threads: u16 = "threads", Setting, restart = true, vanilla = 0;
///         }
///     }
/// }
/// ```
///
/// The TOML key of a rule is `<group key>.<key>`; hot paths read plain fields
/// (`rules.chunks.send_rate`). Profiles not given take the `vanilla` value, except
/// `performance`, which builds on `balanced` (the `balanced` value, then the `vanilla` one), and
/// `crowd`, which builds on `performance`. `range` bounds
/// numeric values (inclusive, checked on load); `restart = true` marks rules that are read only at
/// startup, all others are hot-reloadable; `secret = true` keeps the value out of logs.
#[macro_export]
macro_rules! rules {
    (
        $(#[doc = $sdoc:literal])*
        $vis:vis struct $name:ident {
            $(
                $(#[doc = $gdoc:literal])*
                $group:ident: $gty:ident = $gkey:literal {
                    $(
                        $(#[doc = $doc:literal])*
                        $field:ident: $ty:ty = $key:literal, $kind:ident
                            $(, range = [$min:expr, $max:expr])?
                            $(, restart = $restart:literal)?
                            $(, secret = $secret:literal)?
                            , vanilla = $vanilla:expr
                            $(, balanced = $balanced:expr)?
                            $(, spigot = $spigot:expr)?
                            $(, performance = $performance:expr)?
                            $(, crowd = $crowd:expr)?
                        ;
                    )*
                }
            )*
        }
    ) => {
        $(#[doc = $sdoc])*
        #[derive(Clone, Debug, PartialEq)]
        $vis struct $name {
            $(
                $(#[doc = $gdoc])*
                pub $group: $gty,
            )*
        }

        $(
            $(#[doc = $gdoc])*
            #[derive(Clone, PartialEq)]
            $vis struct $gty {
                $(
                    $(#[doc = $doc])*
                    pub $field: $ty,
                )*
            }

            /// The values of secret rules show as `<redacted>`.
            impl ::core::fmt::Debug for $gty {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    let mut s = f.debug_struct(stringify!($gty));
                    $(
                        if $crate::__rules_pick!($($secret)? ; false) {
                            s.field(stringify!($field), &"<redacted>");
                        } else {
                            s.field(stringify!($field), &self.$field);
                        }
                    )*
                    s.finish()
                }
            }
        )*

        impl $crate::RuleSet for $name {
            #[allow(
                clippy::large_stack_arrays,
                reason = "a constant table in static memory, never on the stack"
            )]
            const RULES: &'static [$crate::RuleInfo] = &[
                $($(
                    $crate::RuleInfo {
                        key: concat!($gkey, ".", $key),
                        group: $gkey,
                        name: $key,
                        kind: $crate::Kind::$kind,
                        value: <$ty as $crate::RuleValue>::SHAPE,
                        range: $crate::__rules_pick!($(Some(($min as f64, $max as f64)))? ; None),
                        restart: $crate::__rules_pick!($($restart)? ; false),
                        secret: $crate::__rules_pick!($($secret)? ; false),
                        doc: concat!($($doc, "\n",)*),
                    },
                )*)*
            ];

            fn for_profile(profile: $crate::Profile) -> Self {
                Self {
                    $(
                        $group: $gty {
                            $(
                                $field: match profile {
                                    $crate::Profile::Vanilla => $vanilla,
                                    $crate::Profile::Balanced =>
                                        $crate::__rules_pick!($($balanced)? ; $vanilla),
                                    $crate::Profile::Spigot =>
                                        $crate::__rules_pick!($($spigot)? ; $vanilla),
                                    $crate::Profile::Performance => $crate::__rules_pick!(
                                        $($performance)? ;
                                        $crate::__rules_pick!($($balanced)? ; $vanilla)
                                    ),
                                    $crate::Profile::Crowd => $crate::__rules_pick!(
                                        $($crowd)? ;
                                        $crate::__rules_pick!(
                                            $($performance)? ;
                                            $crate::__rules_pick!($($balanced)? ; $vanilla)
                                        )
                                    ),
                                },
                            )*
                        },
                    )*
                }
            }

            fn set(&mut self, key: &str, value: &$crate::toml::Value) -> Result<bool, String> {
                let mut index = 0;
                $($(
                    if key == Self::RULES[index].key {
                        let rule = &Self::RULES[index];
                        let parsed: $ty = $crate::RuleValue::from_toml(value)
                            .map_err(|e| rule.redact_error(e))?;
                        rule.check_range($crate::RuleValue::numeric(&parsed))
                            .map_err(|e| rule.redact_error(e))?;
                        self.$group.$field = parsed;
                        return Ok(true);
                    }
                    index += 1;
                )*)*
                let _ = index;
                Ok(false)
            }

            fn get(&self, key: &str) -> Option<$crate::toml::Value> {
                $($(
                    if key == concat!($gkey, ".", $key) {
                        return Some($crate::RuleValue::to_toml(&self.$group.$field));
                    }
                )*)*
                None
            }
        }
    };
}

/// Picks a profile value or falls back to the `vanilla` value. Internal to [`rules!`](crate::rules).
#[doc(hidden)]
#[macro_export]
macro_rules! __rules_pick {
    (; $default:expr) => {
        $default
    };
    ($value:expr ; $default:expr) => {
        $value
    };
}
