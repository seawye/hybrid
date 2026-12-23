//! `WORLD_INIT`: a plugin sets up an extra world before its first chunk, as in Paper's
//! `WorldInitEvent`.

use super::travel::on;
use super::*;

/// Reads and sets a world's settings in its `WORLD_INIT` and notes each status and value.
const PLUGIN: &str = r#"
#include <stdio.h>
#include <string.h>
#include "hybrid.h"

static const SoulWorlds *worlds;
static SoulPluginId self;

static SoulStr str(const char *s) {
    SoulStr out = { (const uint8_t *)s, strlen(s) };
    return out;
}

static SoulStatus on_init(void *user, SoulContext *ctx, SoulEventHeader *header) {
    SoulWorldHandle world = ((SoulWorldLoadEvent *)header)->world;
    SoulLocation spawn = { world, { 31.0, 89.0, -20.0 }, 47.5f, -18.0f };
    int32_t limit = -1, view = -1;
    FILE *seen = fopen(FOLDER "/seen.txt", "a");
    fprintf(seen, "%d", worlds->set_spawn_limit(ctx, world, SOUL_SPAWN_CATEGORY_MONSTER, 3));
    fprintf(seen, " %d", worlds->spawn_limit(ctx, world, SOUL_SPAWN_CATEGORY_MONSTER, &limit));
    fprintf(seen, " %d", worlds->set_view_distance(self, world, 7));
    fprintf(seen, " %d", worlds->view_distance(self, world, &view));
    fprintf(seen, " %d", worlds->set_spawn(ctx, world, &spawn));
    fprintf(seen, " %d", worlds->set_game_rule(self, world, str("keep_inventory"), str("true")));
    fprintf(seen, " %d", worlds->set_weather(self, world, SOUL_WEATHER_RAIN, 5000));
    fprintf(seen, " %d %d\n", limit, view);
    fclose(seen);
    return SOUL_STATUS_OK;
}

static SoulStatus load(const SoulHostRoot *host, SoulPluginId plugin) {
    uint16_t minor = 0;
    self = plugin;
    worlds = host->interface(plugin, str(SOUL_WORLDS_NAME), SOUL_WORLDS_MAJOR, SOUL_WORLDS_MINOR, &minor);
    const SoulEvents *events =
        host->interface(plugin, str(SOUL_EVENTS_NAME), SOUL_EVENTS_MAJOR, SOUL_EVENTS_MINOR, &minor);
    if (worlds == NULL || events == NULL) {
        return SOUL_STATUS_UNSUPPORTED;
    }
    SoulSubscribeSpec spec = {
        sizeof(SoulSubscribeSpec), SOUL_EVENT_WORLD_INIT, 0, 0, on_init, NULL, NULL,
    };
    uint64_t handler = 0;
    return events->subscribe(plugin, &spec, &handler);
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

/// The settings hold once the world is loaded. A new world's spawn is searched afterwards; one
/// that has a spawn takes the plugin's and keeps it. With values per world the game rules and the
/// weather are the new world's alone.
#[test]
fn a_plugin_sets_up_a_world_before_its_first_chunk() {
    let dir = std::env::temp_dir().join(format!("hybrid-world-init-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    if !respawn::install(&dir, PLUGIN) {
        return;
    }
    let mut server = start_in(&dir, "[worlds]\nseparate-values = true\n");
    let services = server.services();
    let seen = || fs::read_to_string(dir.join("seen.txt")).unwrap_or_default();
    for (flags, times) in [
        (world_create_flag::SEED, 1),
        (world_create_flag::EXISTING, 2),
    ] {
        let arena = open(&services, "Arena", flags).unwrap();
        let arena = WorldId(u16::try_from(arena.index).unwrap());
        server.step_until_loaded(arena);
        assert_eq!(seen(), "0 0 0 0 0 0 0 3 7\n".repeat(times));
        assert_eq!(on(&mut server, arena, |w| w.rule_distances().0), 7);
        for (world, set) in [(arena, true), (WorldId(0), false)] {
            let values = server.global.world.values(world);
            let keep = hybrid_game::survival::Rule::KEEP_INVENTORY;
            assert_eq!(values.rules.bool(keep), set, "only the new world's rule");
            assert_eq!(
                values.weather().raining,
                set,
                "only the new world's weather"
            );
        }
        if times == 2 {
            check_extra_spawn(&mut server, arena, 31, false);
        } else {
            let at = on(&mut server, arena, |w| w.level().own_spawn.get()).unwrap();
            assert_ne!(at.yaw.to_bits(), 47.5f32.to_bits(), "searched");
        }
        services
            .unload(&Caller::server(), handle(&services, arena), true)
            .unwrap();
        server.step_once();
        assert!(!server.global.world.dimensions.is_loaded(arena));
    }
    let folder = dir.join("world/dimensions/minecraft/arena");
    let folder = if folder.is_dir() {
        folder
    } else {
        dir.join("Arena")
    };
    let saved = hybrid_storage::level_dat::LevelData::read(&folder)
        .unwrap()
        .unwrap();
    assert_eq!(saved.spawn.unwrap().pos, [31, 89, -20]);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
