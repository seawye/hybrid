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
            hybrid_protocol::types::Uuid(self.uuid).to_string()
        }
    }

    /// `getDisplayName`: the name in its team's format, showing the entity on hover, its
    /// UUID as insertion (players: their name, with a click that suggests `/tell`).
    pub fn display(&self, global: &Parts<'_>) -> Component {
        if self.is_player() {
            return crate::scoreboard::display_name(global, &self.name, self.uuid);
        }
        let name = self.custom.as_deref().cloned().unwrap_or_else(|| {
            let key = self.type_key.as_deref().map_or_else(
                || format!("entity.{}", self.kind.name().replace(':', ".")),
                str::to_owned,
            );
            Component::translatable(key, vec![])
        });
        let uuid = hybrid_protocol::types::Uuid(self.uuid).to_string();
        let board = global.systems.game.scoreboard();
        match board.team_of(&uuid) {
            Some(team) => team.format_name(name.clone()),
            None => name.clone(),
        }
        .hover(hybrid_protocol::text::HoverEvent::ShowEntity {
            id: self.kind.name().to_owned(),
            uuid: self.uuid,
            name: Some(name),
        })
        .insertion(uuid)
    }

    /// The entity as a command source entity.
    pub fn source_entity(&self, global: &Parts<'_>) -> SourceEntity {
        SourceEntity {
            uuid: self.uuid,
            world: self.world,
            id: self.entity,
            kind: self.kind,
            name: self.name.clone(),
            display: self.display(global),
            eye_height: f64::from(self.kind.info().eye_height),
        }
    }
}

/// The English name of a type without a custom name (`EntityType.getDescription`): the words
/// of its path, capitalised.
pub fn type_name(kind: EntityTypeId) -> String {
    title_words(kind.name().rsplit(':').next().unwrap_or(""))
}

/// The words of a path (`oak_log`), capitalised (`Oak Log`).
fn title_words(path: &str) -> String {
    path.split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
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
    let name = match type_key.as_deref().and_then(|k| k.rsplit('.').next()) {
        _ if item_key.is_some() => item_key
            .as_deref()
            .and_then(|k| k.rsplit('.').next())
            .map_or(name, title_words),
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
    let mut all: Vec<Target> = global
        .roster
        .players
        .snapshot()
        .into_iter()
        .map(|p| {
            let here = local
                .iter()
                .find(|l| l.0 == p.uuid.0)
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
        })
        .collect();
    // Players of this world without a player list entry (the parity harness's players).
    for &(uuid, id, ..) in &local {
        if !all.iter().any(|t| t.uuid == uuid)
            && let Some(t) = self::local(entities, world, id)
        {
            all.push(t);
        }
    }
    all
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
}

fn has_tag(tags: &[String], tag: &str) -> bool {
    if tag.is_empty() {
        tags.is_empty()
    } else {
        tags.iter().any(|t| t == tag)
    }
}

/// Reject tag misses before building names and display data. Never skip a preceding
/// predicate, which may consume randomness.
fn matching_local(
    selector: &EntitySelector,
    ctx: &Ctx<'_>,
    world: WorldId,
    id: EntityId,
) -> Option<Target> {
    for filter in &selector.filters {
        match filter {
            Filter::Tag { tag, inverted }
                if has_tag(ctx.entities.tags_of(id), tag) == *inverted =>
            {
                return None;
            }
            Filter::Predicate { .. } => break,
            _ => {}
        }
    }
    let target = local_target(ctx.entities, world, id, ctx.filter_name)?;
    matches(ctx.level.game_data(), selector, &target, ctx).then_some(target)
}

/// Whether a target passes the selector's predicates (`EntitySelector.getPredicate`).
fn matches(
    data: Option<&hybrid_gamedata::GameData>,
    selector: &EntitySelector,
    target: &Target,
    ctx: &Ctx<'_>,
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
    selector
        .filters
        .iter()
        .all(|filter| filter_matches(data, filter, target, ctx))
}

fn filter_matches(
    game_data: Option<&hybrid_gamedata::GameData>,
    filter: &Filter,
    target: &Target,
    ctx: &Ctx<'_>,
) -> bool {
    let systems = &ctx.global.systems;
    match filter {
        Filter::Alive => match target.entity.and_then(|id| ctx.entities.player(id)) {
            Some(p) => !p.survival.is_dead_or_dying(),
            None => true,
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
                .in_tag("minecraft:entity_type", tag, target.kind.name())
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
            let origin = target.place.map_or(ctx.origin, |p| p.0);
            let mut rng = hybrid_base::random::LegacyRandom::new(
                ctx.global.world.level.game_time() ^ (target.uuid as i64),
            );
            let weather = {
                let w = ctx.global.world.level.weather();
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
                &(Some(id.clone()), None),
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
        select(selector, source, env).into_iter().next()
    })
}

/// `EntitySelector.findEntities`. The caller checks counts and the selector permission.
pub fn select(selector: &EntitySelector, source: &CommandSource, env: &Env<'_>) -> Vec<Target> {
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
        return current(selector, source, env, true).into_iter().collect();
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
    Ok(select(selector, source, env).len())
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
                found.push(|| named(t, ctx, id));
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
            found.push(|| named(t, ctx, id));
        }
    }
    if !selector.world_limited {
        for (world, level) in env.other_levels() {
            let ctx = Ctx {
                entities: &level.entities,
                level,
                global,
                loot: ctx.loot,
                origin,
                aabb: ctx.aabb,
                filter_name: ctx.filter_name,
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
