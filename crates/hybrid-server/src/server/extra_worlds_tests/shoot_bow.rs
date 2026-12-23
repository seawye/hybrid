//! The numbers of `ENTITY_SHOOT_BOW` and `VEHICLE_DESTROY` as a native plugin reads them.

use super::travel::on;
use super::*;
use hybrid_game::item::ItemStack;
use hybrid_game::player::{EntityAction, HeldAt};
use hybrid_plugin_host::GlobalWorlds as _;

/// Notes the force of every shot and the damage that breaks a vehicle.
const PLUGIN: &str = r#"
#include <stdio.h>
#include <string.h>
#include "hybrid.h"

static SoulStr str(const char *s) {
    SoulStr out = { (const uint8_t *)s, strlen(s) };
    return out;
}

static SoulStatus on_event(void *user, SoulContext *ctx, SoulEventHeader *header) {
    FILE *seen = fopen(FOLDER "/seen.txt", "a");
    if (header->kind == SOUL_EVENT_ENTITY_SHOOT_BOW) {
        fprintf(seen, "shot %.4f\n", ((SoulShootBowEvent *)header)->force);
    } else {
        fprintf(seen, "destroy %.1f\n", ((SoulVehicleDamageEvent *)header)->damage);
    }
    fclose(seen);
    return SOUL_STATUS_OK;
}

static SoulStatus load(const SoulHostRoot *host, SoulPluginId plugin) {
    uint16_t minor = 0;
    const SoulEvents *events =
        host->interface(plugin, str(SOUL_EVENTS_NAME), SOUL_EVENTS_MAJOR, SOUL_EVENTS_MINOR, &minor);
    if (events == NULL) {
        return SOUL_STATUS_UNSUPPORTED;
    }
    const uint32_t kinds[] = { SOUL_EVENT_ENTITY_SHOOT_BOW, SOUL_EVENT_VEHICLE_DESTROY };
    for (int i = 0; i < 2; i++) {
        SoulSubscribeSpec spec = { sizeof(SoulSubscribeSpec), kinds[i], 0, 0, on_event, NULL, NULL };
        uint64_t handler = 0;
        SoulStatus status = events->subscribe(plugin, &spec, &handler);
        if (status != SOUL_STATUS_OK) {
            return status;
        }
    }
    return SOUL_STATUS_OK;
}

static SoulStatus lifecycle(SoulContext *ctx) {
    return SOUL_STATUS_OK;
}

const SoulPluginInfo *hybrid_plugin_abi(void) {
    static SoulPluginInfo info;
    info.size = sizeof(SoulPluginInfo);
    info.abi_major = 1;
    info.panic_strategy = SOUL_PANIC_STRATEGY_UNWIND;
    info.sdk_version = str("c");
    info.target = str(SOUL_TARGET);
    info.load = load;
    info.enable = lifecycle;
    info.disable = lifecycle;
    return &info;
}
"#;

/// A fully drawn bow reports 1 and not its arrow's speed of 3; the hit that breaks a boat
/// reports its damage.
#[test]
fn a_native_plugin_reads_the_draw_of_a_bow_and_the_damage_of_a_broken_boat() {
    const UUID: u128 = 0xb01;
    let dir = std::env::temp_dir().join(format!("hybrid-shoot-bow-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    if !respawn::install(&dir, PLUGIN) {
        return;
    }
    let mut server = start_in(&dir, "");
    let _inbound = server.join_unread("Archer", UUID, None, 2);
    server.step_until_held(WorldId(0), UUID);
    on(&mut server, WorldId(0), |w| {
        let entities = w.entities_mut();
        let id = entities.player_by_uuid(UUID).unwrap();
        let pos = entities.store.get(id).unwrap().pos();
        let p = entities.player_mut(id).unwrap();
        let bow = hybrid_data::item::ids::BOW.0;
        p.inventory
            .set(p.inventory.selected, ItemStack::new(bow, 1));
        p.inventory
            .set(20, ItemStack::new(hybrid_data::item::ids::ARROW.0, 1));
        p.survival.using_item = Some(hybrid_game::player::using::UsingItem {
            hand: hybrid_protocol::packets::play::serverbound::Hand::MainHand,
            item: bow,
            ticks: 40,
            duration: 72000,
            crossbow: hybrid_game::crossbow::UseFlags::default(),
            emptied: false,
        });
        let held = HeldAt::new(p.inventory.selected);
        p.connection
            .entity_actions
            .push(EntityAction::ReleaseUseItem {
                held,
                known_movement: hybrid_base::Vec3::ZERO,
                pos,
                rot: (0.0, 0.0),
                on_ground: true,
            });
    });
    server.step_once();
    server.run_console_command("execute at Archer run summon minecraft:oak_boat ~ ~ ~");
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        let world = worlds.world(0).unwrap();
        let dimension = world.dimension().to_owned();
        let (level, frame) = world.level_and_frame();
        let mut ids = level.entities.store.ids();
        let boat = ids.find(|&id| level.entities.boat(id).is_some()).unwrap();
        drop(ids);
        let source =
            hybrid_game::survival::DamageSource::of(frame.global.world.level.damage_types.generic);
        assert!(hybrid_command_exec::hurt_any(
            level, &**frame, &dimension, boat, source, 7.0
        ));
    }
    let seen = fs::read_to_string(dir.join("seen.txt")).unwrap_or_default();
    assert_eq!(seen, "shot 1.0000\ndestroy 7.0\n");
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
