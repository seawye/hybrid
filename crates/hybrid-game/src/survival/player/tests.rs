//! Unit tests of the player survival state.

use super::moves::fall_damage;
use super::*;

/// `SwingState.startIfAble`: a new swing starts unless the current one is in its first
/// half; Haste shortens the duration (#272, I3-16).
#[test]
fn swing_starts_only_after_half_the_current_one() {
    let mut s = Survival::default();
    assert!(start_swing(&mut s, 6));
    assert_eq!(s.swing, Some((0, 6)));
    // In the same tick (ticks 0) it starts again.
    assert!(start_swing(&mut s, 6));
    s.swing = Some((3, 6));
    assert!(!start_swing(&mut s, 6));
    s.swing = Some((4, 6));
    assert!(start_swing(&mut s, 6));
}

/// `calculateFallDamage` of Vanilla 26.3: `floor(distance + 1e-6 - 3)`.
#[test]
fn fall_damage_values() {
    assert_eq!(fall_damage(3.0, 1.0), 0);
    assert_eq!(fall_damage(3.5, 1.0), 0);
    assert_eq!(fall_damage(4.0, 1.0), 1);
    // The captured Vanilla fall: 12 blocks cost 9 health.
    assert_eq!(fall_damage(12.0, 1.0), 9);
    assert_eq!(fall_damage(23.0, 1.0), 20);
    // Hay bale.
    assert_eq!(fall_damage(23.0, 0.2), 4);
    // Slime without sneaking.
    assert_eq!(fall_damage(50.0, 0.0), 0);
}

#[test]
fn experience_levels() {
    let mut xp = Experience::default();
    xp.give_points(7);
    assert_eq!((xp.level, xp.total), (1, 7));
    assert_eq!(xp.progress, 0.0);
    xp.give_points(9 + 11 + 13);
    assert_eq!(xp.level, 4);
    assert_eq!(xp.needed_for_next_level(), 15);
    let mut high = Experience {
        level: 30,
        ..Experience::default()
    };
    assert_eq!(high.needed_for_next_level(), 112);
    high.give_levels(-31);
    assert_eq!((high.level, high.total), (0, 0));
}

#[test]
fn survival_nbt_round_trip() {
    let mut s = Survival {
        health: 7.5,
        ..Survival::default()
    };
    s.food.food_level = 13;
    s.air = 120;
    s.xp.level = 3;
    s.last_death = Some(("minecraft:overworld".to_owned(), BlockPos::new(1, -60, 2)));
    let mut nbt = Compound::new();
    s.save(&mut nbt);
    let back = Survival::load(&nbt);
    assert_eq!(back.health, 7.5);
    assert_eq!(back.food.food_level, 13);
    assert_eq!(back.air, 120);
    assert_eq!(back.xp.level, 3);
    assert_eq!(back.last_death, s.last_death);
    assert_eq!(back.keep_inventory_override, None);
}

/// A plugin's keepInventory choice at death is saved with the player (#540): a player who
/// leaves on the death screen respawns with it, not with the game rule.
#[test]
fn keep_inventory_override_is_saved() {
    for keep in [true, false] {
        let s = Survival {
            keep_inventory_override: Some(keep),
            ..Survival::default()
        };
        let mut nbt = Compound::new();
        s.save(&mut nbt);
        assert_eq!(Survival::load(&nbt).keep_inventory_override, Some(keep));
        // Respawned, the choice is gone and so is its key.
        s.respawned(false).save(&mut nbt);
        assert_eq!(Survival::load(&nbt).keep_inventory_override, None);
    }
}

/// A client that counts the packets it gets.
#[derive(Default)]
struct CountSink(std::sync::atomic::AtomicUsize);

impl CountSink {
    fn take(&self) -> usize {
        self.0.swap(0, std::sync::atomic::Ordering::Relaxed)
    }
}

impl crate::player::PacketSink for CountSink {
    fn send_body(&self, _: Vec<u8>) -> bool {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        true
    }
    fn send_shared(&self, _: &std::sync::Arc<hybrid_protocol::SharedPacket>) -> bool {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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

/// Level costs (anvil, enchanting) keep the total but must still reach the client, like
/// Vanilla's `lastSentExp = -1`.
#[test]
fn level_changes_force_set_experience() {
    let sink = CountSink::default();
    let mut s = Survival::default();
    s.xp.give_levels(30);
    s.sync_experience(&sink);
    assert_eq!(sink.take(), 1);
    s.sync_experience(&sink);
    assert_eq!(sink.take(), 0);
    // Anvil `onTake`.
    s.xp.give_levels(-2);
    s.sync_experience(&sink);
    assert_eq!((sink.take(), s.xp.level), (1, 28));
    // Enchanting table `onEnchantmentPerformed`.
    s.xp.enchantment_performed(3, 7);
    s.sync_experience(&sink);
    assert_eq!((sink.take(), s.xp.level, s.xp.seed), (1, 25, 7));
    // Nothing changed: nothing sent.
    s.xp.give_levels(0);
    s.sync_experience(&sink);
    assert_eq!(sink.take(), 0);
}

/// `travelInWater`: a sprinting (also a swimming) player keeps 0.9 of its horizontal motion
/// in water, otherwise 0.8. The server's own step of a swimming player used 0.8, which moved
/// its `moveDist` and swim sounds (drawn from its random) away from Vanilla's.
#[test]
fn sprinting_player_slows_down_less_in_water() {
    let p = crate::player::PlayerData::placeholder();
    let slow = |flags| travel::player_water_slow_down(&p, flags);
    assert_eq!(slow(EntityFlags::EMPTY), 0.8);
    assert_eq!(slow(EntityFlags::SPRINTING), 0.9);
    assert_eq!(slow(EntityFlags::SPRINTING | EntityFlags::ON_GROUND), 0.9);
}

/// CraftBukkit's `getPlayerTime`: a fixed time counts from the start of the day with Java's
/// remainder, so a negative clock rounds toward zero.
#[test]
fn fixed_player_time_counts_from_the_start_of_the_day() {
    let fixed = PlayerTime {
        offset: 6000,
        relative: false,
    };
    assert_eq!(fixed.ticks(50_000), 54_000);
    assert_eq!(fixed.ticks(-100), 6000);
    assert_eq!(fixed.ticks(-30_000), -18_000);
    let relative = PlayerTime {
        offset: 10,
        relative: true,
    };
    assert_eq!(relative.ticks(-100), -90);
}

/// `applyEffectsFromBlocks` walks the way of the server's own step too: a player that it
/// takes into the slab of an End portal is inside the portal in that tick and teleports with
/// the next `handlePortal`, not a tick later.
#[test]
fn the_server_step_enters_an_end_portal() {
    use crate::portal::PortalKind;
    let portal = hybrid_base::BlockPos::new(0, -61, 0);
    let entered = |step: Vec3| {
        let mut level = crate::level::tests::flat_level();
        let at = Vec3::new(0.5, -60.0, 0.5);
        let id = crate::block::spawner_tests::add_player(&mut level, at, GameMode::Survival);
        let state = hybrid_data::block::ids::END_PORTAL.default_state();
        assert!(level.set_block(portal, state, crate::level::update::KNOWN_SHAPE));
        crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, _cx| {
            lend::lend_player(
                Some(level),
                ents,
                env,
                &mut None,
                id,
                |entity, data, env| {
                    data.survival.last_box = None;
                    data.survival.server_step = step;
                    surroundings::enter_portals(entity, data, env);
                    data.survival.portal.handle(true, |_| 0, false)
                },
            )
        })
        .flatten()
    };
    // Without the step the box stands on the portal's top (12 pixels high).
    assert_eq!(entered(Vec3::ZERO), None);
    assert_eq!(
        entered(Vec3::new(0.0, -0.3, 0.0)),
        Some((PortalKind::End, portal))
    );
}
