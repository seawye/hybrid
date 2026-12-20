//! Player clicks: using items on blocks and entities.

use super::{GameWorld, NoSink};
use hybrid_base::BlockPos;
use hybrid_base::Vec3;
use hybrid_data::block::BlockState;
use hybrid_game::player::{Actor, PlayerData};
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::{EntityId, Rotation};
use std::sync::Arc;

impl GameWorld {
    /// `ServerPlayerGameMode.useItemOn` (through `handleUseItemOn`) or `START_DESTROY_BLOCK`
    /// of a scenario player, on the real packet handlers.
    /// [`ScenarioWorld::player_use`]; `true` when the `use_item` packet handler took the use
    /// of an `air` click.
    pub(super) fn click(&mut self, click: &crate::scenario::PlayerUse) -> Result<bool, String> {
        use hybrid_game::player::PlayContext;
        use hybrid_protocol::packets::play::serverbound::{DigAction, UseItemOn};
        let id = self.named(&click.entity)?;
        let op = self.ops.contains(&id);
        let face = click_face(&click.face)?;
        let stack = click_stack(click)?;
        let data = self.level.game_data_arc().cloned().ok_or("no game data")?;
        let (pos, rot, row, network_id, uuid, on_ground) = {
            let e = self
                .level
                .entities
                .store
                .get(id)
                .ok_or("the player is gone")?;
            (
                e.pos(),
                e.rot(),
                self.level.entities.player_row(id).ok_or("no player data")?,
                e.network_id(),
                e.uuid(),
                e.flags()
                    .contains(hybrid_world::entity::EntityFlags::ON_GROUND),
            )
        };
        let mut players = self.level.entities.lend_players();
        let mut bind_fence = None;
        let mut start_using = None;
        let mut hit_block = None;
        let result = (|| {
            let player = players.get_mut(row).ok_or("no player data")?;
            prepare_player(player, click, stack);
            let actor = self.click_actor(
                click,
                op,
                id,
                player,
                (pos, rot, network_id.0, uuid, on_ground),
            );
            let spectators = hybrid_base::hash::FxHashSet::default();
            let aabb = self
                .level
                .entities
                .store
                .get(id)
                .map(|e| e.aabb())
                .ok_or("the player is gone")?;
            // `isUnderSpawnProtection` of the recorded server, as on the server.
            let protection = self.level.settings.spawn_protection.clone();
            let mut world = hybrid_server::WorldLevel {
                level: &mut self.level,
                spectators: &spectators,
                actor: Some((id, aabb)),
                dimension: "minecraft:overworld",
            };
            let mut drops = Vec::new();
            let mut swings = Vec::new();
            let protected = |pos: BlockPos| protection.protects(id, pos);
            let hooks = hybrid_game::hooks::NoHooks;
            let mut ctx = PlayContext {
                level: &mut world,
                inventory: &mut player.inventory,
                survival: Some(&mut player.survival),
                recipe_book: Some(&mut player.recipe_book),
                actor,
                data: &data,
                spawn_protected: &protected,
                drops: &mut drops,
                swings: &mut swings,
                hooks: &hooks,
                stats: Some(std::cell::RefCell::new(&mut player.stats)),
                advancements: Some(&mut player.advancements),
                connection: None,
            };
            let at = click.pos;
            if click.air {
                let hand = click_hand(click);
                return Ok(player
                    .connection
                    .play
                    .use_item(&mut ctx, hand, 0, rot.y_rot, rot.x_rot));
            } else if click.attack {
                player.connection.play.handle_action(
                    &mut ctx,
                    DigAction::StartDestroyBlock,
                    at,
                    face,
                    0,
                    &NoSink,
                );
            } else {
                let [hx, hy, hz] = hit(click, face);
                let packet = UseItemOn {
                    hand: click_hand(click),
                    pos: at,
                    face: i32::from(face),
                    cursor_x: hx as f32,
                    cursor_y: hy as f32,
                    cursor_z: hz as f32,
                    inside: false,
                    world_border_hit: false,
                    sequence: 0,
                };
                player
                    .connection
                    .play
                    .use_item_on(&mut ctx, &packet, &NoSink);
                bind_fence = player.connection.play.bind_fence.take();
                start_using = player.connection.play.start_using.take();
            }
            hit_block = player.connection.play.hit_block.take();
            Ok::<bool, String>(false)
        })();
        self.level.entities.restore_players(players);
        hybrid_game::block::push_up_deferred(&mut self.level);
        let handled = result?;
        hybrid_game::survival::run_block_uses(&mut self.level, &hybrid_game::hooks::NoHooks);
        self.explosion_hurts();
        self.click_entity_actions(id, start_using, hit_block, bind_fence);
        self.entity_use_item_on(click, id, op, face);
        self.apply_actions();
        self.finish_removals();
        self.spawn_drops();
        Ok(handled)
    }

    /// The [`Actor`] of the clicking player `id` (`pos`, `rot`, network id, uuid, on ground).
    fn click_actor(
        &self,
        click: &crate::scenario::PlayerUse,
        op: bool,
        id: EntityId,
        player: &PlayerData,
        (pos, rot, network_id, uuid, on_ground): (Vec3, Rotation, i32, u128, bool),
    ) -> Actor {
        Actor {
            entity: Some(id),
            first_tick: player.survival.first_tick(),
            network_id,
            uuid,
            pos,
            eye_height: if click.sneak { 1.27 } else { 1.62 },
            y_rot: rot.y_rot,
            x_rot: rot.x_rot,
            on_ground,
            sneaking: click.sneak,
            game_mode: player.game_mode,
            abilities: player.survival.abilities,
            permission_level: if op { 4 } else { 0 },
            eyes_in_water: false,
            dig_speed: player
                .survival
                .effects
                .has_dig_speed()
                .then(|| player.survival.effects.dig_speed_amplification()),
            mining_fatigue: player
                .survival
                .effects
                .amplifier(hybrid_game::effect::MobEffect::MINING_FATIGUE),
            respawn_here: player
                .survival
                .respawn
                .as_ref()
                .filter(|r| r.dimension == "minecraft:overworld")
                .map(|r| r.pos),
            leads_mobs: self.level.entities.all_leashes().any(|(_, h)| h == id),
            ranges: {
                let ranges = hybrid_game::player::interaction_ranges(
                    self.level.game_data(),
                    &player.inventory,
                    player.game_mode,
                );
                // The recorder calls `ServerPlayerGameMode.useItemOn` itself, without the
                // packet handler's reach check: a clicked block is in reach.
                if click.air || click.attack {
                    ranges
                } else {
                    (10_000.0, ranges.1)
                }
            },
            own_mining: hybrid_game::player::own_mining(&player.survival.effects.modifiers),
            luck: player
                .survival
                .effects
                .attribute(hybrid_game::effect::attribute::Attribute::LUCK, 0.0)
                as f32,
            dead: player.survival.is_dead_or_dying(),
        }
    }

    /// The entity actions of a click: the use that starts, the `hit_block` effects and the
    /// leashes tied to a fence.
    fn click_entity_actions(
        &mut self,
        id: EntityId,
        start_using: Option<Hand>,
        hit_block: Option<(BlockPos, BlockState)>,
        bind_fence: Option<BlockPos>,
    ) {
        // `EntityAction::StartUsing`: the consumable that could not be placed is used.
        if let Some(hand) = start_using {
            let network_ids = Arc::clone(&self.network_ids);
            self.with_env(|_, ents, env, _| {
                hybrid_game::player::using::start(ents, env, &network_ids, id, hand);
            });
        }
        // `EntityAction::HitBlock`: the `hit_block` effects of the main hand.
        if let Some((pos, state)) = hit_block {
            self.with_env(|level, ents, env, cx| {
                let Some(weapon) = ents.player(id).map(|p| p.inventory.selected_item().clone())
                else {
                    return;
                };
                hybrid_game::mob::hit_block_effects(
                    level,
                    ents,
                    env,
                    cx,
                    &weapon,
                    id,
                    Some(id),
                    Some(hybrid_game::item::EquipmentSlot::MainHand),
                    pos,
                    state,
                    hybrid_base::Vec3::new(
                        f64::from(pos.x) + 0.5,
                        f64::from(pos.y) + 0.5,
                        f64::from(pos.z) + 0.5,
                    ),
                );
            });
        }
        // `EntityAction::BindToFence`: the fence ties the player's leashed mobs.
        if let Some(fence) = bind_fence {
            let network_ids = Arc::clone(&self.network_ids);
            self.with_env(|level, ents, env, _| {
                hybrid_game::mob::bind_player_mobs(
                    ents,
                    Some(level),
                    env,
                    &network_ids,
                    id,
                    fence,
                );
            });
        }
    }

    /// The entity side of `useItemOn` (`EntityAction::UseItemOn`).
    fn entity_use_item_on(
        &mut self,
        click: &crate::scenario::PlayerUse,
        id: EntityId,
        op: bool,
        face: u8,
    ) {
        let hand = click_hand(click);
        let held = self.level.entities.player(id).map(|p| {
            if click.offhand {
                p.inventory.offhand.clone()
            } else {
                p.inventory.get(p.inventory.selected).clone()
            }
        });
        if !click.attack
            && !click.air
            && held.is_some_and(|s| hybrid_game::player::uses_entities_on_block(&s))
        {
            let [hx, hy, hz] = hit(click, face);
            let at = click.pos;
            let location = hybrid_base::Vec3::new(
                f64::from(at.x) + f64::from(hx as f32),
                f64::from(at.y) + f64::from(hy as f32),
                f64::from(at.z) + f64::from(hz as f32),
            );
            let direction = hybrid_game::player::direction_wrapped(i32::from(face));
            let network_ids = Arc::clone(&self.network_ids);
            self.with_env(|level, ents, env, _| {
                hybrid_game::player::use_item_on(
                    level,
                    ents,
                    env,
                    &network_ids,
                    id,
                    hand,
                    at,
                    direction,
                    location,
                    op,
                );
            });
        }
    }
}

/// The clicked face's index.
fn click_face(face: &str) -> Result<u8, String> {
    Ok(match face {
        "down" => 0,
        "up" => 1,
        "north" => 2,
        "south" => 3,
        "west" => 4,
        "east" => 5,
        other => return Err(format!("unknown face {other}")),
    })
}

/// The stack the click puts into the hand first, if any.
fn click_stack(
    click: &crate::scenario::PlayerUse,
) -> Result<Option<hybrid_game::item::ItemStack>, String> {
    Ok(match &click.item {
        Some(item) if item == "minecraft:air" => Some(hybrid_game::item::ItemStack::EMPTY),
        Some(item) => {
            let mut c = hybrid_nbt::Compound::new();
            c.insert("id", hybrid_nbt::Tag::String(item.clone()));
            c.insert("count", hybrid_nbt::Tag::Int(click.count));
            if let Some(snbt) = &click.components {
                let components =
                    hybrid_nbt::snbt::parse_compound(snbt).map_err(|e| e.to_string())?;
                c.insert("components", hybrid_nbt::Tag::Compound(components));
            }
            Some(hybrid_item::item_nbt::stack_from_nbt(&c))
        }
        None => None,
    })
}

/// The hit location relative to the block's corner (default: the centre of `face`).
fn hit(click: &crate::scenario::PlayerUse, face: u8) -> [f64; 3] {
    click.hit.unwrap_or(match face {
        0 => [0.5, 0.0, 0.5],
        1 => [0.5, 1.0, 0.5],
        2 => [0.5, 0.5, 0.0],
        3 => [0.5, 0.5, 1.0],
        4 => [0.0, 0.5, 0.5],
        _ => [1.0, 0.5, 0.5],
    })
}

/// The hand of the click.
fn click_hand(click: &crate::scenario::PlayerUse) -> Hand {
    if click.offhand {
        Hand::OffHand
    } else {
        Hand::MainHand
    }
}

/// The scenario's food level and stack in the hand, before the click.
fn prepare_player(
    player: &mut PlayerData,
    click: &crate::scenario::PlayerUse,
    stack: Option<hybrid_game::item::ItemStack>,
) {
    if let Some(food) = click.food {
        player.survival.food.food_level = food;
    }
    if let Some(stack) = stack {
        if click.offhand {
            player.inventory.offhand = stack;
        } else {
            let slot = player.inventory.selected;
            player.inventory.set(slot, stack);
        }
    }
}
