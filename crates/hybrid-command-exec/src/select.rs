//! Resolving entity selectors (Vanilla's `EntitySelector.findEntities` and `findPlayers`).
//! Entities of the source's world are read directly; players of other worlds are known by
//! name, UUID and game mode from the player list. Other kinds in other worlds are only
//! reachable when the execution has those worlds at hand ([`Env::other_levels`], sequential
//! dimensions); otherwise (region mode) selectors without position options see the
//! non-player entities of the source's world only.

#![allow(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use hybrid_base::{Aabb, Vec3};
use hybrid_command::Source as _;
use hybrid_command::error::CommandError;
use hybrid_command::selector::{AdvancementCheck, EntitySelector, Filter, Order};
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_data::names;
use hybrid_game::entities::Entities;
use hybrid_protocol::text::Component;
use hybrid_world::entity::{EntityId, KindSet};

use super::Env;
use super::source::{CommandSource, SourceEntity};
use crate::Parts;
use crate::WorldId;

/// A selected entity.
#[derive(Clone, Debug)]
pub struct Target {
    /// UUID.
    pub uuid: u128,
    /// `getName`: the player name, else the custom name or the type's name.
    pub name: String,
    /// The world the entity is in.
    pub world: WorldId,
    /// The entity, when it is in the world the command runs on.
    pub entity: Option<EntityId>,
    /// Position and rotation (`y_rot`, `x_rot`), when it is in the command's world.
    pub place: Option<(Vec3, f32, f32)>,
    /// Game mode (players).
    pub game_mode: hybrid_config::GameMode,
    /// Entity type.
    pub kind: EntityTypeId,
    /// `getCustomName` (entities that are no players, in the command's world).
    pub custom: Option<Box<Component>>,
    /// The translation key of `getTypeName` when it is not the type's (a villager's
    /// profession).
    pub type_key: Option<Box<str>>,
}

impl Target {
    /// Whether it is a player.
    pub fn is_player(&self) -> bool {
        self.kind == ids::PLAYER
    }

    /// `getScoreboardName`: the player name or the UUID.
    pub fn score_name(&self) -> String {
        if self.is_player() {
            self.name.clone()
        } else {
            hybrid_protocol::types::Uuid(self.uuid)
                .text()
                .as_str()
                .to_owned()
        }
    }

    /// `getDisplayName`: the name in its team's format, showing the entity on hover, its
    /// UUID as insertion (players: their name, with a click that suggests `/tell`).
    pub fn display(&self, global: &Parts<'_>) -> Component {
        entity_display(
            global,
            self.kind,
            &self.name,
            self.uuid,
            self.custom.as_deref(),
            self.type_key.as_deref(),
        )
    }

    /// The entity as a command source entity.
    pub fn source_entity(&self) -> SourceEntity {
        SourceEntity {
            uuid: self.uuid,
            world: self.world,
            id: self.entity,
            kind: self.kind,
            name: self.name.clone(),
            custom: self.custom.clone(),
            type_key: self.type_key.clone(),
            eye_height: f64::from(self.kind.info().eye_height),
        }
    }
}

/// `Entity.getDisplayName` of an entity's names, with its team's format as it is now.
pub(crate) fn entity_display(
    global: &Parts<'_>,
    kind: EntityTypeId,
    name: &str,
    uuid: u128,
    custom: Option<&Component>,
    type_key: Option<&str>,
) -> Component {
    if kind == ids::PLAYER {
        return crate::scoreboard::display_name(global, name, uuid);
    }
    let shown = custom.cloned().unwrap_or_else(|| {
        let key = type_key.map_or_else(
            || format!("entity.{}", kind.name().replace(':', ".")),
            str::to_owned,
        );
        Component::translatable(key, vec![])
    });
    let text = hybrid_protocol::types::Uuid(uuid).to_string();
    let board = global.systems.game.scoreboard();
    match board.team_of(&text) {
        Some(team) => team.format_name(shown.clone()),
        None => shown.clone(),
    }
    .hover(hybrid_protocol::text::HoverEvent::ShowEntity {
        id: kind.name().to_owned(),
        uuid,
        name: Some(shown),
    })
    .insertion(text)
}

/// The English name of a type without a custom name (`EntityType.getDescription`): the words
/// of its path, capitalised.
pub fn type_name(kind: EntityTypeId) -> String {
    // Built once from the static registry: one per entity type.
    static NAMES: std::sync::OnceLock<Box<[String]>> = std::sync::OnceLock::new();
    let path = |name: &'static str| name.rsplit_once(':').map_or(name, |(_, path)| path);
    NAMES
        .get_or_init(|| {
            hybrid_data::registry::ENTITY_TYPE
                .entries
                .iter()
                .map(|name| title_words(path(name)))
                .collect()
        })
        .get(usize::from(kind.0))
        .cloned()
        .unwrap_or_else(|| title_words(path(kind.name())))
}

/// The part after the last dot of a translation key.
fn last_part(key: &str) -> &str {
    key.rsplit_once('.').map_or(key, |(_, last)| last)
}

/// The words of a path (`oak_log`), capitalised (`Oak Log`).
fn title_words(path: &str) -> String {
    if path.is_ascii() {
        let mut out = String::with_capacity(path.len());
        let mut first = true;
        for b in path.bytes() {
            out.push(match b {
                b'_' => ' ',
                _ if first => char::from(b.to_ascii_uppercase()),
                _ => char::from(b),
            });
            first = b == b'_';
        }
        return out;
    }
    let mut out = String::with_capacity(path.len());
    let mut first = true;
    for c in path.chars() {
        if c == '_' {
            out.push(' ');
            first = true;
        } else if first {
            out.extend(c.to_uppercase());
            first = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// The target of an entity of this world.
pub fn local(entities: &Entities, world: WorldId, id: EntityId) -> Option<Target> {
    local_target(entities, world, id, true)
}

fn local_target(entities: &Entities, world: WorldId, id: EntityId, names: bool) -> Option<Target> {
    let e = entities.store.get(id)?;
    let kind = e.kind();
    let (name, game_mode) = match entities.player(id) {
        Some(p) => (p.profile.name.clone(), p.game_mode),
        None => (String::new(), hybrid_config::GameMode::Survival),
    };
    let mut target = Target {
        uuid: e.uuid(),
        name,
        world,
        entity: Some(id),
        place: Some((e.pos(), e.rot().y_rot, e.rot().x_rot)),
        game_mode,
        kind,
        custom: None,
        type_key: None,
    };
    if names {
        set_name(&mut target, entities, id);
    }
    Some(target)
}

fn set_name(target: &mut Target, entities: &Entities, id: EntityId) {
    if target.is_player() {
        return;
    }
    target.custom = hybrid_game::mob::custom_name_of(entities, id).map(Box::new);
    let name = type_name(target.kind);
    // `getTypeName` of villagers: their profession.
    let type_key = hybrid_game::mob::own_type_name_key(entities, id);
    // `ItemEntity.getName`: the item's name (`/summon item` says "Summoned new Stone").
    let item_key = entities
        .item(id)
        .map(|item| super::items::item_name_key(item.stack.item));
    let name = match type_key.as_deref().map(last_part) {
        _ if item_key.is_some() => item_key.as_deref().map(last_part).map_or(name, title_words),
        Some("none") | None => name,
        Some(profession) => {
            let mut c = profession.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        }
    };
    // `getName`: the custom name before the type's name.
    target.name = target.custom.as_ref().map_or(name, |c| c.plain());
    target.type_key = item_key.or(type_key).map(String::into_boxed_str);
}

/// All online players in player list order; those in this world with their entity.
pub fn online_players(entities: &Entities, global: &Parts<'_>, world: WorldId) -> Vec<Target> {
    let local: Vec<(u128, EntityId, Vec3, f32, f32)> = entities
        .all_players()
        .filter_map(|(id, _)| {
            let e = entities.store.get(id)?;
            Some((e.uuid(), id, e.pos(), e.rot().y_rot, e.rot().x_rot))
        })
        .collect();
    let by_uuid: hybrid_base::hash::FxHashMap<u128, usize> =
        local.iter().enumerate().map(|(i, l)| (l.0, i)).collect();
    let mut all: Vec<Target> = global
        .roster
        .players
        .snapshot()
        .into_iter()
        .map(|p| listed_target(p, &local, &by_uuid, world))
        .collect();
    // Players of this world without a player list entry (the parity harness's players).
    let listed: hybrid_base::hash::FxHashSet<u128> = all.iter().map(|t| t.uuid).collect();
    for &(uuid, id, ..) in &local {
        if !listed.contains(&uuid)
            && let Some(t) = self::local(entities, world, id)
        {
            all.push(t);
        }
    }
    all
}

/// The first of [`online_players`] whose name equals `name` ignoring ASCII case
/// (`PlayerList.getPlayerByName`).
pub fn online_player_named(
    entities: &Entities,
    global: &Parts<'_>,
    world: WorldId,
    name: &str,
) -> Option<Target> {
    let local_of = |uuid: u128| {
        let id = find_uuid(entities, uuid)?;
        entities.player(id)?;
        let e = entities.store.get(id)?;
        Some((e.uuid(), id, e.pos(), e.rot().y_rot, e.rot().x_rot))
    };
    if let Some(p) = global.roster.players.named(name) {
        let local: Vec<_> = local_of(p.uuid.0).into_iter().collect();
        let by_uuid = local.iter().enumerate().map(|(i, l)| (l.0, i)).collect();
        return Some(listed_target(p, &local, &by_uuid, world));
    }
    entities
        .all_players()
        .filter_map(|(id, _)| self::local(entities, world, id))
        .find(|t| {
            t.name.eq_ignore_ascii_case(name)
                && !global
                    .roster
                    .players
                    .contains(crate::player_list::Uuid(t.uuid))
        })
}

/// The target of a player list entry, with its entity when it is in this world.
fn listed_target(
    p: crate::player_list::PlayerEntry,
    local: &[(u128, EntityId, Vec3, f32, f32)],
    by_uuid: &hybrid_base::hash::FxHashMap<u128, usize>,
    world: WorldId,
) -> Target {
    let here = by_uuid
        .get(&p.uuid.0)
        .and_then(|&i| local.get(i))
        .filter(|_| p.world == world);
    Target {
        uuid: p.uuid.0,
        name: p.name,
        world: p.world,
        entity: here.map(|l| l.1),
        place: here.map(|l| (l.2, l.3, l.4)),
        game_mode: p.info.game_mode,
        kind: ids::PLAYER,
        custom: None,
        type_key: None,
    }
}

/// `Mth.wrapDegrees`.
fn wrap_degrees(v: f64) -> f64 {
    let w = v % 360.0;
    if w >= 180.0 {
        w - 360.0
    } else if w < -180.0 {
        w + 360.0
    } else {
        w
    }
}

fn rotation_matches(range: &hybrid_command::bounds::FloatRange, rot: f32) -> bool {
    let min = wrap_degrees(f64::from(range.min.unwrap_or(0.0)));
    let max = wrap_degrees(f64::from(range.max.unwrap_or(359.0)));
    let rot = wrap_degrees(f64::from(rot));
    if min > max {
        rot >= min || rot <= max
    } else {
        rot >= min && rot <= max
    }
}

/// `EntitySelector.createAabb` moved to the origin.
fn volume(selector: &EntitySelector, origin: Vec3) -> Option<Aabb> {
    if selector.delta.iter().all(Option::is_none) {
        let max = selector.distance.as_ref()?.max?;
        return Some(Aabb::new(
            origin.x - max,
            origin.y - max,
            origin.z - max,
            origin.x + (max + 1.0),
            origin.y + (max + 1.0),
            origin.z + (max + 1.0),
        ));
    }
    let [dx, dy, dz] = selector.delta.map(|d| d.unwrap_or(0.0));
    let span = |d: f64| if d < 0.0 { (d, 1.0) } else { (0.0, d + 1.0) };
    let (x0, x1) = span(dx);
    let (y0, y1) = span(dy);
    let (z0, z1) = span(dz);
    Some(Aabb::new(
        origin.x + x0,
        origin.y + y0,
        origin.z + z0,
        origin.x + x1,
        origin.y + y1,
        origin.z + z1,
    ))
}

/// What the filters read of the world.
struct Ctx<'a> {
    entities: &'a Entities,
    /// The entities' level (`location_check` and the other conditions of predicates).
    level: &'a hybrid_game::level::Level,
    global: &'a Parts<'a>,
    loot: &'a dyn hybrid_game::loot::LootAccess,
    origin: Vec3,
    aabb: Option<Aabb>,
    filter_name: bool,
    /// The predicate filters as [`Check`]s, made at their first test (by the filter's
    /// address).
    checks: Checks,
}

type Checks = std::cell::RefCell<Vec<(usize, Check)>>;

/// How a selector's named predicate is tested on each target of one selection.
enum Check {
    /// In full ([`super::loot_cmd::test_predicate`]).
    Full,
    /// Score-only, its bounds evaluated once.
    Scores(hybrid_gamedata::loot::ScoreChecks),
    /// `nbt` of the UUID alone: whether the target has this UUID.
    Uuid(u128),
}

fn has_tag(tags: &[String], tag: &str) -> bool {
    if tag.is_empty() {
        tags.is_empty()
    } else {
        tags.iter().any(|t| t == tag)
    }
}

/// `Entity.isAlive`: not removed (still in the store) and, for a `LivingEntity`, health above
/// zero. Dead mobs stay in unticked chunks until their death animation runs out.
fn is_alive(entities: &Entities, id: EntityId) -> bool {
    if let Some(m) = entities.mob(id) {
        return m.is_alive();
    }
    if let Some(p) = entities.player(id) {
        return !p.survival.is_dead_or_dying();
    }
    entities.store.contains(id)
}

/// Reject tag misses before building names and display data. Never skip a preceding
/// predicate, which may consume randomness.
fn matching_local(
    selector: &EntitySelector,
    ctx: &Ctx<'_>,
    world: WorldId,
    id: EntityId,
) -> Option<Target> {
    let mut tags = None;
    for filter in &selector.filters {
        match filter {
            Filter::Tag { tag, inverted }
                if has_tag(tags.get_or_insert_with(|| ctx.entities.tags_of(id)), tag)
                    == *inverted =>
            {
                return None;
            }
            Filter::Predicate { .. } => break,
            _ => {}
        }
    }
    let target = local_target(ctx.entities, world, id, ctx.filter_name)?;
    matches_after_tags(ctx.level.game_data(), selector, &target, ctx, true).then_some(target)
}

/// Whether a target passes the selector's predicates (`EntitySelector.getPredicate`).
fn matches(
    data: Option<&hybrid_gamedata::GameData>,
    selector: &EntitySelector,
    target: &Target,
    ctx: &Ctx<'_>,
) -> bool {
    matches_after_tags(data, selector, target, ctx, false)
}

/// [`matches`]; `tags_passed`: the tag filters before the first predicate filter passed
/// already ([`matching_local`]), so they are not read again.
fn matches_after_tags(
    data: Option<&hybrid_gamedata::GameData>,
    selector: &EntitySelector,
    target: &Target,
    ctx: &Ctx<'_>,
    tags_passed: bool,
) -> bool {
    if let Some(range) = &selector.distance {
        let Some((pos, _, _)) = target.place else {
            return false;
        };
        let d = pos - ctx.origin;
        let squared = d.x * d.x + d.y * d.y + d.z * d.z;
        if range.min.is_some_and(|min| squared < min * min)
            || range.max.is_some_and(|max| squared > max * max)
        {
            return false;
        }
    }
    if let Some(aabb) = &ctx.aabb {
        let Some(id) = target.entity else {
            return false;
        };
        if !ctx
            .entities
            .store
            .get(id)
            .is_some_and(|e| e.aabb().intersects(aabb))
        {
            return false;
        }
    }
    if let Some(range) = &selector.level {
        let level = target
            .entity
            .and_then(|id| ctx.entities.player(id))
            .map(|p| p.survival.xp.level);
        if !target.is_player() || !range.matches(level.unwrap_or(0)) {
            return false;
        }
    }
    if let Some(range) = &selector.x_rotation
        && !target
            .place
            .is_some_and(|(_, _, x)| rotation_matches(range, x))
    {
        return false;
    }
    if let Some(range) = &selector.y_rotation
        && !target
            .place
            .is_some_and(|(_, y, _)| rotation_matches(range, y))
    {
        return false;
    }
    let mut skip_tags = tags_passed;
    selector.filters.iter().all(|filter| {
        match filter {
            Filter::Tag { .. } if skip_tags => return true,
            Filter::Predicate { .. } => skip_tags = false,
            _ => {}
        }
        filter_matches(data, filter, target, ctx)
    })
}

/// The [`Check`] of a selector's named predicate.
fn check_of(game_data: Option<&hybrid_gamedata::GameData>, global: &Parts<'_>, id: &str) -> Check {
    if let Some(c) = super::loot_cmd::score_checks(game_data, global, id) {
        return Check::Scores(c);
    }
    global
        .world
        .game()
        .loot
        .uuid_check(id)
        .map_or(Check::Full, Check::Uuid)
}

fn filter_matches(
    game_data: Option<&hybrid_gamedata::GameData>,
    filter: &Filter,
    target: &Target,
    ctx: &Ctx<'_>,
) -> bool {
    let systems = &ctx.global.systems;
    match filter {
        Filter::Alive => match target.entity {
            Some(id) => is_alive(ctx.entities, id),
            // A player of another world as its world published it last.
            None => {
                !target.is_player()
                    || ctx
                        .entities
                        .elsewhere
                        .find(target.uuid)
                        .is_none_or(|p| p.alive)
            }
        },
        Filter::Name { name, inverted } => (target.name == *name) != *inverted,
        Filter::GameMode { mode, inverted } => {
            target.is_player()
                && ((super::exec::config_game_mode(*mode) == target.game_mode) != *inverted)
        }
        Filter::Team { team, inverted } => {
            let board = systems.game.scoreboard();
            let own = board.team_of(&target.score_name()).map(|t| t.name.as_str());
            let is = if team.is_empty() {
                own.is_none()
            } else {
                own == Some(team.as_str())
            };
            is != *inverted
        }
        Filter::Type { id, inverted } => (target.kind.name() == id) != *inverted,
        Filter::TypeTag { tag, inverted } => {
            systems
                .game
                .in_tag(names::registry::ENTITY_TYPE, tag, target.kind.name())
                != *inverted
        }
        Filter::Tag { tag, inverted } => {
            let tags = target.entity.map_or(&[][..], |id| ctx.entities.tags_of(id));
            has_tag(tags, tag) != *inverted
        }
        Filter::Nbt { nbt, inverted } => {
            let data = target
                .entity
                .and_then(|id| super::data::entity_nbt(game_data, ctx.entities, id));
            let found = data.is_some_and(|d| super::nbt_ops::compound_matches(nbt, &d));
            found != *inverted
        }
        Filter::Scores(scores) => {
            let board = systems.game.scoreboard();
            let holder = target.score_name();
            scores.iter().all(|(objective, range)| {
                board.objective(objective).is_some()
                    && board
                        .score(&holder, objective)
                        .is_some_and(|s| range.matches(s.value))
            })
        }
        // Players of other worlds are seen without progress.
        Filter::Advancements(checks) => {
            let progress = target
                .entity
                .and_then(|id| ctx.entities.player(id))
                .map(|p| &p.advancements);
            let set = systems.game.advancements();
            target.is_player()
                && checks.iter().all(|(id, check)| {
                    let Some(index) = set.index(id) else {
                        return false;
                    };
                    match check {
                        AdvancementCheck::Done(done) => {
                            progress.is_some_and(|p| p.is_done(index)) == *done
                        }
                        AdvancementCheck::Criteria(criteria) => {
                            criteria.iter().all(|(name, done)| {
                                set.get(index)
                                    .and_then(|a| a.criterion(name))
                                    .is_some_and(|c| {
                                        progress.is_some_and(|p| p.criterion_done(index, c))
                                            == *done
                                    })
                            })
                        }
                    }
                })
        }
        // `LootContextParamSets.SELECTOR`: the entity at its position. The level's random is
        // not reachable here; a random seeded by the game time and the entity stands in.
        Filter::Predicate { id, inverted } => {
            // An `entity_scores` test of `this` with fixed bounds: the same for every target
            // of this selection, so its bounds are evaluated once. An `nbt` test of the UUID
            // alone needs no saved data.
            let key = std::ptr::from_ref(filter) as usize;
            let mut checks = ctx.checks.borrow_mut();
            let at = checks
                .iter()
                .position(|(k, _)| *k == key)
                .unwrap_or_else(|| {
                    checks.push((key, check_of(game_data, ctx.global, id)));
                    checks.len().saturating_sub(1)
                });
            match checks.get(at) {
                Some((_, Check::Scores(c))) => {
                    return super::loot_cmd::test_score_checks(
                        c,
                        ctx.global,
                        ctx.entities,
                        target.entity,
                    ) != *inverted;
                }
                Some((_, Check::Uuid(uuid))) => {
                    return (target.entity.is_some() && target.uuid == *uuid) != *inverted;
                }
                _ => {}
            }
            drop(checks);
            let origin = target.place.map_or(ctx.origin, |p| p.0);
            let mut rng = hybrid_base::random::LegacyRandom::new(
                ctx.global.world.level.game_time() ^ (target.uuid as i64),
            );
            let weather = {
                let w = ctx.level.values.weather();
                (w.raining, w.thundering)
            };
            let passes = super::loot_cmd::test_predicate(
                game_data,
                ctx.entities,
                Some(ctx.level),
                ctx.global,
                ctx.loot,
                target.entity,
                origin,
                weather,
                (Some(id), None),
                &mut rng,
            )
            .unwrap_or(false);
            passes != *inverted
        }
    }
}

fn context<'a>(selector: &EntitySelector, source: &CommandSource, env: &'a Env<'_>) -> Ctx<'a> {
    let origin = Vec3::new(
        selector.position[0].unwrap_or(source.pos.x),
        selector.position[1].unwrap_or(source.pos.y),
        selector.position[2].unwrap_or(source.pos.z),
    );
    Ctx {
        entities: &env.level.entities,
        level: &*env.level,
        global: env.global,
        loot: env.frame.loot(),
        origin,
        aabb: volume(selector, origin),
        filter_name: selector
            .filters
            .iter()
            .any(|f| matches!(f, Filter::Name { .. })),
        checks: Checks::default(),
    }
}

/// Only a name filter needs a non-player's display data before selection succeeds.
fn named(mut target: Target, ctx: &Ctx<'_>, id: EntityId) -> Target {
    if !ctx.filter_name {
        set_name(&mut target, ctx.entities, id);
    }
    target
}

fn current(
    selector: &EntitySelector,
    source: &CommandSource,
    env: &Env<'_>,
    names: bool,
) -> Option<Target> {
    let own = source.entity.as_ref()?;
    if !selector.includes_entities && !own.is_player() {
        return None;
    }
    let ctx = context(selector, source, env);
    if let Some(id) = own.id.filter(|_| own.world == source.world) {
        let t = matching_local(selector, &ctx, source.world, id)?;
        return Some(if names { named(t, &ctx, id) } else { t });
    }
    online_players(ctx.entities, ctx.global, source.world)
        .into_iter()
        .find(|p| p.uuid == own.uuid)
        .filter(|t| matches(env.level.game_data(), selector, t, &ctx))
}

/// The first match of a score holder selector, without a result list for `@s`.
pub fn first(
    env: &Env<'_>,
    source: &CommandSource,
    selector: &EntitySelector,
) -> Result<Option<Target>, CommandError> {
    check_permission(source, selector)?;
    Ok(if selector.current_entity {
        current(selector, source, env, true)
    } else {
        let mut first = select_unnamed(selector, source, env).into_iter().next();
        if let Some(t) = &mut first {
            name_local(t, selector, env);
        }
        first
    })
}

/// `EntitySelector.findEntities`. The caller checks counts and the selector permission.
pub fn select(selector: &EntitySelector, source: &CommandSource, env: &Env<'_>) -> Vec<Target> {
    let mut found = select_unnamed(selector, source, env);
    for t in &mut found {
        name_local(t, selector, env);
    }
    found
}

/// The names of a non-player of the command's level that [`select_unnamed`] left out (`getName`, the
/// custom name and the type name key). They only read the entity, so making them after the
/// selection (sorted and cut to its limit) gives the same names.
fn name_local(target: &mut Target, selector: &EntitySelector, env: &Env<'_>) {
    // Only targets of `env.level` keep their entity id.
    if let Some(id) = target.entity
        && target.name.is_empty()
        && !target.is_player()
        && !selector
            .filters
            .iter()
            .any(|f| matches!(f, Filter::Name { .. }))
    {
        set_name(target, &env.level.entities, id);
    }
}

/// [`select`] without the names of the non-players of the command's level (`name` is empty
/// for them):
/// for callers that only need UUIDs, players' names, places and types (score holders).
pub fn select_unnamed(
    selector: &EntitySelector,
    source: &CommandSource,
    env: &Env<'_>,
) -> Vec<Target> {
    let (entities, global) = (&env.level.entities, env.global);
    let here = source.world;
    let players = || online_players(entities, global, here);
    if let Some(name) = &selector.player_name {
        // `getPlayerByName`, made unambiguous: the exact spelling, else the only player
        // spelt like it in another case.
        let online = players();
        if let Some(found) =
            crate::access::unique_name(|| online.iter(), name, |p| p.name.as_str(), |p| p.uuid)
        {
            return vec![found.clone()];
        }
        // A player of this world outside the player list (a level run without a server's
        // connections, as the parity scenarios do).
        return crate::access::unique_name(
            || entities.all_players(),
            name,
            |(_, p)| p.profile.name.as_str(),
            |(id, _)| entities.store.get(*id).map_or(0, |e| e.uuid()),
        )
        .and_then(|(id, _)| local(entities, here, id))
        .into_iter()
        .collect();
    }
    if let Some(uuid) = selector.uuid {
        if let Some(id) = find_uuid(entities, uuid) {
            return local(entities, here, id).into_iter().collect();
        }
        let other = env.other_levels().find_map(|(world, level)| {
            remote_target(&level.entities, world, find_uuid(&level.entities, uuid)?)
        });
        if let Some(other) = other {
            return vec![other];
        }
        return players()
            .into_iter()
            .filter(|p| p.uuid == uuid)
            .take(1)
            .collect();
    }
    if selector.current_entity {
        return current(selector, source, env, false).into_iter().collect();
    }
    let ctx = context(selector, source, env);
    let origin = ctx.origin;
    let only_players = !selector.includes_entities;
    let limit = if selector.order == Order::Arbitrary {
        usize::try_from(selector.max_results).unwrap_or(usize::MAX)
    } else {
        usize::MAX
    };
    let mut found: Vec<Target> = Vec::new();
    if only_players {
        for p in players() {
            if found.len() >= limit {
                break;
            }
            if (!selector.world_limited || p.world == here)
                && matches(env.level.game_data(), selector, &p, &ctx)
            {
                found.push(p);
            }
        }
    } else {
        select_entities(
            selector,
            env,
            &ctx,
            here,
            limit,
            &mut Hits::Targets(&mut found),
        );
    }
    let distance = |t: &Target| {
        t.place.map_or(f64::INFINITY, |(pos, _, _)| {
            let d = pos - origin;
            d.x * d.x + d.y * d.y + d.z * d.z
        })
    };
    match selector.order {
        Order::Arbitrary => {}
        Order::Nearest => found.sort_by(|a, b| distance(a).total_cmp(&distance(b))),
        Order::Furthest => found.sort_by(|a, b| distance(b).total_cmp(&distance(a))),
        Order::Random => shuffle(&mut found),
    }
    found.truncate(usize::try_from(selector.max_results).unwrap_or(usize::MAX));
    found
}

/// An entity of another world at hand: known like a player there, without entity and place.
fn remote_target(entities: &Entities, world: WorldId, id: EntityId) -> Option<Target> {
    local(entities, world, id)
        .filter(|t| !t.is_player())
        .map(|t| Target {
            entity: None,
            place: None,
            ..t
        })
}

enum Hits<'a> {
    Targets(&'a mut Vec<Target>),
    Count(usize),
}

impl Hits<'_> {
    fn len(&self) -> usize {
        match self {
            Self::Targets(v) => v.len(),
            Self::Count(n) => *n,
        }
    }

    fn push(&mut self, make: impl FnOnce() -> Target) {
        match self {
            Self::Targets(v) => v.push(make()),
            Self::Count(n) => *n += 1,
        }
    }
}

/// Numeric entity conditions need neither display names nor a list of the matches.
/// Keep the normal path for sorted selectors, including the random draws of a shuffle.
pub fn count(
    env: &Env<'_>,
    source: &CommandSource,
    selector: &EntitySelector,
) -> Result<usize, CommandError> {
    check_permission(source, selector)?;
    if selector.current_entity {
        return Ok(usize::from(current(selector, source, env, false).is_some()));
    }
    if selector.includes_entities
        && selector.order == Order::Arbitrary
        && selector.player_name.is_none()
        && selector.uuid.is_none()
    {
        let ctx = context(selector, source, env);
        let mut hits = Hits::Count(0);
        let limit = usize::try_from(selector.max_results).unwrap_or(usize::MAX);
        select_entities(selector, env, &ctx, source.world, limit, &mut hits);
        return Ok(hits.len());
    }
    Ok(select_unnamed(selector, source, env).len())
}

/// The entity scan of [`select`] for a selector that includes non-players.
#[inline]
fn select_entities(
    selector: &EntitySelector,
    env: &Env<'_>,
    ctx: &Ctx<'_>,
    here: WorldId,
    limit: usize,
    found: &mut Hits<'_>,
) {
    let (entities, global, origin) = (ctx.entities, ctx.global, ctx.origin);
    let type_id = selector
        .limit_to_type
        .as_deref()
        .and_then(EntityTypeId::by_name);
    if let Some(bounds) = &ctx.aabb {
        // Section order also determines which entities survive an arbitrary limit.
        let visit = |id| {
            if found.len() < limit
                && let Some(t) = matching_local(selector, ctx, here, id)
            {
                found.push(|| t);
            }
        };
        if let Some(kind) = type_id {
            entities
                .store
                .for_each_of_kinds_in(bounds, &KindSet::of(&[kind]), visit);
        } else {
            entities.store.for_each_in(bounds, false, visit);
        }
        return;
    }
    for id in entities.store.ids() {
        if found.len() >= limit {
            break;
        }
        if type_id.is_none_or(|t| entities.store.loc(id).is_some_and(|l| l.kind == t))
            && let Some(t) = matching_local(selector, ctx, here, id)
        {
            found.push(|| t);
        }
    }
    if !selector.world_limited {
        for (world, level) in env.other_levels() {
            let level = &*level;
            let ctx = Ctx {
                entities: &level.entities,
                level,
                global,
                loot: ctx.loot,
                origin,
                aabb: ctx.aabb,
                filter_name: ctx.filter_name,
                checks: Checks::default(),
            };
            for id in level.entities.store.ids() {
                let kind = level.entities.store.loc(id).map(|l| l.kind);
                if found.len() >= limit {
                    break;
                }
                if type_id.is_some_and(|t| kind != Some(t)) {
                    continue;
                }
                if kind != Some(ids::PLAYER)
                    && let Some(t) = matching_local(selector, &ctx, world, id)
                {
                    found.push(|| {
                        let mut t = named(t, &ctx, id);
                        t.entity = None;
                        t.place = None;
                        t
                    });
                }
            }
        }
    }
    if !selector.world_limited && type_id.is_none_or(|t| t == ids::PLAYER) {
        for p in online_players(entities, global, here) {
            if found.len() >= limit {
                break;
            }
            if p.world != here && matches(env.level.game_data(), selector, &p, ctx) {
                found.push(|| p);
            }
        }
    }
}

/// The entity of this world with a UUID.
pub fn find_uuid(entities: &Entities, uuid: u128) -> Option<EntityId> {
    entities.store.by_uuid(uuid)
}

/// `EntityArgument.getEntities`/`getPlayers`: at least one, with the selector permission.
pub fn many(
    env: &Env<'_>,
    source: &CommandSource,
    selector: &EntitySelector,
) -> Result<Vec<Target>, CommandError> {
    let found = optional(env, source, selector)?;
    if found.is_empty() {
        let key = if selector.players_arg {
            "argument.entity.notfound.player"
        } else {
            "argument.entity.notfound.entity"
        };
        return Err(CommandError::new(key, vec![]));
    }
    Ok(found)
}

/// `EntityArgument.getOptionalEntities`: possibly none.
pub fn optional(
    env: &Env<'_>,
    source: &CommandSource,
    selector: &EntitySelector,
) -> Result<Vec<Target>, CommandError> {
    check_permission(source, selector)?;
    Ok(select(selector, source, env))
}

/// [`optional`] without the names of non-players ([`select_unnamed`]); [`with_names`] makes
/// them when a target is shown.
pub fn optional_unnamed(
    env: &Env<'_>,
    source: &CommandSource,
    selector: &EntitySelector,
) -> Result<Vec<Target>, CommandError> {
    check_permission(source, selector)?;
    Ok(select_unnamed(selector, source, env))
}

/// A target of [`select_unnamed`] with its names, as [`select`] gives it.
pub fn with_names<'t>(target: &'t Target, env: &Env<'_>) -> std::borrow::Cow<'t, Target> {
    match target.entity {
        Some(id) if target.name.is_empty() && !target.is_player() => {
            let mut named = target.clone();
            set_name(&mut named, &env.level.entities, id);
            std::borrow::Cow::Owned(named)
        }
        _ => std::borrow::Cow::Borrowed(target),
    }
}

fn check_permission(source: &CommandSource, selector: &EntitySelector) -> Result<(), CommandError> {
    if selector.uses_selector && !source.allows_selectors() {
        return Err(CommandError::new(
            "argument.entity.selector.not_allowed",
            vec![],
        ));
    }
    Ok(())
}

/// `EntityArgument.getEntity`: exactly one.
pub fn single(
    env: &Env<'_>,
    source: &CommandSource,
    selector: &EntitySelector,
) -> Result<Target, CommandError> {
    let mut found = many(env, source, selector)?;
    if found.len() > 1 {
        // `findSinglePlayer`: not exactly one; `findSingleEntity`: more than one.
        let key = if selector.players_arg {
            "argument.entity.notfound.player"
        } else {
            "argument.entity.toomany"
        };
        return Err(CommandError::new(key, vec![]));
    }
    found
        .pop()
        .ok_or_else(|| CommandError::new("argument.entity.notfound.entity", vec![]))
}

/// A Fisher-Yates shuffle with a time-seeded xorshift (`@r` needs no cryptographic quality).
fn shuffle<T>(items: &mut [T]) {
    let mut state = hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0x9E37_79B9, |d| d.subsec_nanos() as u64 | 1);
    for i in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
}
