//! A player's item use with the entities (`ServerPlayerGameMode.useItem`, the entity side of
//! `useItemOn`, `Player.attack`): the cooldown check, the item's `use` and the `use_cooldown`
//! of instantly used items afterwards. The server and the parity scenarios both call these.

use hybrid_base::{BlockPos, Direction, Vec3};
use hybrid_config::GameMode;
use hybrid_data::entity::ids;
use hybrid_data::names;
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_world::entity::{EntityId, NetworkIds};

use crate::item::{self, ItemStack};
use crate::mob::{MobContext, animal, attack, tame};
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;
use crate::state::damage::DamageSource;

/// The inventory index of a hand.
pub fn hand_index(ents: &Entities, player: EntityId, hand: Hand) -> usize {
    match hand {
        Hand::MainHand => ents.player(player).map_or(0, |p| p.inventory.selected),
        Hand::OffHand => crate::inventory::OFFHAND,
    }
}

/// Takes the stack out of a hand to use it with the entities; [`put_back`] returns it.
pub fn take_held(ents: &mut Entities, player: EntityId, hand: Hand) -> ItemStack {
    let i = hand_index(ents, player, hand);
    ents.player_mut(player)
        .and_then(|p| p.inventory.get_mut(i).map(std::mem::take))
        .unwrap_or_default()
}

/// Puts a stack into a hand.
pub fn put_back(ents: &mut Entities, player: EntityId, hand: Hand, stack: ItemStack) {
    let i = hand_index(ents, player, hand);
    if let Some(p) = ents.player_mut(player) {
        p.inventory.set(i, stack);
    }
}

/// `UseCooldown.apply`: a player's cooldown for the group of `before`.
pub fn apply_use_cooldown(ents: &mut Entities, player: EntityId, before: &ItemStack) {
    crate::gameplay_actions::apply_use_cooldown(ents, player, before);
}

/// `ItemStack.applyAfterUseComponentSideEffects` of an instant use or an item interaction:
/// the `use_remainder` of `before` when the use shrank the stack in `hand` (it replaces an
/// emptied stack, else goes to the inventory or is dropped), then its `use_cooldown`.
pub fn after_use(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    hand: Hand,
    before: &ItemStack,
) {
    let creative = ents
        .player(player)
        .is_some_and(|p| p.game_mode == GameMode::Creative);
    if !creative && let Some(remainder) = hybrid_item::consumable::use_remainder(before) {
        let i = hand_index(ents, player, hand);
        let mut extra = None;
        if let Some(p) = ents.player_mut(player) {
            if let Some(s) = p.inventory.get_mut(i)
                && (s.is_empty() || s.count < before.count)
            {
                if s.is_empty() {
                    *s = remainder;
                } else {
                    extra = Some(remainder);
                }
            }
            // `handleExtraItemsCreatedOnUse`: `inventory.add`, else `drop(extra, false)`.
            if let Some(rest) = &mut extra
                && p.inventory.add(None, rest, false)
            {
                extra = None;
            }
        }
        if let Some(rest) = extra.filter(|r| !r.is_empty()) {
            crate::player::items::drop_from_player(ents, env, player, rest, false);
        }
    }
    apply_use_cooldown(ents, player, before);
}

/// Whether the player's cooldowns hold the stack back (`isOnCooldown(stack)`).
pub fn is_on_cooldown(ents: &Entities, player: EntityId, stack: &ItemStack) -> bool {
    ents.player(player)
        .is_some_and(|p| p.survival.cooldowns.is_on_cooldown(stack))
}

pub use crate::state::using::Used;

/// `ServerPlayerGameMode.useItem` of the items that need entities: boats, the carrot on a
/// stick, thrown items, rockets, fishing rods, equipment swaps, and items used over time.
/// A use that changed the held stack sends the whole inventory menu unless the player now
/// uses it over time (`sendAllDataToRemote`).
pub fn use_item(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    network_ids: &NetworkIds,
    player: EntityId,
    hand: Hand,
) {
    let i = hand_index(ents, player, hand);
    let before = ents.player(player).map(|p| p.inventory.get(i).clone());
    use_held(level, ents, env, cx, network_ids, player, hand);
    if let Some(before) = before
        && let Some(p) = ents.player_mut(player)
        && p.survival.using_item.is_none()
        && !item::matches(&before, p.inventory.get(i))
    {
        let sink = std::sync::Arc::clone(&p.connection.sink);
        p.inventory.send_all(sink.as_ref());
    }
}

fn use_held(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    network_ids: &NetworkIds,
    player: EntityId,
    hand: Hand,
) {
    let Some(game_mode) = ents.player(player).map(|p| p.game_mode) else {
        return;
    };
    if game_mode == GameMode::Spectator {
        return;
    }
    let i = hand_index(ents, player, hand);
    if ents.player(player).is_none_or(|p| {
        p.inventory.get(i).is_empty() || is_on_cooldown(ents, player, p.inventory.get(i))
    }) {
        return;
    }
    let before = ents
        .player(player)
        .map(|p| p.inventory.get(i).clone())
        .unwrap_or_default();
    let using_before = ents
        .player(player)
        .is_some_and(|p| p.survival.using_item.is_some());
    if crate::player::items::use_item(level, ents, env, network_ids, player, hand) {
        // `ItemStack.use` of an instantly used item (books, knowledge book, empty map):
        // `applyAfterUseComponentSideEffects` puts its `use_cooldown` group on cooldown.
        let started = !using_before
            && ents
                .player(player)
                .is_some_and(|p| p.survival.using_item.is_some());
        if !started {
            after_use(ents, env, player, hand, &before);
            swing_after_use(ents, env, player, hand, false);
        }
        return;
    }
    let held = ents
        .player(player)
        .map(|p| p.inventory.get(i).clone())
        .unwrap_or_default();
    if let Some(projectile) = launched_projectile(&held)
        && let Some(uuid) = ents.store.get(player).map(|e| e.uuid())
        && !env.hooks.projectile_launch(
            crate::hooks::HookWorld::split(level, ents),
            uuid,
            projectile,
        )
    {
        return;
    }
    let mut stack = take_held(ents, player, hand);
    let before = stack.clone();
    let item = stack.item;
    let creative = game_mode == GameMode::Creative;
    let name = item::item_id(&stack).name();
    let used = if name.ends_with("_boat") || name.ends_with("_raft") {
        if crate::vehicle::use_boat_item(
            level,
            ents,
            env,
            network_ids,
            player,
            &mut stack,
            creative,
        ) {
            award_used(ents, player, item);
            Used::Success
        } else {
            Used::Pass
        }
    } else if name == names::item::CARROT_ON_A_STICK
        || name == names::item::WARPED_FUNGUS_ON_A_STICK
    {
        // `FoodOnAStickItem.use`: `SUCCESS_SERVER` after a boost, else the use is counted and it
        // passes.
        if crate::riding::boost(ents, env, player, &mut stack, creative, hand) {
            Used::SuccessServer
        } else {
            award_used(ents, player, item);
            Used::Pass
        }
    } else if crate::effect::thrown::kind_of(&stack).is_some() {
        crate::effect::thrown::throw(
            ents,
            Some(level),
            env,
            network_ids,
            player,
            &mut stack,
            creative,
        );
        award_used(ents, player, item);
        Used::Success
    } else if name == crate::mob::fam::wildlife::ender_pearl::ITEM {
        if crate::mob::fam::wildlife::ender_pearl::throw(
            ents,
            Some(level),
            env,
            network_ids,
            player,
            &mut stack,
            hand,
        ) {
            award_used(ents, player, item);
            Used::Success
        } else {
            Used::Pass
        }
    } else if let Some(kind) = crate::mob::fam::wildlife::snowball::thrown_kind(&stack) {
        crate::mob::fam::wildlife::snowball::player_throw(
            ents,
            env,
            network_ids,
            player,
            &mut stack,
            kind,
        );
        Used::Success
    } else if name == names::item::WIND_CHARGE {
        crate::mob::fam::mount::wind::player_throw(ents, env, network_ids, player, &mut stack);
        Used::Success
    } else if name == names::item::ENDER_EYE {
        crate::mob::fam::wildlife::eye_of_ender::use_item(
            level,
            ents,
            env,
            network_ids,
            player,
            hand,
            &mut stack,
        )
    } else if name == names::item::FIREWORK_ROCKET {
        crate::firework::use_while_gliding(ents, env, network_ids, player, &mut stack, hand)
    } else if name == names::item::FISHING_ROD {
        // The rod stays in the hand while it is used (`shouldStopFishing` looks at the hands).
        put_back(ents, player, hand, stack.clone());
        let used =
            crate::fishing::use_rod(level, ents, env, cx, network_ids, player, &mut stack, hand);
        let _ = take_held(ents, player, hand);
        used
    } else if !hybrid_item::consumable::is_consumable(&stack)
        && let Some(slot) = crate::elytra::swappable_slot(&stack)
    {
        crate::elytra::swap_with_equipment(ents, env, player, &mut stack, slot)
    } else {
        // A brush only starts from `useOn` (`BrushItem` keeps `Item.use`: `PASS`).
        let brush = item::item_id(&stack) == hybrid_data::item::ids::BRUSH;
        put_back(ents, player, hand, stack);
        if !brush {
            crate::player::using::start(ents, env, network_ids, player, hand);
        }
        return;
    };
    put_back(ents, player, hand, stack);
    if matches!(used, Used::Success | Used::SuccessServer) {
        after_use(ents, env, player, hand, &before);
        swing_after_use(ents, env, player, hand, used == Used::SuccessServer);
    }
}

/// `handleUseItem` after a use that swings: `swingAndResetAttackStrength(hand, animation,
/// sendToSwingingEntity)`, to the trackers and for `SUCCESS_SERVER` to the player too.
fn swing_after_use(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    hand: Hand,
    with_self: bool,
) {
    let Some(network_id) = ents.store.get(player).map(|e| e.network_id().0) else {
        return;
    };
    let Some(p) = ents.player_mut(player) else {
        return;
    };
    // `SwingAnimation.DEFAULT` (whack, 6 ticks) as for the other use swings.
    let (kind, duration) = (1, 6);
    if !crate::survival::player::start_swing(&mut p.survival, duration) {
        return;
    }
    p.survival.attack_ticker = 0;
    env.out.push(crate::output::Effect::Tracking {
        entity: player,
        with_self,
        packet: hybrid_protocol::SharedPacket::of(
            &hybrid_protocol::packets::play::clientbound::SwingAnimation {
                entity_id: network_id,
                hand,
                kind,
                duration,
            },
        ),
    });
}

/// The projectile a player's use of `stack` launches, for [`crate::hooks::GameHooks
/// ::projectile_launch`].
fn launched_projectile(stack: &ItemStack) -> Option<&'static str> {
    Some(match item::item_id(stack).name() {
        names::item::SNOWBALL => names::item::SNOWBALL,
        names::item::ICE_BALL => names::item::ICE_BALL,
        names::item::EGG | names::item::BLUE_EGG | names::item::BROWN_EGG => names::item::EGG,
        names::item::EXPERIENCE_BOTTLE => names::item::EXPERIENCE_BOTTLE,
        names::item::ENDER_PEARL => names::item::ENDER_PEARL,
        names::item::WIND_CHARGE => names::item::WIND_CHARGE,
        names::item::ENDER_EYE => names::entity_type::EYE_OF_ENDER,
        names::entity_type::SPLASH_POTION => names::entity_type::SPLASH_POTION,
        names::entity_type::LINGERING_POTION => names::entity_type::LINGERING_POTION,
        _ => return None,
    })
}

/// The items whose use on a block acts on the entities (the client sends them on).
pub fn uses_entities_on_block(stack: &ItemStack) -> bool {
    let name = item::item_id(stack).name();
    name.ends_with("_spawn_egg")
        || name == names::item::LEAD
        || name.ends_with("minecart")
        || name == names::item::FIREWORK_ROCKET
}

/// `useItemOn` with spawn eggs, leads, minecarts and rockets (`location` is the clicked point).
#[allow(clippy::too_many_arguments, reason = "split borrows of world state")]
pub fn use_item_on(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    network_ids: &NetworkIds,
    player: EntityId,
    hand: Hand,
    pos: BlockPos,
    face: Direction,
    location: Vec3,
    op: bool,
) {
    let mut stack = take_held(ents, player, hand);
    // Checked when the packet came too, but an earlier action of the tick can have changed the
    // stack since.
    let adventure = ents
        .player(player)
        .is_some_and(|p| p.game_mode == GameMode::Adventure);
    let refused = adventure
        && env.data.is_some_and(|data| {
            let can_place_on = stack.component(hybrid_protocol::components::ids::CAN_PLACE_ON);
            !super::play::item_use::adventure_allows(data, Some(level), can_place_on, pos)
        });
    if refused || is_on_cooldown(ents, player, &stack) {
        put_back(ents, player, hand, stack);
        return;
    }
    let creative = ents
        .player(player)
        .is_some_and(|p| p.game_mode == GameMode::Creative);
    let before = stack.clone();
    // `LeadItem.useOn` is `SUCCESS_SERVER`, the others `SUCCESS`.
    let lead = item::item_id(&stack).name() == names::item::LEAD;
    let egg = animal::spawn_egg_type(&stack);
    let used = if let Some(kind) = egg.and_then(crate::mob::Kind::of) {
        animal::use_spawn_egg_on(
            level,
            ents,
            env,
            network_ids,
            kind,
            pos,
            face,
            &mut stack,
            creative,
            player,
        )
    } else if let Some(ty) = egg {
        animal::use_spawn_egg_on_entity(
            level,
            ents,
            env,
            network_ids,
            ty,
            pos,
            face,
            &mut stack,
            creative,
            player,
            op,
        )
    } else if lead {
        tame::use_lead_on_fence(level, ents, env, player, pos)
    } else if item::item_id(&stack).name() == names::item::FIREWORK_ROCKET {
        crate::firework::use_on(ents, env, network_ids, player, &mut stack, face, location)
    } else {
        let placed = crate::minecart::use_item_on(
            level,
            ents,
            network_ids,
            player,
            pos,
            &mut stack,
            creative,
            op,
        );
        if placed {
            // `gameEvent(ENTITY_PLACE, pos, Context.of(player, blockBelow))`.
            crate::output::game_event(
                env.out,
                crate::game_events::events().entity_place,
                Vec3::new(
                    f64::from(pos.x) + 0.5,
                    f64::from(pos.y) + 0.5,
                    f64::from(pos.z) + 0.5,
                ),
                Some(player),
            );
        }
        placed
    };
    // `ANY_BLOCK_USE` gets the used stack object: what the use left of it.
    let after = if stack.is_empty() {
        ItemStack::EMPTY
    } else {
        stack.clone()
    };
    put_back(ents, player, hand, stack);
    if used && !before.is_empty() {
        // `ItemStack.useOn` of a successful item interaction (with
        // `applyAfterUseComponentSideEffects`), then `ITEM_USED_ON_BLOCK` and `ANY_BLOCK_USE`.
        award_used(ents, player, before.item);
        after_use(ents, env, player, hand, &before);
        if let Some(p) = ents.player_mut(player) {
            use crate::state::advancements::trigger::Event;
            let state = level.block(pos);
            p.advancements
                .trigger(Event::ItemUsedOnBlock(pos, state, before.clone()));
            p.advancements
                .trigger(Event::AnyBlockUse(pos, state, after));
        }
    }
    if used {
        // `handleUseItemOn` swings in both of its branches.
        swing_after_use(ents, env, player, hand, lead);
        swing_after_use(ents, env, player, hand, lead);
    }
}

/// `player.awardStat(Stats.ITEM_USED.get(item))`.
pub fn award_used(ents: &mut Entities, player: EntityId, item: u16) {
    if let Some(p) = ents.player_mut(player) {
        p.stats.award(
            crate::stats::Stat::of(crate::stats::StatType::Used, item),
            1,
        );
    }
}

/// `Player.attack` of mobs and players, boats and knots.
pub fn attack_entity(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    player: EntityId,
    target: EntityId,
) {
    let kind = ents.store.get(target).map(|e| e.kind());
    if ents.decor(target).is_some() {
        // `skipAttackInteraction` of block-attached entities and interactions.
        if crate::decoration::attack(level, ents, env, cx, player, target) {
            return;
        }
    }
    if ents.missile(target).is_some() {
        let mut t = crate::mob::missile::MissileTick {
            level,
            ents: &mut *ents,
            env: &mut *env,
            cx: &mut *cx,
            id: target,
        };
        crate::mob::fam::illager::missiles::attacked_by_player(&mut t, player);
        return;
    }
    if kind == Some(ids::LEASH_KNOT) {
        // `LeashFenceKnotEntity.hurtServer`: it breaks.
        tame::break_knot(ents, env, target, &mut cx.discarded);
        return;
    }
    // Vehicles, end crystals, projectiles and living entities (`canHarmPlayer` is the hurt's).
    attack::player_attack(level, ents, env, cx, player, target);
}

/// `VehicleEntity.hurtServer` of a boat or minecart.
pub fn hurt_vehicle(
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
    target: EntityId,
    source: DamageSource,
    amount: f32,
) {
    if ents.minecart(target).is_some() {
        crate::minecart::hurt(ents, env, cx, target, source, amount);
    } else {
        crate::vehicle::hurt_boat(ents, env, cx, target, source, amount);
    }
}
