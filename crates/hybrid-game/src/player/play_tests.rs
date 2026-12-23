//! Exploit tests of the block handlers: fast break, reach and hit position checks.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use hybrid_base::slot_map::SlotKey;
use hybrid_base::{BlockPos, Vec3};
use hybrid_config::{GameMode, Profile};
use hybrid_data::block::{BlockState, ids as blocks};
use hybrid_protocol::SharedPacket;
use hybrid_protocol::packets::play::serverbound::{DigAction, Hand, UseItemOn};

use super::{Actor, Digging, GameData, PlayContext};
use crate::block::place::util::StateExt;
use crate::inventory::PlayerInventory;
use crate::item::ItemStack;
use crate::level::Level;
use crate::player::sink::PacketSink;
use crate::player::world::{PlayLevel, SoundSource};

/// A stone floor at y = -1 and air above.
#[derive(Default)]
struct TestLevel {
    world: Option<Box<Level>>,
    changed: HashMap<BlockPos, BlockState>,
    sounds: Vec<u16>,
    outside_border: bool,
    seeds: crate::seeds::Seeds,
}

impl PlayLevel for TestLevel {
    fn level(&self) -> Option<&Level> {
        self.world.as_deref()
    }
    fn level_mut(&mut self) -> Option<&mut Level> {
        self.world.as_deref_mut()
    }
    fn seeds(&self) -> &crate::seeds::Seeds {
        &self.seeds
    }
    fn block(&self, pos: BlockPos) -> BlockState {
        if let Some(level) = self.level() {
            return level.block(pos);
        }
        self.changed.get(&pos).copied().unwrap_or(if pos.y == -1 {
            blocks::STONE.default_state()
        } else {
            BlockState::AIR
        })
    }
    fn is_loaded(&self, _: BlockPos) -> bool {
        true
    }
    fn within_border(&self, _: BlockPos) -> bool {
        !self.outside_border
    }
    fn min_y(&self) -> i32 {
        -64
    }
    fn max_y(&self) -> i32 {
        319
    }
    fn set_block(&mut self, pos: BlockPos, state: BlockState, flags: u32) -> bool {
        if let Some(level) = self.level_mut() {
            return level.set_block(pos, state, flags);
        }
        self.changed.insert(pos, state);
        true
    }
    fn level_event(&mut self, _: Option<i32>, _: i32, _: BlockPos, _: i32) {}
    fn destroy_progress(&mut self, _: i32, _: BlockPos, _: i32) {}
    fn play_sound(&mut self, _: Option<i32>, _: Vec3, sound: u16, _: SoundSource, _: f32, _: f32) {
        self.sounds.push(sound);
    }
    fn spawn_item(&mut self, _: Vec3, _: ItemStack, _: Vec3, _: i16, _: Option<u128>) {}
    fn is_unobstructed(&self, _: BlockState, _: BlockPos) -> bool {
        true
    }
    fn random_float(&mut self) -> f32 {
        0.5
    }
    fn random_double(&mut self) -> f64 {
        0.5
    }
    fn random_boolean(&mut self) -> bool {
        false
    }
    fn random_int(&mut self, _: i32) -> i32 {
        0
    }

    fn lights_portal(&self, _: BlockPos, _: hybrid_base::Direction) -> bool {
        false
    }

    fn end_portal_frame_filled(&mut self, _: BlockPos) {}
}

#[derive(Default)]
struct Sink(Mutex<Vec<Vec<u8>>>);

impl PacketSink for Sink {
    fn send_body(&self, body: Vec<u8>) -> bool {
        self.0.lock().unwrap().push(body);
        true
    }
    fn send_shared(&self, _: &Arc<SharedPacket>) -> bool {
        true
    }
    fn close(&self) {}
    fn is_closed(&self) -> bool {
        false
    }
    fn latency_ms(&self) -> u32 {
        0
    }
}

fn actor(data: Option<&hybrid_gamedata::GameData>, game_mode: GameMode) -> Actor {
    Actor {
        entity: None,
        first_tick: false,
        network_id: 1,
        uuid: 1,
        pos: Vec3::new(0.5, 0.0, 0.5),
        eye_height: f64::from(1.62f32),
        y_rot: 0.0,
        x_rot: 90.0,
        on_ground: true,
        sneaking: false,
        game_mode,
        abilities: crate::survival::player::Abilities::of(game_mode),
        permission_level: 0,
        eyes_in_water: false,
        dig_speed: None,
        mining_fatigue: None,
        respawn_here: None,
        leads_mobs: false,
        ranges: crate::player::play::interaction_ranges(
            data,
            &PlayerInventory::default(),
            game_mode,
        ),
        own_mining: None,
        luck: 0.0,
        dead: false,
    }
}

/// Runs `f` with a play context over `level` for a player in `game_mode` holding `held`.
fn with_ctx(
    data: Option<&hybrid_gamedata::GameData>,
    level: &mut TestLevel,
    game_mode: GameMode,
    held: ItemStack,
    f: impl FnOnce(&mut PlayContext<'_>),
) -> PlayerInventory {
    with_hooks(data, level, game_mode, held, &crate::hooks::NoHooks, f)
}

/// [`with_ctx`] with plugin hooks.
fn with_hooks(
    game_data: Option<&hybrid_gamedata::GameData>,
    level: &mut TestLevel,
    game_mode: GameMode,
    held: ItemStack,
    hooks: &dyn crate::hooks::GameHooks,
    f: impl FnOnce(&mut PlayContext<'_>),
) -> PlayerInventory {
    let mut inventory = PlayerInventory::default();
    inventory.items[0] = held;
    let data = GameData::default();
    let mut drops = Vec::new();
    let mut swings = Vec::new();
    let mut ctx = PlayContext {
        hooks,
        survival: None,
        recipe_book: None,
        level,
        inventory: &mut inventory,
        actor: actor(game_data, game_mode),
        data: &data,
        spawn_protected: &|_| false,
        drops: &mut drops,
        swings: &mut swings,
        stats: None,
        advancements: None,
        connection: None,
        moved: Vec::new(),
    };
    f(&mut ctx);
    inventory
}

const FLOOR: BlockPos = BlockPos::new(1, -1, 0);

#[test]
fn player_break_drops_contents_once_when_physics_replaces_the_barrel() {
    use crate::hooks::{EventKind, GameHooks, NoHooks};
    use hybrid_data::item::ids::DIAMOND;

    struct Listen;
    impl GameHooks for Listen {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::BlockDrop
        }
    }

    let listeners: [&dyn GameHooks; 2] = [&NoHooks, &Listen];
    for hooks in listeners {
        let mut behaviours = crate::block::Behaviours::vanilla();
        let mut barrel = *behaviours.get(blocks::BARREL);
        barrel.affect_neighbors_after_removal = Some(|level, _, pos, _| {
            assert!(level.block(pos).is_air());
            level.set_block_and_update(pos, blocks::STONE.default_state());
        });
        behaviours.set(blocks::BARREL, barrel);
        let mut world = crate::level::tests::flat_level_with(behaviours);
        world.set_block_and_update(FLOOR, blocks::BARREL.default_state());
        let slots = crate::block::container::items_mut(&mut world, FLOOR).expect("barrel");
        *slots.first_mut().expect("first slot") = ItemStack::new(DIAMOND.0, 64);
        let mut level = TestLevel {
            world: Some(Box::new(world)),
            ..TestLevel::default()
        };
        with_hooks(
            None,
            &mut level,
            GameMode::Survival,
            ItemStack::EMPTY,
            hooks,
            |ctx| {
                assert!(ctx.destroy_block(FLOOR, None));
            },
        );
        let world = level.level().expect("world");
        assert!(world.block(FLOOR).is(blocks::STONE));
        assert!(world.block_entity(FLOOR).is_none());
        let diamonds: i32 = world
            .entities
            .all_items()
            .filter(|(_, item)| item.stack.item == DIAMOND.0)
            .map(|(_, item)| item.stack.count)
            .sum();
        assert_eq!(diamonds, 64);
    }
}

/// `anticheat.digging.fast-break-check` of a profile.
fn profile_rule(profile: Profile) -> bool {
    <hybrid_config::WorldRules as hybrid_config::RuleSet>::for_profile(profile)
        .digging
        .fast_break_check
}

/// A survival player that stops digging stone by hand at once does not break it with the stop
/// (less than 70 % done). The delayed destroy that follows counts the ticks since the dig
/// started (`incrementDestroyProgress(state, pos, gameTicks - delayedTickStart)`, since 26.4):
/// the block breaks once the whole dig time is over.
#[test]
fn stopped_dig_finishes_like_vanilla() {
    let game_data: Option<&hybrid_gamedata::GameData> = None;
    for profile in Profile::ALL {
        assert!(!profile_rule(profile), "{profile}");
    }
    let mut level = TestLevel::default();
    let sink = Sink::default();
    let mut digging = Digging::new();
    with_ctx(
        game_data,
        &mut level,
        GameMode::Survival,
        ItemStack::EMPTY,
        |ctx| {
            digging.handle_action(ctx, DigAction::StartDestroyBlock, FLOOR, 1, 1, &sink);
            digging.handle_action(ctx, DigAction::StopDestroyBlock, FLOOR, 1, 2, &sink);
        },
    );
    assert!(level.block(FLOOR).is(blocks::STONE), "not with the stop");
    // Stone by hand: 1.5 hardness, wrong tool → 1 / 1.5 / 100 per tick, 150 ticks.
    for _ in 0..140 {
        with_ctx(
            game_data,
            &mut level,
            GameMode::Survival,
            ItemStack::EMPTY,
            |ctx| {
                digging.tick(ctx, &sink);
            },
        );
    }
    assert!(
        level.block(FLOOR).is(blocks::STONE),
        "broke before its dig time"
    );
    for _ in 0..20 {
        with_ctx(
            game_data,
            &mut level,
            GameMode::Survival,
            ItemStack::EMPTY,
            |ctx| {
                digging.tick(ctx, &sink);
            },
        );
    }
    assert!(
        level.block(FLOOR).is_air(),
        "delayed destroy did not finish"
    );
}

/// `anticheat.digging.fast-break-check` (#180): a stop right after the start no longer breaks
/// the block on the next tick; the client gets the block back once the latency allowance is
/// over. A dig whose start reached the server late still finishes once the real progress is
/// complete.
#[test]
fn fast_break_check_rejects_start_stop() {
    let game_data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = TestLevel::default();
    let sink = Sink::default();
    let mut digging = Digging::new();
    digging.fast_break_check = true;
    let tick = |level: &mut TestLevel, digging: &mut Digging, n: u32| {
        for _ in 0..n {
            with_ctx(
                game_data,
                level,
                GameMode::Survival,
                ItemStack::EMPTY,
                |ctx| {
                    digging.tick(ctx, &sink);
                },
            );
        }
    };
    tick(&mut level, &mut digging, 200);
    with_ctx(
        game_data,
        &mut level,
        GameMode::Survival,
        ItemStack::EMPTY,
        |ctx| {
            digging.handle_action(ctx, DigAction::StartDestroyBlock, FLOOR, 1, 1, &sink);
            digging.handle_action(ctx, DigAction::StopDestroyBlock, FLOOR, 1, 2, &sink);
        },
    );
    let sent = sink.0.lock().unwrap().len();
    tick(&mut level, &mut digging, 30);
    assert!(
        level.block(FLOOR).is(blocks::STONE),
        "start-stop broke the block"
    );
    assert!(sink.0.lock().unwrap().len() > sent, "block not sent again");
    tick(&mut level, &mut digging, 200);
    assert!(
        level.block(FLOOR).is(blocks::STONE),
        "rejected dig finished later"
    );
    // Stone by hand takes 150 ticks; the server saw 80 of them before the stop.
    with_ctx(
        game_data,
        &mut level,
        GameMode::Survival,
        ItemStack::EMPTY,
        |ctx| {
            digging.handle_action(ctx, DigAction::StartDestroyBlock, FLOOR, 1, 3, &sink);
        },
    );
    tick(&mut level, &mut digging, 80);
    with_ctx(
        game_data,
        &mut level,
        GameMode::Survival,
        ItemStack::EMPTY,
        |ctx| {
            digging.handle_action(ctx, DigAction::StopDestroyBlock, FLOOR, 1, 4, &sink);
        },
    );
    assert!(level.block(FLOOR).is(blocks::STONE), "not with the stop");
    tick(&mut level, &mut digging, 70);
    assert!(
        level.block(FLOOR).is_air(),
        "lagged legit dig did not finish"
    );
}

/// `anticheat.digging.fast-break-check`: a client that looks away while digging (abort) and
/// back at the same block goes on digging it without a new start. Its stop counts from the
/// start like in Vanilla instead of being rejected, which put the block back again and again.
/// Once the block is gone, a new block at the same place needs its whole dig time again.
#[test]
fn fast_break_check_accepts_dig_resumed_after_abort() {
    let game_data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = TestLevel::default();
    let sink = Sink::default();
    let mut digging = Digging::new();
    digging.fast_break_check = true;
    let act = |level: &mut TestLevel, digging: &mut Digging, action, seq| {
        with_ctx(
            game_data,
            level,
            GameMode::Survival,
            ItemStack::EMPTY,
            |ctx| {
                digging.handle_action(ctx, action, FLOOR, 1, seq, &sink);
            },
        );
    };
    let tick = |level: &mut TestLevel, digging: &mut Digging, n: u32| {
        for _ in 0..n {
            with_ctx(
                game_data,
                level,
                GameMode::Survival,
                ItemStack::EMPTY,
                |ctx| {
                    digging.tick(ctx, &sink);
                },
            );
        }
    };
    tick(&mut level, &mut digging, 200);
    act(&mut level, &mut digging, DigAction::StartDestroyBlock, 1);
    tick(&mut level, &mut digging, 20);
    act(&mut level, &mut digging, DigAction::AbortDestroyBlock, 0);
    // Stone by hand takes 150 ticks, counted again from the client's return.
    tick(&mut level, &mut digging, 160);
    act(&mut level, &mut digging, DigAction::StopDestroyBlock, 2);
    tick(&mut level, &mut digging, 1);
    assert!(level.block(FLOOR).is_air(), "resumed dig was rejected");
    level.set_block(FLOOR, blocks::STONE.default_state(), 0);
    act(&mut level, &mut digging, DigAction::StopDestroyBlock, 3);
    tick(&mut level, &mut digging, 30);
    assert!(
        level.block(FLOOR).is(blocks::STONE),
        "new block broke without its dig time"
    );
}

/// `anticheat.digging.delayed-break-check`: a delayed destroy breaks the block only in reach,
/// inside the world border and outside the spawn protection. Vanilla breaks it anyway.
#[test]
fn delayed_break_checks_the_place_again() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Now {
        Same,
        Away,
        Protected,
        OutsideBorder,
    }
    for check in [false, true] {
        for now in [Now::Same, Now::Away, Now::Protected, Now::OutsideBorder] {
            let mut level = TestLevel::default();
            let sink = Sink::default();
            let mut digging = Digging::new();
            digging.delayed_break_check = check;
            let survival = GameMode::Survival;
            with_ctx(None, &mut level, survival, ItemStack::EMPTY, |ctx| {
                digging.handle_action(ctx, DigAction::StartDestroyBlock, FLOOR, 1, 1, &sink);
                digging.handle_action(ctx, DigAction::StopDestroyBlock, FLOOR, 1, 2, &sink);
            });
            level.outside_border = now == Now::OutsideBorder;
            let sent = sink.0.lock().unwrap().len();
            for _ in 0..160 {
                with_ctx(None, &mut level, survival, ItemStack::EMPTY, |ctx| {
                    if now == Now::Away {
                        ctx.actor.pos.x += 20.0;
                    }
                    if now == Now::Protected {
                        ctx.spawn_protected = &|_| true;
                    }
                    digging.tick(ctx, &sink);
                });
            }
            let stays = check && now != Now::Same;
            assert_eq!(!level.block(FLOOR).is_air(), stays, "{check} {now:?}");
            assert!(!digging.is_digging(), "{check} {now:?}");
            if stays {
                assert_eq!(sink.0.lock().unwrap().len(), sent + 1, "{now:?}");
            }
        }
    }
}

/// With Anti-Xray, a click, a dig or a pick on a covered block is not answered, whatever the
/// block is, and redstone ore there does not light up. An open side brings the answers back.
#[test]
fn covered_blocks_are_not_answered_with_anti_xray() {
    let pos = BlockPos::new(1, -63, 0);
    let above = BlockPos::new(1, -62, 0);
    for block in [blocks::REDSTONE_ORE, blocks::STONE] {
        for (hidden_below, open) in [(None, false), (Some(64), false), (Some(64), true)] {
            let mut world = crate::level::tests::flat_level();
            world.settings.hidden_below = hidden_below;
            // Grass blocks lie on top: no side of the block below them is open.
            for (x, z) in [(1, 0), (0, 0), (2, 0), (1, 1), (1, -1)] {
                for y in -64..=-62 {
                    world.set_block_and_update(
                        BlockPos::new(x, y, z),
                        blocks::STONE.default_state(),
                    );
                }
            }
            world.set_block_and_update(pos, block.default_state());
            if open {
                world.set_block_and_update(above, BlockState::AIR);
            }
            let mut level = TestLevel {
                world: Some(Box::new(world)),
                ..TestLevel::default()
            };
            let sink = Sink::default();
            let mut digging = Digging::new();
            let ore = ItemStack::new(hybrid_data::item::ids::REDSTONE_ORE.0, 1);
            let mut selected = 0;
            with_ctx(
                None,
                &mut level,
                GameMode::Survival,
                ItemStack::EMPTY,
                |ctx| {
                    ctx.actor.pos = Vec3::new(0.5, -61.0, 0.5);
                    digging.use_item_on(ctx, &use_on(pos, 0.5), &sink);
                    digging.handle_action(ctx, DigAction::StartDestroyBlock, pos, 1, 1, &sink);
                    digging.fast_break_check = true;
                    let below = BlockPos::new(1, -64, 0);
                    digging.handle_action(ctx, DigAction::StopDestroyBlock, below, 1, 2, &sink);
                    ctx.inventory.set(5, ore);
                    crate::player::PlayerData::placeholder()
                        .connection
                        .pick_item_from_block(pos, false, ctx);
                    selected = ctx.inventory.selected;
                },
            );
            let what = format!("{} {hidden_below:?} {open}", block.name());
            let shown = hidden_below.is_none() || open;
            let updates = |at: BlockPos| {
                let packet = hybrid_protocol::packets::play::clientbound::BlockUpdate {
                    pos: at,
                    state: i32::from(level.block(at).0),
                };
                let body = SharedPacket::of(&packet).body().to_vec();
                sink.0
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|b| **b == body)
                    .count()
            };
            assert_eq!(updates(pos) > 0, shown, "{what}");
            assert_eq!(
                updates(BlockPos::new(1, -64, 0)) > 0,
                hidden_below.is_none(),
                "{what}"
            );
            let is_ore = block == blocks::REDSTONE_ORE;
            assert_eq!(selected == 5, is_ore && shown, "{what}");
            if is_ore {
                let world = level.world.as_mut().expect("world");
                let state = world.block(pos);
                let nobody = <hybrid_world::entity::EntityId as SlotKey>::from_raw(
                    hybrid_base::slot_map::RawKey::from_bits(1 << 32).unwrap(),
                );
                crate::block::weather::redstone_ore_interact(world, state, pos, nobody);
                let lit = world.block(pos).flag(hybrid_data::block::property::LIT);
                assert_eq!(lit, shown, "{what}");
            }
        }
    }
}

/// Reach hacks: blocks beyond the interaction range can be neither broken nor used.
#[test]
fn out_of_reach_blocks_are_untouched() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let far = BlockPos::new(9, -1, 0);
    let mut level = TestLevel::default();
    let sink = Sink::default();
    let mut digging = Digging::new();
    with_ctx(
        data,
        &mut level,
        GameMode::Creative,
        ItemStack::EMPTY,
        |ctx| {
            digging.handle_action(ctx, DigAction::StartDestroyBlock, far, 1, 1, &sink);
        },
    );
    assert!(level.block(far).is(blocks::STONE));
    let stone = ItemStack::new(hybrid_data::item::ids::STONE.0, 1);
    with_ctx(data, &mut level, GameMode::Creative, stone, |ctx| {
        digging.use_item_on(ctx, &use_on(far, 0.5), &sink);
    });
    assert!(level.block(BlockPos::new(9, 0, 0)).is_air());
    // In range it works.
    let mut digging = Digging::new();
    with_ctx(
        data,
        &mut level,
        GameMode::Creative,
        ItemStack::EMPTY,
        |ctx| {
            digging.handle_action(ctx, DigAction::StartDestroyBlock, FLOOR, 1, 1, &sink);
        },
    );
    assert!(level.block(FLOOR).is_air());
}

fn use_on(pos: BlockPos, cursor_y: f32) -> UseItemOn {
    UseItemOn {
        hand: Hand::MainHand,
        pos,
        face: 1,
        cursor_x: 0.5,
        cursor_y,
        cursor_z: 0.5,
        inside: false,
        world_border_hit: false,
        sequence: 3,
    }
}

#[test]
fn bed_entry_syncs_the_head_immediately_for_both_players() {
    use hybrid_base::{ChunkPos, Direction};
    use hybrid_config::{RuleSet, WorldRules};
    use hybrid_data::block::property::{FACING, OCCUPIED, PART};
    use hybrid_data::block::values::BedPart;
    use hybrid_world::entity::{NetworkId, NewEntity};
    use hybrid_world::tracking::{
        ChunkTracker, EntityTracker, EntityUpdate, PathStep, TrackerInput, TrackerOutput,
        TrackerSettings, Viewer, inline_fork,
    };

    let mut world = crate::level::tests::flat_level();
    world.spawner_env.env.sky_darken = 11;
    let foot = BlockPos::new(1, -60, 1);
    let head = foot.relative(Direction::East);
    let bed = blocks::RED_BED.default_state().set(FACING, Direction::East);
    world.set_block(
        foot,
        bed.set(PART, BedPart::Foot),
        crate::level::update::NONE,
    );
    world.set_block(
        head,
        bed.set(PART, BedPart::Head),
        crate::level::update::NONE,
    );
    let start = Vec3::new(0.5, -60.0, 0.5);
    let mode = GameMode::Survival;
    let player = crate::block::spawner_tests::add_player(&mut world, start, mode);
    let other = NewEntity::new(
        hybrid_data::entity::ids::PLAYER,
        NetworkId(99),
        99,
        Vec3::new(3.5, -60.0, 3.5),
    );
    let observer = world.entities.store.spawn(other, |_| 1);
    let sink = Arc::new(Sink::default());
    let sleeper = world.entities.player_mut(player).expect("player");
    sleeper.connection.sink = sink.clone();
    let viewers = [player, observer].map(|entity| Viewer {
        entity,
        view_center: ChunkPos::new(0, 0),
        view_distance: 4,
        sent_radius: 4,
    });
    let rules = WorldRules::for_profile(Profile::Balanced);
    let mut tracker = ChunkTracker::new(TrackerSettings::new(4, 100, &rules.tracking));
    let mut track = |world: &mut Level| {
        let (view, seen) = world.entities.tracking_parts();
        let input = TrackerInput {
            entities: view.store,
            viewers: &viewers,
            chunk_pending: &|_, _| false,
            moved_viewers: &[],
            shown: &|_, _| None,
            update_scale: 1,
            threads: 1,
            fork: &inline_fork,
        };
        let mut out = TrackerOutput::default();
        tracker.update(&input, seen, &mut out);
        tracker.send_changes(&input, seen, &mut out);
        out
    };
    track(&mut world);
    let mut sync = crate::player::DataSync::default();
    sync.packed(&world.entities, player);
    let mut level = TestLevel {
        world: Some(Box::new(world)),
        ..TestLevel::default()
    };
    with_ctx(None, &mut level, mode, ItemStack::EMPTY, |ctx| {
        ctx.actor.pos = start;
        ctx.actor.entity = Some(player);
        Digging::new().use_item_on(ctx, &use_on(foot, 0.5625), sink.as_ref());
    });
    let world = level.level_mut().expect("world");
    crate::survival::run_block_uses(world, &crate::hooks::NoHooks);
    let p = world.entities.player(player).expect("player");
    assert!(world.block(foot).flag(OCCUPIED));
    let expected = [foot, foot.relative(Direction::Up)].map(|pos| {
        hybrid_protocol::frame::encode_body(
            &hybrid_protocol::packets::play::clientbound::BlockUpdate {
                pos,
                state: i32::from(world.block(pos).0),
            },
        )
    });
    assert!(sink.0.lock().unwrap().ends_with(&expected));
    let target = Vec3::new(2.5, -59.3125, 1.5);
    assert_eq!(
        p.connection.movement.pending_teleport().map(|(_, pos)| pos),
        Some(target)
    );
    let entity = world.entities.store.get(player).expect("sleeper");
    assert_eq!(entity.pos(), target);
    let network_id = entity.network_id().0;
    let out = track(world);
    let mut sent = out.messages().iter().filter(|m| m.entity == player);
    let movement = sent
        .find(|m| matches!(m.update, EntityUpdate::Pos { .. }))
        .expect("move");
    assert_eq!(
        out.viewers_of(movement, world.entities.seen_by()),
        &[observer]
    );
    assert!(matches!(
        movement.update,
        EntityUpdate::Pos {
            dx: 8192,
            dy: 2816,
            dz: 4096,
            step: Some(PathStep {
                start_immediately: true,
                ..
            }),
            ..
        }
    ));
    let data = sent
        .find(|m| m.update == EntityUpdate::Data)
        .expect("sleep data");
    for id in [player, observer] {
        assert!(out.viewers_of(data, world.entities.seen_by()).contains(&id));
    }
    let packet = sync
        .changes(&world.entities, player, network_id)
        .expect("pose and bed");
    let mut items = vec![6, 20, 2, 14, 11, 1];
    items.extend_from_slice(&head.as_long().to_be_bytes());
    items.push(0xff);
    assert!(packet.body().ends_with(&items));
}

#[test]
fn replacing_water_after_a_turn_uses_head_yaw_for_wall_torches() {
    use hybrid_base::Direction;
    use hybrid_data::block::property::FACING;
    use hybrid_data::item::ids::TORCH;

    let mut world = crate::level::tests::flat_level();
    let pos = BlockPos::new(2, 0, 2);
    for side in [Direction::North, Direction::South] {
        world.set_block_and_update(pos.relative(side), blocks::STONE.default_state());
    }
    world.set_block_and_update(pos, blocks::WATER.default_state());
    let mode = GameMode::Survival;
    let player =
        crate::block::spawner_tests::add_player(&mut world, Vec3::new(0.5, 0.0, 0.5), mode);
    let mut level = TestLevel {
        world: Some(Box::new(world)),
        ..TestLevel::default()
    };
    let inventory = with_ctx(None, &mut level, mode, ItemStack::new(TORCH.0, 2), |ctx| {
        ctx.actor.entity = Some(player);
        ctx.actor.y_rot = -168.609_38;
        ctx.actor.x_rot = 34.5;
        let mut packet = use_on(pos, 0.5);
        packet.face = 3;
        packet.cursor_z = 1.0;
        Digging::new().use_item_on(ctx, &packet, &Sink::default());
    });
    let torch = level.block(pos);
    assert!(torch.is(blocks::WALL_TORCH));
    assert_eq!(torch.get(FACING), Some(Direction::North));
    assert_eq!(inventory.items[0].count, 1);
}

/// Placing through walls with a forged hit location: a hit far outside the clicked block (or
/// a NaN one) is rejected; a real hit places the block and survival players lose the item.
#[test]
fn forged_hit_locations_are_rejected() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let stone = ItemStack::new(hybrid_data::item::ids::STONE.0, 2);
    let above = BlockPos::new(1, 0, 0);
    for cursor_y in [3.0, f32::NAN, f32::INFINITY] {
        let mut level = TestLevel::default();
        let sink = Sink::default();
        let mut digging = Digging::new();
        with_ctx(data, &mut level, GameMode::Survival, stone.clone(), |ctx| {
            digging.use_item_on(ctx, &use_on(FLOOR, cursor_y), &sink);
        });
        assert!(level.block(above).is_air(), "{cursor_y}");
    }
    let mut level = TestLevel::default();
    let sink = Sink::default();
    let mut digging = Digging::new();
    let inventory = with_ctx(data, &mut level, GameMode::Survival, stone, |ctx| {
        digging.use_item_on(ctx, &use_on(FLOOR, 1.0), &sink);
    });
    assert!(level.block(above).is(blocks::STONE));
    assert_eq!(inventory.items[0].count, 1);
}

#[test]
fn pending_teleport_keeps_block_and_stack_unchanged() {
    let stone = ItemStack::new(hybrid_data::item::ids::STONE.0, 2);
    let mut level = TestLevel::default();
    let mut digging = Digging::new();
    let inventory = with_ctx(None, &mut level, GameMode::Survival, stone, |ctx| {
        digging.handle_use_item_on(ctx, &use_on(FLOOR, 1.0), &Sink::default(), true, None);
    });
    assert!(level.block(BlockPos::new(1, 0, 0)).is_air());
    assert_eq!(inventory.items[0].count, 2);
}

#[test]
fn creative_slot_reads_live_inventory_before_cancellation() {
    use crate::hooks::{Event, EventKind, GameHooks, HookWorld, item_snbt};
    use hybrid_data::item::ids::{DIAMOND, STONE};

    struct Listener;
    impl GameHooks for Listener {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::InventoryCreative
        }

        fn event(&self, world: HookWorld<'_>, event: &mut Event) {
            let (player, inventory) = world.player.expect("acting player's inventory");
            assert_eq!(player, event.entity);
            if event.item == item_snbt(&ItemStack::new(DIAMOND.0, 3)) {
                assert_eq!(event.value, 36);
                assert!(inventory.items[0].is_empty());
                return;
            }
            assert_eq!(event.item, item_snbt(&ItemStack::new(STONE.0, 7)));
            assert_eq!(inventory.items[0], ItemStack::new(DIAMOND.0, 3));
            event.cancelled = true;
        }
    }

    let mut digging = Digging::new();
    let inventory = with_hooks(
        None,
        &mut TestLevel::default(),
        GameMode::Creative,
        ItemStack::EMPTY,
        &Listener,
        |ctx| {
            assert!(digging.set_creative_slot(ctx, 36, ItemStack::new(DIAMOND.0, 3)));
            assert!(!digging.set_creative_slot(ctx, 36, ItemStack::new(STONE.0, 7)));
            assert!(!digging.set_creative_slot(ctx, -1, ItemStack::new(STONE.0, 7)));
            assert_eq!(ctx.drops.as_slice(), []);
        },
    );
    assert_eq!(inventory.items[0], ItemStack::new(DIAMOND.0, 3));
}

/// Creative stacks above the item's stack size are refused (`handleSetCreativeModeSlot`).
#[test]
fn oversized_creative_stacks_are_refused() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = TestLevel::default();
    let mut digging = Digging::new();
    let inventory = with_ctx(
        data,
        &mut level,
        GameMode::Creative,
        ItemStack::EMPTY,
        |ctx| {
            // Stone stacks to 64; a diamond sword to 1.
            digging.set_creative_slot(ctx, 36, ItemStack::new(hybrid_data::item::ids::STONE.0, 65));
            digging.set_creative_slot(
                ctx,
                37,
                ItemStack::new(hybrid_data::item::ids::DIAMOND_SWORD.0, 2),
            );
            digging.set_creative_slot(ctx, 38, ItemStack::new(hybrid_data::item::ids::STONE.0, 64));
        },
    );
    assert!(inventory.items[0].is_empty());
    assert!(inventory.items[1].is_empty());
    assert_eq!(inventory.items[2].count, 64);
}

#[test]
fn pick_block_uses_live_slots_after_listener_writes() {
    use crate::hooks::{Event, EventKind, GameHooks, LentPlay};
    use hybrid_data::item::ids::{GOLD_INGOT, STONE};

    struct Pick;
    impl GameHooks for Pick {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::PlayerPickBlock
        }

        fn event_play(&self, play: &mut dyn LentPlay, event: &mut Event) {
            assert_eq!(event.extra, 12);
            let inventory = play.inventory_mut();
            inventory.items.swap(12, 14);
            event.extra = 14;
            event.value = 0;
        }
    }

    let inventory = with_hooks(
        None,
        &mut TestLevel::default(),
        GameMode::Survival,
        ItemStack::new(GOLD_INGOT.0, 4),
        &Pick,
        |ctx| {
            ctx.inventory.set(12, ItemStack::new(STONE.0, 7));
            crate::player::PlayerData::placeholder()
                .connection
                .pick_item_from_block(BlockPos::new(0, -1, 0), false, ctx);
        },
    );
    assert_eq!(inventory.get(0), &ItemStack::new(STONE.0, 7));
    assert_eq!(inventory.get(14), &ItemStack::new(GOLD_INGOT.0, 4));
    assert_eq!(inventory.items.iter().filter(|s| !s.is_empty()).count(), 2);
}

/// Creative slots are refused in survival (creative inventory packets from hacked clients).
#[test]
fn creative_slots_need_creative_mode() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let mut level = TestLevel::default();
    let mut digging = Digging::new();
    let inventory = with_ctx(
        data,
        &mut level,
        GameMode::Survival,
        ItemStack::EMPTY,
        |ctx| {
            digging.set_creative_slot(ctx, 36, ItemStack::new(hybrid_data::item::ids::STONE.0, 64));
        },
    );
    assert!(inventory.items[0].is_empty());
}

/// `SolidBucketItem`: placing powder snow leaves an empty bucket (the full one in creative)
/// and plays `item.bucket.empty_powder_snow`, not the block's place sound (#119).
#[test]
fn powder_snow_bucket_leaves_an_empty_bucket() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let bucket = ItemStack::new(hybrid_data::item::ids::POWDER_SNOW_BUCKET.0, 1);
    let above = BlockPos::new(1, 0, 0);
    for (mode, left) in [
        (GameMode::Survival, hybrid_data::item::ids::BUCKET),
        (
            GameMode::Creative,
            hybrid_data::item::ids::POWDER_SNOW_BUCKET,
        ),
    ] {
        let mut level = TestLevel::default();
        let sink = Sink::default();
        let mut digging = Digging::new();
        let inventory = with_ctx(data, &mut level, mode, bucket.clone(), |ctx| {
            digging.use_item_on(ctx, &use_on(FLOOR, 1.0), &sink);
        });
        assert!(level.block(above).is(blocks::POWDER_SNOW), "{mode:?}");
        assert_eq!(inventory.items[0].item, left.0, "{mode:?}");
        assert_eq!(inventory.items[0].count, 1, "{mode:?}");
        assert_eq!(
            level.sounds,
            vec![crate::block::sound_id("item.bucket.empty_powder_snow")],
            "{mode:?}"
        );
    }
}

/// `GameMasterBlockItem`: command, structure, jigsaw and test blocks are only placed by
/// creative players with permission level 2 (#119).
#[test]
fn game_master_blocks_need_creative_and_op() {
    use hybrid_data::item::ids as items;
    let data: Option<&hybrid_gamedata::GameData> = None;
    let above = BlockPos::new(1, 0, 0);
    for item in [
        items::COMMAND_BLOCK,
        items::CHAIN_COMMAND_BLOCK,
        items::REPEATING_COMMAND_BLOCK,
        items::STRUCTURE_BLOCK,
        items::JIGSAW,
        items::TEST_BLOCK,
        items::TEST_INSTANCE_BLOCK,
    ] {
        for (mode, permission, placed) in [
            (GameMode::Survival, 4, false),
            (GameMode::Creative, 1, false),
            (GameMode::Creative, 2, true),
        ] {
            let mut level = TestLevel::default();
            let sink = Sink::default();
            let mut digging = Digging::new();
            let inventory = with_ctx(data, &mut level, mode, ItemStack::new(item.0, 1), |ctx| {
                ctx.actor.permission_level = permission;
                digging.use_item_on(ctx, &use_on(FLOOR, 1.0), &sink);
            });
            let what = format!("{} {mode:?} {permission}", item.name());
            assert_eq!(!level.block(above).is_air(), placed, "{what}");
            assert_eq!(inventory.items[0].count, 1, "{what}");
        }
    }
}

/// Plugin hooks that cancel every left click on a block (a selection wand) and remember the
/// held item they were given.
#[derive(Default)]
struct DenyLeftClick(Mutex<Vec<String>>);

impl crate::hooks::GameHooks for DenyLeftClick {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        kind == crate::hooks::EventKind::PlayerInteract
    }

    fn player_interact(
        &self,
        _: crate::hooks::HookWorld<'_>,
        _: u128,
        action: u32,
        _: u32,
        item: &crate::item::ItemStack,
        _: Option<crate::hooks::InteractBlock>,
    ) -> bool {
        self.0
            .lock()
            .unwrap()
            .push(crate::item::item_id(item).name().to_owned());
        action != crate::hooks::codes::interact::LEFT_CLICK_BLOCK
    }
}

/// A cancelled `PlayerInteractEvent` `LEFT_CLICK_BLOCK` (`WorldEdit`'s wand setting pos1) keeps
/// the block in creative (instant break) and in survival, and the client gets it back.
#[test]
fn cancelled_left_click_keeps_the_block() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let axe = ItemStack::new(hybrid_data::item::ids::WOODEN_AXE.0, 1);
    for mode in [GameMode::Creative, GameMode::Survival] {
        let hooks = DenyLeftClick::default();
        let mut level = TestLevel::default();
        let sink = Sink::default();
        let mut digging = Digging::new();
        with_hooks(data, &mut level, mode, axe.clone(), &hooks, |ctx| {
            digging.handle_action(ctx, DigAction::StartDestroyBlock, FLOOR, 1, 1, &sink);
            digging.handle_action(ctx, DigAction::StopDestroyBlock, FLOOR, 1, 2, &sink);
        });
        for _ in 0..200 {
            with_hooks(data, &mut level, mode, axe.clone(), &hooks, |ctx| {
                digging.tick(ctx, &sink);
            });
        }
        assert!(level.block(FLOOR).is(blocks::STONE), "{mode:?}");
        assert!(
            !sink.0.lock().unwrap().is_empty(),
            "{mode:?}: block not sent back"
        );
        assert_eq!(
            hooks.0.lock().unwrap().first().map(String::as_str),
            Some("minecraft:wooden_axe"),
            "{mode:?}"
        );
    }
}

/// As on Paper, a hand the handlers of `BlockCanBuildEvent` or `BlockPlaceEvent` replaced stays
/// as they left it, and the block is placed.
#[test]
fn placement_keeps_a_hand_the_handlers_replaced() {
    use crate::hooks::{BlockPlaced, Event, EventKind, GameHooks, LentPlay};
    use hybrid_data::item::ids::{DIAMOND, STONE};

    struct Swap(EventKind);
    impl GameHooks for Swap {
        fn wants(&self, kind: EventKind) -> bool {
            kind == self.0
        }

        fn event_play(&self, play: &mut dyn LentPlay, event: &mut Event) {
            assert_eq!(event.kind, EventKind::BlockCanBuild);
            play.inventory_mut().items[0] = ItemStack::new(DIAMOND.0, 3);
        }

        fn block_place(
            &self,
            play: &mut dyn LentPlay,
            _: u128,
            _: BlockPos,
            _: BlockState,
            _: &BlockPlaced<'_>,
        ) -> bool {
            play.inventory_mut().items[0] = ItemStack::new(DIAMOND.0, 3);
            true
        }
    }

    for kind in [EventKind::BlockCanBuild, EventKind::BlockPlace] {
        let mut level = TestLevel::default();
        let inventory = with_hooks(
            None,
            &mut level,
            GameMode::Survival,
            ItemStack::new(STONE.0, 2),
            &Swap(kind),
            |ctx| {
                Digging::new().use_item_on(ctx, &use_on(FLOOR, 1.0), &Sink::default());
            },
        );
        assert!(level.block(BlockPos::new(1, 0, 0)).is(blocks::STONE));
        assert_eq!(inventory.items[0], ItemStack::new(DIAMOND.0, 3));
    }
}

/// `BlockPlaceEvent` handlers that write the target (the placed block again, as Bukkit's
/// `getBlock().setBlockData(getBlockData(), false)`, or another block): allowed, their block
/// stays and the item is used exactly once; cancelled, the target is reverted and the item kept.
#[test]
fn place_event_writes_at_the_target_neither_dupe_nor_lose_the_item() {
    use crate::hooks::{BlockPlaced, EventKind, GameHooks, LentPlay};
    use hybrid_data::item::ids::STONE;

    struct Rewrite {
        cancel: bool,
        with: Option<BlockState>,
    }
    impl GameHooks for Rewrite {
        fn wants(&self, kind: EventKind) -> bool {
            kind == EventKind::BlockPlace
        }

        fn block_place(
            &self,
            play: &mut dyn LentPlay,
            _: u128,
            pos: BlockPos,
            state: BlockState,
            _: &BlockPlaced<'_>,
        ) -> bool {
            let level = play.level_mut().expect("level");
            level.set_block(
                pos,
                self.with.unwrap_or(state),
                crate::level::update::CLIENTS,
            );
            !self.cancel
        }
    }

    let target = BlockPos::new(1, 0, 0);
    let glass = blocks::GLASS.default_state();
    for (cancel, with, placed, left) in [
        (false, None, blocks::STONE, 1),
        (true, None, blocks::AIR, 2),
        (false, Some(glass), blocks::GLASS, 1),
        (true, Some(glass), blocks::AIR, 2),
    ] {
        let mut world = crate::level::tests::flat_level_with(crate::block::Behaviours::vanilla());
        world.set_block_and_update(FLOOR, blocks::STONE.default_state());
        let mut level = TestLevel {
            world: Some(Box::new(world)),
            ..TestLevel::default()
        };
        let inventory = with_hooks(
            None,
            &mut level,
            GameMode::Survival,
            ItemStack::new(STONE.0, 2),
            &Rewrite { cancel, with },
            |ctx| {
                Digging::new().use_item_on(ctx, &use_on(FLOOR, 1.0), &Sink::default());
            },
        );
        let case = format!("cancel {cancel}, write {with:?}");
        assert!(level.block(target).is(placed), "{case}");
        assert_eq!(inventory.items[0], ItemStack::new(STONE.0, left), "{case}");
    }
}

/// Plugin hooks that cancel every block placement or every interaction.
struct Deny {
    place: bool,
    interact: bool,
}

impl crate::hooks::GameHooks for Deny {
    fn wants(&self, kind: crate::hooks::EventKind) -> bool {
        (self.interact && kind == crate::hooks::EventKind::PlayerInteract)
            || (self.place && kind == crate::hooks::EventKind::BlockPlace)
    }

    fn block_place(
        &self,
        _: &mut dyn crate::hooks::LentPlay,
        _: u128,
        _: BlockPos,
        _: BlockState,
        _: &crate::hooks::BlockPlaced<'_>,
    ) -> bool {
        !self.place
    }

    fn player_interact(
        &self,
        _: crate::hooks::HookWorld<'_>,
        _: u128,
        _: u32,
        _: u32,
        _: &ItemStack,
        _: Option<crate::hooks::InteractBlock>,
    ) -> bool {
        !self.interact
    }
}

fn spawn_protected(_: BlockPos) -> bool {
    true
}

/// How many `container_set_content` packets the player got.
fn inventory_resends(sink: &Sink) -> usize {
    use hybrid_protocol::Packet as _;
    let id = hybrid_protocol::packets::play::clientbound::ContainerSetContent::ID;
    sink.0
        .lock()
        .unwrap()
        .iter()
        .filter(|body| hybrid_protocol::codec::Reader::new(body).varint().ok() == Some(id))
        .count()
}

/// A denied placement the client predicted keeps the stack. Spawn protection sends only the
/// two block updates, like Vanilla 26.4 (no slot update: the client shows the predicted stack
/// until the next sync); a placement or use a plugin cancelled sends the inventory again so
/// the client does not keep the predicted stack.
#[test]
fn denied_placements_keep_the_stack() {
    let data: Option<&hybrid_gamedata::GameData> = None;
    let stone = ItemStack::new(hybrid_data::item::ids::STONE.0, 2);
    let above = BlockPos::new(1, 0, 0);
    let cases = [
        (
            "spawn protection",
            Deny {
                place: false,
                interact: false,
            },
            true,
            0,
        ),
        (
            "BlockPlaceEvent",
            Deny {
                place: true,
                interact: false,
            },
            false,
            1,
        ),
        (
            "PlayerInteractEvent",
            Deny {
                place: false,
                interact: true,
            },
            false,
            1,
        ),
    ];
    for (what, hooks, protected, resends) in cases {
        let mut level = TestLevel::default();
        let sink = Sink::default();
        let mut digging = Digging::new();
        let inventory = with_hooks(
            data,
            &mut level,
            GameMode::Survival,
            stone.clone(),
            &hooks,
            |ctx| {
                if protected {
                    ctx.spawn_protected = &spawn_protected;
                }
                digging.use_item_on(ctx, &use_on(FLOOR, 1.0), &sink);
            },
        );
        assert!(level.block(above).is_air(), "{what}");
        assert_eq!(inventory.items[0].count, 2, "{what}");
        assert_eq!(inventory_resends(&sink), resends, "{what}");
    }
    // `PlayerInteractEvent` `RIGHT_CLICK_AIR` cancelled: the caller sends the inventory again.
    let hooks = Deny {
        place: false,
        interact: true,
    };
    let mut level = TestLevel::default();
    let mut digging = Digging::new();
    with_hooks(data, &mut level, GameMode::Survival, stone, &hooks, |ctx| {
        assert!(digging.use_item(ctx, Hand::MainHand, 4, 0.0, 90.0));
    });
    assert!(digging.take_plugin_denied());
    assert!(!digging.take_plugin_denied());
}

/// A plugin's write to the player waits for the end of its packets: the packets after it that
/// change its stacks wait for the next tick, so they do not act on what the write replaces.
#[test]
fn packets_that_change_stacks_wait_for_a_queued_write_to_the_player() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    use hybrid_protocol::packets::play::serverbound::{DigAction, PlayerActionPacket};
    use hybrid_protocol::sets::ServerboundPlay;
    use hybrid_protocol::{Inbound, inbound_queue};

    use hybrid_data::item::ids::DIAMOND;

    use crate::player::Body;
    use crate::player::chat::ChatSettings;
    use crate::player::connection::{ChatContext, Connection, PlayerState};
    use crate::player::movement::MoveContext;

    #[derive(Default)]
    struct Queued(AtomicBool);
    impl crate::hooks::GameHooks for Queued {
        fn writes_wait(&self, _: u128) -> bool {
            self.0.load(Relaxed)
        }
    }

    let hooks = Queued::default();
    let settings = ChatSettings::default();
    let dropped = |waits: bool| {
        hooks.0.store(waits, Relaxed);
        let (tx, inbound) = inbound_queue(8);
        let mut conn = Connection::new(
            Arc::new(crate::player::NoSink),
            inbound,
            Vec3::ZERO,
            true,
            true,
            &settings,
            Arc::default(),
        );
        conn.movement.mark_client_loaded();
        for seq in 0..3 {
            let drop = PlayerActionPacket {
                action: DigAction::DropItem,
                pos: hybrid_protocol::types::BlockPos { x: 0, y: 0, z: 0 },
                direction: 0,
                sequence: 0,
            };
            assert!(tx.try_send(Inbound {
                seq,
                packet: ServerboundPlay::PlayerAction(drop),
            }));
        }
        let mut state = PlayerState {
            body: Body {
                pos: Vec3::ZERO,
                velocity: Vec3::ZERO,
                y_rot: 0.0,
                x_rot: 0.0,
                on_ground: true,
                horizontal_collision: false,
                fall_flying: false,
            },
            shift_key_down: false,
            sprinting: false,
            client: None,
            respawn: false,
            flying: false,
        };
        let rules = <hybrid_config::WorldRules as hybrid_config::RuleSet>::for_profile(
            hybrid_config::Profile::Vanilla,
        )
        .movement;
        let mut level = TestLevel::default();
        let held = ItemStack::new(DIAMOND.0, 5);
        let left = with_hooks(None, &mut level, GameMode::Survival, held, &hooks, |play| {
            let chat = ChatContext {
                uuid: 1,
                name: "Dropper",
                settings: &settings,
            };
            let ctx = MoveContext::new(&rules);
            conn.handle_packets(&mut state, ctx, chat, play, 8);
        });
        5 - left.items[0].count
    };
    assert_eq!(dropped(false), 3);
    assert_eq!(dropped(true), 1, "the other two come in the next ticks");
}

/// A container whose loot needs a structure search opens once the map is there, for a player
/// who could still open it then; until then its loot stays rolled up.
#[test]
fn a_container_opens_when_its_map_is_searched() {
    use crate::block::chest_loot::has_loot;
    use crate::map::search::tests::{map_barrel, world};
    let pos = BlockPos::new(1, 0, 0);
    for leaves in [false, true] {
        let mut world = world(true);
        map_barrel(&mut world, pos, 1);
        let start = Vec3::new(0.5, 0.0, 0.5);
        let player = crate::block::spawner_tests::add_player(&mut world, start, GameMode::Survival);
        let mut level = TestLevel {
            world: Some(Box::new(world)),
            ..TestLevel::default()
        };
        let sink = Sink::default();
        let mut digging = Digging::default();
        with_ctx(
            None,
            &mut level,
            GameMode::Survival,
            ItemStack::EMPTY,
            |ctx| {
                ctx.actor.entity = Some(player);
                digging.use_item_on(ctx, &use_on(pos, 1.0), &sink);
                assert!(digging.is_digging(), "it does not wait");
                assert!(ctx.inventory.container.is_none(), "it opened too early");
                assert!(has_loot(ctx.level.level().unwrap(), pos));
                if leaves {
                    ctx.actor.pos.x += 100.0;
                }
                let started = std::time::Instant::now();
                while digging.is_digging() {
                    assert!(started.elapsed().as_secs() < 120, "it never opens");
                    digging.tick(ctx, &sink);
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                assert_eq!(ctx.inventory.container.is_none(), leaves);
                assert_eq!(has_loot(ctx.level.level().unwrap(), pos), leaves);
            },
        );
    }
}

#[path = "flight_tests.rs"]
mod flight_tests;
