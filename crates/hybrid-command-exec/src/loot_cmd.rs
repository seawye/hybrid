//! `/loot` (Vanilla's `LootCommand`) and the loot context commands share: loot tables,
//! predicates and item modifiers by id or inline.

use crate::syntax::{LootSource, LootTarget, LootTool};
use hybrid_base::{BlockPos, Vec3};
use hybrid_command::Args;
use hybrid_command::error::{Arg as ErrArg, CommandError};
use hybrid_command::game_values::{GameValue, InlineOrId};
use hybrid_command::nbt_path::NbtPath;
use hybrid_game::item::ItemStack;
use hybrid_game::loot::{BlockLootContext, EntityLootContext, LootContext, LootRandom};
use hybrid_nbt::Tag;
use hybrid_protocol::text::{Arg, Component};
use hybrid_world::entity::EntityId;

use super::Env;
use super::exec::resolve_position;
use super::items::{self, ItemInput};
use super::select;
use super::source::CommandSource;
use super::tracker::Tracker;
use hybrid_game::loot::RollLoot as _;

fn missing(name: &str) -> CommandError {
    CommandError::new(
        "command.exception",
        vec![ErrArg::Str(format!("missing argument {name}"))],
    )
}

/// The error of a loot evaluation: a bundle weight overflow fails as Vanilla's unexpected
/// `ArithmeticException`, anything else is an invalid definition.
fn loot_error(e: String) -> CommandError {
    if e == hybrid_game::loot::CONTENTS_OVERFLOW {
        return CommandError::new("command.failed", vec![]);
    }
    CommandError::new("command.exception", vec![ErrArg::Str(e)])
}

/// A `ResourceOrIdArgument` value of `name`: the id or the inline definition as JSON.
pub fn resource_or_inline(
    args: &Args,
    name: &str,
) -> Result<(Option<String>, Option<serde_json::Value>), CommandError> {
    match args.game(name) {
        Some(GameValue::InlineOrId(InlineOrId::Id(id))) => Ok((Some(id.clone()), None)),
        Some(GameValue::InlineOrId(InlineOrId::Inline(tag))) => {
            Ok((None, Some(crate::nbt_json::nbt_to_json(tag))))
        }
        _ => Err(missing(name)),
    }
}

/// What a loot context of a command holds besides the level's data.
#[derive(Debug, Clone, Copy, Default)]
pub struct Params<'a> {
    pub origin: Option<Vec3>,
    pub this_entity: Option<EntityId>,
    pub tool: Option<&'a ItemStack>,
    pub entity: Option<&'a EntityLootContext<'a>>,
    /// `BLOCK_STATE` (`compute block`).
    pub block_state: Option<hybrid_data::block::BlockState>,
    /// `TARGET_ENTITY` (`compute entity`).
    pub target_entity: Option<EntityId>,
    /// The loot table's `random_sequence`: its random instead of the level's
    /// (`LootContext.Builder.create(randomSequence)`).
    pub sequence: Option<&'a str>,
}

/// Runs `f` with a loot context of the server's data at the command's level and the level's
/// random (`LootParams` without a seed), or the random of the table's sequence.
pub fn with_context<R>(
    env: &mut Env<'_>,
    params: Params<'_>,
    f: impl FnOnce(&hybrid_gamedata::GameData, &LootContext<'_>, &mut dyn LootRandom) -> R,
) -> R {
    let data = env.global.world.game();
    let global = env.global;
    let at = params.origin.map(|o| BlockPos::containing(o.x, o.y, o.z));
    let level = &mut *env.level;
    let biome: Option<String> = at.and_then(|at| {
        level
            .climate()
            .map(|c| c.biomes.get(level.biome(at)).name.clone())
    });
    let biome_matches = |entry: &str| biome.as_deref() == Some(entry);
    // `EnvironmentAttributeSystem` of the level: the biome at the origin, the dimension's
    // timelines on their clocks and the weather where the level can have it.
    let noise_biome = biome.clone();
    let world = env.world;
    let dimension_type = global.world.dimensions.kind(world).unwrap_or_default();
    let weather = global.world.dimensions.can_have_weather(world).then(|| {
        let w = level.weather();
        (w.rain(), w.thunder())
    });
    let environment = |attribute: u16, origin: Option<Vec3>| {
        let clocks = global.world.level.clocks();
        let clock_ticks = |clock: usize| clocks.total_ticks(clock);
        data.environment.float_value(
            attribute,
            &hybrid_gamedata::environment::Sample {
                dimension_type,
                biome: origin.and(noise_biome.as_deref()),
                clock_ticks: &clock_ticks,
                weather,
            },
        )
    };
    let item_in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let holder_set = |registry: &str, entry: &str| data.holder_set(registry, entry);
    let tool_level = |name: &str| {
        params
            .tool
            .map_or(0, |tool| data.enchantment_level(tool, name))
    };
    // Taken out while the level's random is borrowed for `f`.
    let entities = std::mem::take(&mut level.entities);
    let score = |id: EntityId, objective: &str| score_of(global, &entities, id, objective);
    let named_score = |holder: &str, objective: &str| named_score(global, holder, objective);
    let storage = |id: &str, path: &NbtPath| stored_number(global, id, path);
    let ctx = LootContext {
        origin: params.origin,
        this_entity: params.this_entity,
        block_state: params.block_state,
        tool: params.tool,
        enchantment_level: &tool_level,
        item_in_tag: &item_in_tag,
        enchanting: Some(&data.enchanting),
        holder_set: &holder_set,
        biome: Some(&biome_matches),
        entity: params.entity,
        weather: Some((level.is_raining(), level.is_thundering())),
        score: Some(&score),
        named_score: Some(&named_score),
        storage: Some(&storage),
        target_entity: params.target_entity,
        environment: Some(&environment),
        attacker: params.entity.and_then(|e| e.ids.attacker),
        direct_attacker: params.entity.and_then(|e| e.ids.direct_attacker),
        attacking_player: params.entity.and_then(|e| e.ids.attacking_player),
        ..LootContext::empty()
    };
    let mut random = level.lend_random();
    let level_ref = &*level;
    let result = crate::loot_world(
        env.frame.loot(),
        level_ref,
        &entities,
        params.this_entity,
        |world| {
            let ctx = LootContext {
                world: Some(world),
                ..ctx
            };
            match params.sequence {
                Some(key) => level_ref.with_random_sequence(key, |r| f(&data, &ctx, r)),
                None => f(&data, &ctx, &mut random),
            }
        },
    );
    level.restore_random(random);
    level.entities = entities;
    result
}

/// `ItemCommands.applyModifier`: the item modifier of `modifier` on a copy of `stack` in the
/// command's loot context, limited to the max stack size.
pub fn apply_modifier(
    env: &mut Env<'_>,
    source: &CommandSource,
    modifier: &(Option<String>, Option<serde_json::Value>),
    stack: &ItemStack,
) -> Result<ItemStack, CommandError> {
    let level_data = env.level.game_data_arc().cloned();
    let params = Params {
        origin: Some(source.pos),
        this_entity: own_local(source, env),
        ..Params::default()
    };
    let mut out = stack.clone();
    with_context(env, params, |data, ctx, rng| {
        data.loot.modify(
            level_data.as_deref(),
            modifier.0.as_deref(),
            modifier.1.as_ref(),
            &mut out,
            ctx,
            rng,
        )
    })
    .map_err(loot_error)?;
    let max = hybrid_game::item::max_stack_size(&out);
    if out.count > max {
        out.count = max;
    }
    Ok(out)
}

/// `EntityHasScoreCondition`: the score of the entity (a player by name, any other entity
/// by UUID) in `objective`.
pub fn score_of(
    global: &crate::Parts<'_>,
    entities: &hybrid_game::entities::Entities,
    id: EntityId,
    objective: &str,
) -> Option<i32> {
    let board = global.systems.game.scoreboard();
    if let Some(p) = entities.player(id) {
        return board.score(&p.profile.name, objective).map(|s| s.value);
    }
    let uuid = hybrid_protocol::types::Uuid(entities.store.get(id)?.uuid()).text();
    board.score(uuid.as_str(), objective).map(|s| s.value)
}

/// A named predicate as [`hybrid_gamedata::loot::ScoreChecks`] ([`test_predicate`] with
/// its bounds evaluated once), when it is one.
pub fn score_checks(
    game_data: Option<&hybrid_gamedata::GameData>,
    global: &crate::Parts<'_>,
    id: &str,
) -> Option<hybrid_gamedata::loot::ScoreChecks> {
    let data = &*global.world.game();
    let named_score = |holder: &str, objective: &str| named_score(global, holder, objective);
    let ctx = LootContext {
        named_score: Some(&named_score),
        ..LootContext::empty()
    };
    // The bounds read no random; a test of them in [`test_predicate`] draws none either.
    let mut rng = hybrid_base::random::LegacyRandom::new(0);
    data.loot.score_checks(game_data, id, &ctx, &mut rng)
}

/// [`hybrid_gamedata::loot::ScoreChecks::test`] with `this` as the entity: the scores of
/// [`score_of`], its holder name made once.
pub fn test_score_checks(
    checks: &hybrid_gamedata::loot::ScoreChecks,
    global: &crate::Parts<'_>,
    entities: &hybrid_game::entities::Entities,
    this: Option<EntityId>,
) -> bool {
    let Some(id) = this else {
        return false;
    };
    let board = global.systems.game.scoreboard();
    if let Some(p) = entities.player(id) {
        return checks.test(|objective| board.score(&p.profile.name, objective).map(|s| s.value));
    }
    let uuid = entities
        .store
        .get(id)
        .map(|e| hybrid_protocol::types::Uuid(e.uuid()).text());
    checks.test(|objective| {
        uuid.as_ref()
            .and_then(|u| board.score(u.as_str(), objective))
            .map(|s| s.value)
    })
}

/// The score of a holder name in an objective (`score` providers with a `fixed` name).
fn named_score(global: &crate::Parts<'_>, holder: &str, objective: &str) -> Option<i32> {
    global
        .systems
        .game
        .scoreboard()
        .score(holder, objective)
        .map(|s| s.value)
}

/// `StoredNumberAccess.getNumericTag`: the one numeric tag `path` selects in the command
/// storage `id`.
fn stored_number(global: &crate::Parts<'_>, id: &str, path: &NbtPath) -> Option<Tag> {
    let storage = global.systems.game.storage();
    super::nbt_ops::single_numeric(path, storage.get(id)?)
}

/// `LootItemCondition.test` of a predicate argument (`ResourceOrIdArgument.lootPredicate`)
/// with `this` as `THIS_ENTITY` at `origin` (`LootContextParamSets.COMMAND` and `SELECTOR`);
/// `weather` is the level's (raining, thundering); `chunks` are the level's blocks for
/// `location_check` (without them a block predicate holds).
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn test_predicate(
    game_data: Option<&hybrid_gamedata::GameData>,
    entities: &hybrid_game::entities::Entities,
    level: Option<&hybrid_game::level::Level>,
    global: &crate::Parts<'_>,
    loot: &dyn hybrid_game::loot::LootAccess,
    this: Option<EntityId>,
    origin: Vec3,
    weather: (bool, bool),
    predicate: (Option<&str>, Option<&serde_json::Value>),
    rng: &mut dyn LootRandom,
) -> Result<bool, String> {
    let data = &*global.world.game();
    let score = |id: EntityId, objective: &str| score_of(global, entities, id, objective);
    let named_score = |holder: &str, objective: &str| named_score(global, holder, objective);
    if predicate.1.is_none()
        && predicate
            .0
            .is_some_and(|id| data.loot.reads_only_scores(id))
    {
        // Only scores: no entity facts and no level to build.
        let ctx = LootContext {
            origin: Some(origin),
            this_entity: this,
            weather: Some(weather),
            score: Some(&score),
            named_score: Some(&named_score),
            ..LootContext::empty()
        };
        return data
            .loot
            .test_predicate(game_data, predicate.0, None, &ctx, rng);
    }
    let no_level = |_: &str| 0;
    let entity = this
        .and_then(|id| hybrid_game::mob::attack_facts(game_data, entities, id))
        .map(|facts| EntityLootContext {
            this: facts,
            attacker: None,
            direct_attacker: None,
            last_damage_player: None,
            source: None,
            types: &global.world.level.damage_types,
            tags: data,
            attacker_enchantment_level: &no_level,
            ids: hybrid_game::loot::LootEntities::default(),
        });
    let item_in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let holder_set = |registry: &str, entry: &str| data.holder_set(registry, entry);
    let storage = |id: &str, path: &NbtPath| stored_number(global, id, path);
    // `LocationCheck`: the block at the origin moved by the offset, if loaded.
    let at = BlockPos::containing(origin.x, origin.y, origin.z);
    let chunks = level.map(|l| &l.chunks);
    let neighbour = |dx: i32, dy: i32, dz: i32| {
        chunks
            .and_then(|c| c.block(at.offset(dx, dy, dz)))
            .map(hybrid_data::block::BlockState)
    };
    let neighbour: &dyn Fn(i32, i32, i32) -> Option<hybrid_data::block::BlockState> = &neighbour;
    let ctx = LootContext {
        origin: Some(origin),
        this_entity: this,
        neighbour: chunks.map(|_| neighbour),
        item_in_tag: &item_in_tag,
        enchanting: Some(&data.enchanting),
        holder_set: &holder_set,
        entity: entity.as_ref(),
        weather: Some(weather),
        score: Some(&score),
        named_score: Some(&named_score),
        storage: Some(&storage),
        ..LootContext::empty()
    };
    match level {
        Some(level) => crate::loot_world(loot, level, entities, this, |world| {
            let ctx = LootContext {
                world: Some(world),
                ..ctx
            };
            data.loot
                .test_predicate(game_data, predicate.0, predicate.1, &ctx, rng)
        }),
        None => data
            .loot
            .test_predicate(game_data, predicate.0, predicate.1, &ctx, rng),
    }
}

/// `getSourceHandItem`.
fn hand_item(
    env: &Env<'_>,
    source: &CommandSource,
    offhand: bool,
) -> Result<ItemStack, CommandError> {
    let own = super::dispatch::self_target(env, source)?;
    if own.kind.info().attributes.is_empty() {
        return Err(CommandError::new(
            "commands.drop.no_held_items",
            vec![ErrArg::Component(Box::new(own.display(env.global)))],
        ));
    }
    let player = own.entity.and_then(|id| env.level.entities.player(id));
    Ok(player.map_or(ItemStack::EMPTY, |p| {
        if offhand {
            p.inventory.offhand.clone()
        } else {
            p.inventory.selected_item().clone()
        }
    }))
}

fn tool(
    t: LootTool,
    args: &Args,
    source: &CommandSource,
    env: &Env<'_>,
) -> Result<ItemStack, CommandError> {
    match t {
        LootTool::Empty => Ok(ItemStack::EMPTY),
        LootTool::Item => ItemInput::of(args, "tool", env)?.create(1),
        LootTool::MainHand => hand_item(env, source, false),
        LootTool::OffHand => hand_item(env, source, true),
    }
}

/// The source's own entity when it is in this world.
pub fn own_local(source: &CommandSource, env: &Env<'_>) -> Option<EntityId> {
    source
        .entity
        .as_ref()
        .filter(|e| e.world == env.world)
        .and_then(|e| e.id)
}

/// Rolls a table given by `loot_table` (id or inline).
fn roll_arg(
    args: &Args,
    env: &mut Env<'_>,
    params: Params<'_>,
) -> Result<Vec<ItemStack>, CommandError> {
    let (id, inline) = resource_or_inline(args, "loot_table")?;
    let sequence = id.as_deref().and_then(|id| {
        env.global
            .world
            .game()
            .loot
            .random_sequence(id)
            .map(str::to_owned)
    });
    let params = Params {
        sequence: sequence.as_deref(),
        ..params
    };
    let mut out = Vec::new();
    let result = with_context(env, params, |data, ctx, rng| match (&id, &inline) {
        (Some(id), _) => data
            .loot
            .roll_keeping_empty(Some(data), id, ctx, rng, &mut out),
        (None, Some(json)) => data.loot.roll_inline(Some(data), json, ctx, rng, &mut out),
        (None, None) => Ok(()),
    });
    result.map_err(loot_error)?;
    Ok(out)
}

/// The drops of a source, with the table id for the messages of `mine` and `kill`.
fn drops(
    src: LootSource,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<(Vec<ItemStack>, Option<String>), CommandError> {
    let this = own_local(source, env);
    match src {
        LootSource::Loot => {
            let params = Params {
                origin: Some(source.pos),
                this_entity: this,
                ..Params::default()
            };
            Ok((roll_arg(args, env, params)?, None))
        }
        LootSource::Fish(t) => {
            let pos = block_pos(args, "pos", source)?;
            let tool = tool(t, args, source, env)?;
            let params = Params {
                origin: Some(center(pos)),
                this_entity: this,
                tool: Some(&tool),
                ..Params::default()
            };
            Ok((roll_arg(args, env, params)?, None))
        }
        LootSource::Mine(t) => mine_drops(t, args, source, env, this),
        LootSource::Kill => kill_drops(args, source, env, this),
    }
}

/// The drops of `loot ... mine`, with the block table id.
fn mine_drops(
    t: LootTool,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
    this: Option<EntityId>,
) -> Result<(Vec<ItemStack>, Option<String>), CommandError> {
    let pos = block_pos(args, "pos", source)?;
    let tool = tool(t, args, source, env)?;
    let state = env.level.block(pos);
    let name = state.block().info().name;
    let (ns, path) = hybrid_data::registry::split_identifier(name);
    let table = format!("{ns}:blocks/{path}");
    let data = env.global.world.game();
    if state.is_air() || !data.loot.contains(&table) {
        return Err(CommandError::new(
            "commands.drop.no_loot_table.block",
            vec![ErrArg::Component(Box::new(Component::translatable(
                format!("block.{ns}.{path}"),
                vec![],
            )))],
        ));
    }
    let entity = env.level.block_entity(pos).cloned();
    let kept = env.level.block_entities.kept_components(pos).cloned();
    let components = |id: u16| {
        entity
            .as_ref()
            .and_then(|e| hybrid_game::level::collect_component_with(e, kept.as_ref(), id))
    };
    let block_entity_nbt = || {
        entity
            .as_ref()
            .map(|e| hybrid_game::level::block_entity_save_full(e, kept.as_ref(), state, pos))
    };
    let item_in_tag = |item: u16, tag: &str| data.item_in_tag(item, tag);
    let tool_level = |name: &str| data.enchantment_level(&tool, name);
    let ctx = BlockLootContext {
        state,
        tool: &tool,
        enchantment_level: &tool_level,
        item_in_tag: &item_in_tag,
        explosion_radius: None,
        this_present: this.is_some(),
        entity: None,
        block_entity: Some(&components),
        this_entity: this,
        origin: Some(center(pos)),
        block_entity_nbt: Some(&block_entity_nbt),
        world: None,
    };
    let mut out = Vec::new();
    let level = &mut *env.level;
    let mut random = level.lend_random();
    {
        let level = &*level;
        crate::loot_world(env.frame.loot(), level, &level.entities, this, |world| {
            let ctx = BlockLootContext {
                world: Some(world),
                ..ctx
            };
            // `location_check` sees the blocks around (the other half of a double plant).
            data.loot
                .roll_block(level, pos, &ctx, &mut random, &mut out);
        });
    }
    level.restore_random(random);
    Ok((out, Some(table)))
}

/// The drops of `loot ... kill`, with the entity table id.
fn kill_drops(
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
    this: Option<EntityId>,
) -> Result<(Vec<ItemStack>, Option<String>), CommandError> {
    let target = select::single(
        env,
        source,
        args.selector("target").ok_or_else(|| missing("target"))?,
    )?;
    let name = target.kind.name();
    let (ns, path) = hybrid_data::registry::split_identifier(name);
    let table = format!("{ns}:entities/{path}");
    let data = env.global.world.game();
    let Some(id) = target.entity.filter(|_| data.loot.contains(&table)) else {
        return Err(CommandError::new(
            "commands.drop.no_loot_table.entity",
            vec![ErrArg::Component(Box::new(target.display(env.global)))],
        ));
    };
    let ents = &env.level.entities;
    let Some(this_facts) = hybrid_game::mob::attack_facts(env.level.game_data(), ents, id)
    else {
        return Err(CommandError::new(
            "commands.drop.no_loot_table.entity",
            vec![ErrArg::Component(Box::new(target.display(env.global)))],
        ));
    };
    let killer =
        this.and_then(|k| hybrid_game::mob::attack_facts(env.level.game_data(), ents, k));
    let player = this
        .filter(|&k| ents.player(k).is_some())
        .and_then(|k| hybrid_game::mob::attack_facts(env.level.game_data(), ents, k));
    let types = &env.global.world.level.damage_types;
    // `ATTACKING_ENTITY` is the command's entity: its Looting counts.
    let killer_equipment = this
        .map(|k| hybrid_game::mob::attack_equipment(ents, k))
        .unwrap_or_default();
    let killer_level = |name: &str| data.equipment_enchantment_level(&killer_equipment, name);
    let entity = EntityLootContext {
        this: this_facts,
        attacker: killer,
        direct_attacker: killer,
        last_damage_player: player,
        source: Some(hybrid_gamedata::predicate::SourceFacts {
            kind: types.magic,
            is_direct: true,
            direct: None,
            cause: None,
        }),
        types,
        tags: &*data,
        attacker_enchantment_level: &killer_level,
        ids: hybrid_game::loot::LootEntities {
            attacker: this,
            direct_attacker: this,
            attacking_player: this.filter(|&k| ents.player(k).is_some()),
        },
    };
    let sequence = data.loot.random_sequence(&table).map(str::to_owned);
    let params = Params {
        origin: Some(source.pos),
        this_entity: Some(id),
        entity: Some(&entity),
        sequence: sequence.as_deref(),
        ..Params::default()
    };
    let mut out = Vec::new();
    with_context(env, params, |data, ctx, rng| {
        data.loot
            .roll_keeping_empty(Some(data), &table, ctx, rng, &mut out)
    })
    .map_err(loot_error)?;
    Ok((out, Some(table)))
}

fn block_pos(args: &Args, name: &str, source: &CommandSource) -> Result<BlockPos, CommandError> {
    let c = args.coordinates(name).ok_or_else(|| missing(name))?;
    let p = resolve_position(source, c);
    Ok(BlockPos::containing(p.x, p.y, p.z))
}

fn center(pos: BlockPos) -> Vec3 {
    Vec3::new(
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    )
}

/// `BlockItemAccessor.getContainer`: the container block entity at `pos`.
fn container(
    env: &Env<'_>,
    pos: BlockPos,
) -> Result<hybrid_game::block::ContainerRef, CommandError> {
    if hybrid_game::block::ContainerRef::at(env.level, pos).is_none() {
        return Err(CommandError::new(
            "commands.item.target.not_a_container",
            vec![ErrArg::Int(pos.x), ErrArg::Int(pos.y), ErrArg::Int(pos.z)],
        ));
    }
    Ok(hybrid_game::block::ContainerRef::Block(pos))
}

/// `canMergeItems`.
fn can_merge(a: &ItemStack, b: &ItemStack) -> bool {
    a.count <= hybrid_game::item::max_stack_size(a) && a.same_item_same_components(b)
}

/// Puts the drops where the target says; tracks the used drops.
fn output(
    target: LootTarget,
    drops: &[ItemStack],
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
    used: &mut Tracker<ItemStack>,
) -> Result<(), CommandError> {
    match target {
        LootTarget::Give => {
            let players = select::many(
                env,
                source,
                args.selector("players").ok_or_else(|| missing("players"))?,
            )?;
            // `Inventory.add` takes no empty stack.
            for drop in drops.iter().filter(|d| !d.is_empty()) {
                for player in &players {
                    let stack = drop.clone();
                    let added = if let Some((level, id)) = env.target_level(player) {
                        let Some(p) = level.entities.player_mut(id) else {
                            continue;
                        };
                        let infinite = p.game_mode == hybrid_config::GameMode::Creative;
                        let mut s = stack;
                        let added = p.inventory.add(None, &mut s, infinite);
                        send_inventory(&mut level.entities, id);
                        added
                    } else {
                        items::on_player(env, player, move |level, id| {
                            if let Some(p) = level.entities.player_mut(id) {
                                let infinite = p.game_mode == hybrid_config::GameMode::Creative;
                                let mut s = stack;
                                p.inventory.add(None, &mut s, infinite);
                                send_inventory(&mut level.entities, id);
                            }
                        });
                        true
                    };
                    if added {
                        used.track(drop, 1);
                    }
                }
            }
        }
        LootTarget::Spawn => {
            let c = args
                .coordinates("targetPos")
                .ok_or_else(|| missing("targetPos"))?;
            let pos = resolve_position(source, c);
            for drop in drops {
                if drop.is_empty() {
                    // An empty item entity takes its seed and is gone on its first tick.
                    hybrid_game::seeds::new_entity_uuid(&env.level.seeds);
                    used.track(drop, 1);
                    continue;
                }
                // `new ItemEntity(level, x, y, z, stack)`: the motion comes from the item's own
                // random, not the level's.
                hybrid_game::block::spawn_item_moving(
                    env.level,
                    pos,
                    drop.clone(),
                    None,
                    10,
                    None,
                );
                used.track(drop, 1);
            }
        }
        LootTarget::Insert => {
            let pos = block_pos(args, "targetPos", source)?;
            let c = container(env, pos)?;
            for drop in drops {
                // `distributeToContainer`.
                let mut stack = drop.clone();
                let mut changed = false;
                let size = c.size(env.level);
                for slot in 0..size {
                    if stack.is_empty() {
                        break;
                    }
                    if !c.can_place(env.level, slot, &stack) {
                        continue;
                    }
                    let current = c.get(env.level, slot);
                    if current.is_empty() {
                        c.set(env.level, slot, std::mem::take(&mut stack));
                        changed = true;
                        break;
                    }
                    if can_merge(&current, &stack) {
                        let space = hybrid_game::item::max_stack_size(&stack) - current.count;
                        let n = stack.count.min(space);
                        if let Some(cur) = c.get_mut(env.level, slot) {
                            cur.count += n;
                        }
                        stack.count -= n;
                        changed = true;
                    }
                }
                if changed {
                    c.set_changed(env.level);
                    used.track(drop, 1);
                }
            }
        }
        LootTarget::ReplaceBlock => {
            let pos = block_pos(args, "targetPos", source)?;
            let c = container(env, pos)?;
            let start = slot_arg(args)?;
            let count = args
                .int("count")
                .copied()
                .map_or(drops.len(), |n| usize::try_from(n).unwrap_or(0));
            let size = c.size(env.level);
            let Some(start) = usize::try_from(start).ok().filter(|&s| s < size) else {
                return Err(CommandError::new(
                    "commands.item.target.no_such_slot",
                    vec![ErrArg::Int(start)],
                ));
            };
            for i in 0..count {
                let slot = start + i;
                let add = drops.get(i).cloned().unwrap_or_default();
                if slot < size && c.can_place(env.level, slot, &add) {
                    c.set(env.level, slot, add.clone());
                    used.track(&add, 1);
                }
            }
        }
        LootTarget::ReplaceEntity => {
            let targets = select::many(
                env,
                source,
                args.selector("entities")
                    .ok_or_else(|| missing("entities"))?,
            )?;
            let start = slot_arg(args)?;
            let count = args
                .int("count")
                .copied()
                .map_or(drops.len(), |n| usize::try_from(n).unwrap_or(0));
            for t in &targets {
                let Some(id) = t.entity else {
                    continue;
                };
                for i in 0..count {
                    let add = drops.get(i).cloned().unwrap_or_default();
                    let index = start.saturating_add(i32::try_from(i).unwrap_or(i32::MAX));
                    if let Some(slot) = items::entity_slot(&env.level.entities, id, index)
                        && items::slot_set(env.level, id, slot, add.clone())
                    {
                        used.track(&add, 1);
                    }
                }
                items::sync_inventory(&mut env.level.entities, id);
            }
        }
    }
    Ok(())
}

/// The `slot` argument (`SlotArgument`: one slot).
fn slot_arg(args: &Args) -> Result<i32, CommandError> {
    match args.game("slot") {
        Some(GameValue::Slot(slot)) => Ok(*slot),
        _ => args.int("slot").copied().ok_or_else(|| missing("slot")),
    }
}

/// `/loot <target> <source>`.
pub fn run(
    target: LootTarget,
    src: LootSource,
    args: &Args,
    source: &CommandSource,
    env: &mut Env<'_>,
) -> Result<i32, CommandError> {
    let (drops, table) = drops(src, args, source, env)?;
    let mut used = Tracker::<ItemStack>::default();
    output(target, &drops, args, source, env, &mut used)?;
    used.feedback(source, env, false, false, None, |one, n, _| {
        match (one, &table) {
            (Some(drop), None) => Component::translatable_args(
                "commands.drop.success.single",
                vec![
                    Arg::Int(drop.count),
                    Arg::from(items::item_display(drop, None)),
                ],
            ),
            (None, None) => {
                Component::translatable_args("commands.drop.success.multiple", vec![Arg::Int(n)])
            }
            (Some(drop), Some(table)) => Component::translatable_args(
                "commands.drop.success.single_with_table",
                vec![
                    Arg::Int(drop.count),
                    Arg::from(items::item_display(drop, None)),
                    Arg::String(table.clone()),
                ],
            ),
            (None, Some(table)) => Component::translatable_args(
                "commands.drop.success.multiple_with_table",
                vec![Arg::Int(n), Arg::String(table.clone())],
            ),
        }
    })
}

/// [`items::sync_inventory`] without the container listener: the slots only (`Inventory.add` of
/// `/loot give`, which leaves `inventory_changed` to the player's next tick like Vanilla). With
/// a container open, the open menu's broadcast in the player's tick sends the change.
fn send_inventory(entities: &mut hybrid_game::entities::Entities, id: EntityId) {
    if let Some(player) = entities.player_mut(id)
        && player.inventory.container.is_none()
    {
        let sink = std::sync::Arc::clone(&player.connection.sink);
        player.inventory.broadcast_changes(sink.as_ref());
    }
}
