//! `PLAYER_RESPAWN_LOCATION`: a plugin decides where a player respawns, also in another world,
//! and a place that does not exist never keeps it from respawning.

use super::travel::on;
use super::*;
use hybrid_base::BlockPos;
use hybrid_data::block::{ids, property::CHARGES};
use hybrid_data::names;
use hybrid_game::level::update;
use hybrid_game::survival::RespawnConfig;

const UUID: u128 = 0x2053;

/// Answers every respawn with the place in `to.txt` (world index, generation, x, y, z; none
/// keeps it) and notes what it was asked in `asked.txt`.
const PLUGIN: &str = r#"
#include <stdio.h>
#include <string.h>
#include "hybrid.h"

static SoulStr str(const char *s) {
    SoulStr out = { (const uint8_t *)s, strlen(s) };
    return out;
}

static SoulStatus on_respawn(void *user, SoulContext *ctx, SoulEventHeader *header) {
    SoulRespawnLocationEvent *e = (SoulRespawnLocationEvent *)header;
    FILE *asked = fopen(FOLDER "/asked.txt", "a");
    fprintf(asked, "%u %u%u%u %u\n", e->reason, e->bed, e->anchor, e->missing, e->location.world.index);
    fclose(asked);
    FILE *to = fopen(FOLDER "/to.txt", "r");
    unsigned index, generation;
    double x, y, z;
    if (to != NULL) {
        if (fscanf(to, "%u %u %lf %lf %lf", &index, &generation, &x, &y, &z) == 5) {
            e->location.world.index = index;
            e->location.world.generation = generation;
            e->location.pos.x = x;
            e->location.pos.y = y;
            e->location.pos.z = z;
        }
        fclose(to);
    }
    return SOUL_STATUS_OK;
}

static SoulStatus load(const SoulHostRoot *host, SoulPluginId plugin) {
    uint16_t minor = 0;
    const SoulEvents *events =
        host->interface(plugin, str(SOUL_EVENTS_NAME), SOUL_EVENTS_MAJOR, SOUL_EVENTS_MINOR, &minor);
    if (events == NULL) {
        return SOUL_STATUS_UNSUPPORTED;
    }
    SoulSubscribeSpec spec = {
        sizeof(SoulSubscribeSpec), SOUL_EVENT_PLAYER_RESPAWN_LOCATION, 0, 0, on_respawn, NULL, NULL,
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

/// Builds the C plugin `code` into the server folder `dir`; false without a C compiler.
pub(super) fn install(dir: &Path, code: &str) -> bool {
    use hybrid_plugin_host::loader;
    let package = dir.join("plugins/respawns");
    fs::create_dir_all(&package).unwrap();
    fs::write(
        package.join("plugin.toml"),
        "id = \"respawns\"\nname = \"Respawns\"\nversion = \"1.0.0\"\napi = \"1.0\"\nlibrary = \"respawns\"\n",
    )
    .unwrap();
    let source = dir.join("respawns.c");
    fs::write(&source, code).unwrap();
    hybrid_platform::process::Command::new("cc")
        .args(["-shared", "-fPIC", "-I"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../hybrid-abi/include"))
        .arg(format!("-DSOUL_TARGET=\"{}\"", loader::TARGET))
        .arg(format!("-DFOLDER=\"{}\"", dir.display()))
        .arg("-o")
        .arg(package.join(loader::library_file("respawns")))
        .arg(source)
        .status()
        .is_ok_and(|s| s.success())
}

/// The player dies in the world `from` and a plugin asks for its respawn: where it is alive
/// again, and what the plugin was asked.
fn die(server: &mut Server, dir: &Path, from: WorldId) -> (WorldId, hybrid_base::Vec3, String) {
    let asked = dir.join("asked.txt");
    let _ = fs::remove_file(&asked);
    on(server, from, |w| {
        let entities = w.entities_mut();
        let id = entities.player_by_uuid(UUID).unwrap();
        entities.player_mut(id).unwrap().survival.health = 0.0;
        w.players.request_respawn(id, true);
    });
    let deadline = Instant::now() + WAIT;
    while Instant::now() < deadline {
        server.step_once();
        let world = server.world_of(UUID).unwrap();
        let alive = on(server, world, |w| {
            let entities = w.entities();
            let id = entities.player_by_uuid(UUID)?;
            let alive = !entities.player(id)?.survival.is_dead_or_dying();
            alive.then(|| entities.store.get(id).unwrap().pos())
        });
        if let Some(pos) = alive {
            assert_eq!(server.global.departures.count(), 0);
            return (world, pos, fs::read_to_string(&asked).unwrap());
        }
    }
    panic!("the player never respawned");
}

#[test]
fn a_plugin_decides_where_a_player_respawns() {
    for (name, toml) in [
        ("respawn-sequential", ""),
        (
            "respawn-parallel",
            "[performance.tick]\nparallel-dimensions = true\n",
        ),
    ] {
        let dir = std::env::temp_dir().join(format!("hybrid-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        if !install(&dir, PLUGIN) {
            return;
        }
        let mut server = start_in(&dir, toml);
        let _inbound = server.join_unread("Reborn", UUID, None, 2);
        let deadline = Instant::now() + WAIT;
        while !on(&mut server, WorldId(0), |w| w.holds_player(UUID)) && Instant::now() < deadline {
            server.step_once();
        }
        let (nether, end) = (WorldId(1), WorldId(2));
        let handle = handle(&server.services(), end);
        let to = |place: &str| fs::write(dir.join("to.txt"), place).unwrap();
        let far = hybrid_base::Vec3::new(1000.5, 90.0, -1000.5);
        let place =
            |generation: u32, x: &str| format!("{} {generation} {x} 90 -1000.5", handle.index);

        // Into another world, nothing of it loaded.
        to(&place(handle.generation, "1000.5"));
        let (world, pos, asked) = die(&mut server, &dir, WorldId(0));
        assert_eq!((world, pos, &*asked), (end, far, "2 000 0\n"), "{name}");

        // A place that is none and a world that is gone: the usual place.
        for nowhere in [
            place(handle.generation, "nan"),
            place(handle.generation + 7, "1000.5"),
        ] {
            let from = server.world_of(UUID).unwrap();
            to(&nowhere);
            let (world, _, asked) = die(&mut server, &dir, from);
            assert_eq!(
                (world, &*asked),
                (WorldId(0), "2 000 0\n"),
                "{name}: {nowhere}"
            );
        }

        // An anchor loses its charge only when the player respawns at it.
        let anchor = BlockPos::new(8, 100, 8);
        let charges =
            |server: &mut Server| on(server, nether, |w| w.level_mut().block(anchor).get(CHARGES));
        on(&mut server, nether, |w| {
            let level = w.level_mut();
            level.load_chunk(anchor.chunk());
            // Without Vanilla's data pack no dimension has the attribute.
            level.settings.respawn_anchor_works = true;
            for (x, z) in (6..=10).flat_map(|x| (6..=10).map(move |z| (x, z))) {
                level.set_block(
                    BlockPos::new(x, 99, z),
                    ids::STONE.default_state(),
                    update::ALL,
                );
                for y in 100..=102 {
                    level.set_block(
                        BlockPos::new(x, y, z),
                        ids::AIR.default_state(),
                        update::ALL,
                    );
                }
            }
            let charged = ids::RESPAWN_ANCHOR.default_state().set(CHARGES, 2);
            level.set_block(anchor, charged, update::ALL);
        });
        on(&mut server, WorldId(0), |w| {
            let entities = w.entities_mut();
            let id = entities.player_by_uuid(UUID).unwrap();
            entities.player_mut(id).unwrap().survival.respawn = Some(RespawnConfig {
                dimension: names::dimension::THE_NETHER.to_owned(),
                pos: anchor,
                yaw: 0.0,
                pitch: 0.0,
                forced: false,
            });
        });
        to(&place(handle.generation, "1000.5"));
        let (world, pos, asked) = die(&mut server, &dir, WorldId(0));
        assert_eq!((world, pos, &*asked), (end, far, "2 010 1\n"), "{name}");
        assert_eq!(charges(&mut server), Some(2), "{name}");
        to("");
        let (world, _, asked) = die(&mut server, &dir, end);
        assert_eq!((world, &*asked), (nether, "2 010 1\n"), "{name}");
        assert_eq!(charges(&mut server), Some(1), "{name}");

        // The anchor is gone: around the default spawn, not in the anchor's world.
        on(&mut server, nether, |w| {
            w.level_mut()
                .set_block(anchor, ids::AIR.default_state(), update::ALL)
        });
        let (world, _, asked) = die(&mut server, &dir, nether);
        assert_eq!((world, &*asked), (WorldId(0), "2 001 0\n"), "{name}");

        // Back from the End's credits: asked as well, and it keeps what it carries.
        to(&place(handle.generation, "1000.5"));
        let _ = fs::remove_file(dir.join("asked.txt"));
        on(&mut server, WorldId(0), |w| {
            let entities = w.entities_mut();
            let id = entities.player_by_uuid(UUID).unwrap();
            let player = entities.player_mut(id).unwrap();
            player.survival.portal.won_game = true;
            player.survival.xp.level = 7;
            w.players.request_respawn(id, false);
        });
        let deadline = Instant::now() + WAIT;
        while server.world_of(UUID) != Some(end) && Instant::now() < deadline {
            server.step_once();
        }
        let level = on(&mut server, end, |w| {
            let id = w.entities().player_by_uuid(UUID).unwrap();
            let survival = &w.entities().player(id).unwrap().survival;
            assert!(!survival.portal.won_game, "{name}");
            survival.xp.level
        });
        let asked = fs::read_to_string(dir.join("asked.txt")).unwrap();
        assert_eq!((level, &*asked), (7, "1 000 0\n"), "{name}");
        server.shutdown();
        let _ = fs::remove_dir_all(&dir);
    }
}
