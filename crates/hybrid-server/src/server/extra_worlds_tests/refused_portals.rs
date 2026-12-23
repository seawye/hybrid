//! Entities in a nether portal that has no landing on the other side stay in their world, once
//! and whole, as Vanilla works out the landing before the entity leaves: also through a save, an
//! unload and a stop on the way. Without data packs the test Nether is too low for a portal, so
//! none can be built there (a plugin that cancels `PortalCreateEvent` ends the same way).

use super::travel::on;
use super::*;
use hybrid_data::entity::{EntityTypeId, ids};
use hybrid_plugin_host::GlobalWorlds as _;

const NETHER: WorldId = WorldId(1);

/// Far from the spawn chunks: nothing has loaded the other side yet.
const FAR: i32 = 4008;

/// How long a test waits for the portals, below the time a test may take.
const SOON: Duration = Duration::from_secs(25);

/// Ticks until `done`, at most [`SOON`]; whether it got there.
fn step_until(server: &mut Server, mut done: impl FnMut(&mut Server) -> bool) -> bool {
    let deadline = Instant::now() + SOON;
    while !done(server) {
        if Instant::now() > deadline {
            return false;
        }
        server.step_once();
    }
    true
}

fn start_mode(name: &str, parallel: bool, toml: &str, at_once: bool) -> (PathBuf, Server) {
    let dir = new_dir(name);
    let server = start_again(&dir, parallel, toml, at_once);
    (dir, server)
}

fn start_again(dir: &Path, parallel: bool, toml: &str, at_once: bool) -> Server {
    let toml = format!("[performance.tick]\nparallel-dimensions = {parallel}\n{toml}");
    let mut server = start_loading(dir, &toml, at_once);
    server.set_pause_when_empty(0);
    server
}

/// Builds a nether portal around `x`, 200, 8 of `world`, whose chunk stays loaded.
fn portal(server: &mut Server, world: WorldId, x: i32) {
    let dims = server.global.world.dimensions.clone();
    let name = dims.name(world).unwrap();
    let lines = [
        format!("forceload add {x} 8"),
        format!("fill {} 199 8 {} 203 8 obsidian strict", x - 2, x + 2),
        format!(
            "fill {} 200 8 {} 202 8 nether_portal[axis=x] strict",
            x - 1,
            x + 1
        ),
    ];
    let built = step_until(server, |server| {
        for line in &lines {
            server.run_console_command(&format!("execute in {name} run {line}"));
        }
        on(server, world, |w| {
            let at = w.level().block(hybrid_base::BlockPos::new(x, 200, 8));
            at.block() == hybrid_data::block::ids::NETHER_PORTAL
        })
    });
    assert!(built, "the portal stands");
}

/// The entities of `kind` in `world`: their stored data and whether they have a portal cooldown
/// (they went into a portal).
fn found(
    server: &mut Server,
    world: WorldId,
    kind: EntityTypeId,
) -> Vec<(hybrid_nbt::Compound, bool)> {
    on(server, world, |w| {
        let entities = w.entities();
        let store = &entities.store;
        store
            .ids()
            .filter(|&id| store.get(id).is_some_and(|e| e.kind() == kind))
            .map(|id| {
                let portals = entities.kinds_of(id).and_then(|k| k.portals.get(&id));
                (
                    w.level().save_entity(id).unwrap(),
                    portals.is_some_and(|p| p.cooldown > 0),
                )
            })
            .collect()
    })
}

/// Whether the stored `field` of the only entity of `kind` in `world` names `count` diamonds.
fn diamonds(
    server: &mut Server,
    world: WorldId,
    kind: EntityTypeId,
    field: &str,
    count: u8,
) -> bool {
    let all = found(server, world, kind);
    assert_eq!(all.len(), 1, "one {}", kind.name());
    let text = format!("{:?}", all[0].0.get(field));
    text.contains("diamond") && text.contains(&count.to_string())
}

/// An item, a chest minecart, a boat with a pig and a leashed cow: each tries the portal, none
/// is lost or doubled, and what they hold, carry and hang on stays.
fn stay(case: &str, parallel: bool, x: i32) {
    let (dir, mut server) = start_mode(&format!("refused-{case}"), parallel, "", true);
    let home = WorldId(0);
    portal(&mut server, home, x);
    for line in [
        format!("setblock {} 200 8 oak_fence", x + 3),
        format!(
            "summon item {x} 200 8.5 {{NoGravity:1b,Item:{{id:\"minecraft:diamond\",count:7}}}}"
        ),
        format!(
            "summon chest_minecart {x} 200 8.5 {{NoGravity:1b,Items:[{{Slot:3b,id:\"minecraft:diamond\",count:9}}]}}"
        ),
        format!(
            "summon oak_boat {x} 200 8.5 {{NoGravity:1b,Passengers:[{{id:\"minecraft:pig\",NoAI:1b}}]}}"
        ),
        format!(
            "summon cow {x} 200 8.5 {{NoGravity:1b,NoAI:1b,leash:[I;{},200,8]}}",
            x + 3
        ),
    ] {
        server.run_console_command(&line);
    }
    let travellers = [ids::ITEM, ids::CHEST_MINECART, ids::OAK_BOAT, ids::COW];
    let tried = step_until(&mut server, |server| {
        let journal = server.global.world.level.writer().journal();
        server.global.departures.count() == 0
            && journal.is_some_and(|j| !j.in_transit())
            && travellers.iter().all(|&kind| {
                let all = found(server, home, kind);
                !all.is_empty() && all.iter().all(|(_, tried)| *tried)
            })
    });
    assert!(tried, "{case}: all four tried and are here");
    for _ in 0..3 {
        server.step_once();
    }
    assert!(diamonds(&mut server, home, ids::ITEM, "Item", 7), "{case}");
    assert!(
        diamonds(&mut server, home, ids::CHEST_MINECART, "Items", 9),
        "{case}"
    );
    let cows = found(&mut server, home, ids::COW);
    assert_eq!(cows.len(), 1, "{case}");
    assert!(
        cows[0].0.get("leash").is_some(),
        "{case}: still on its lead"
    );
    assert_eq!(found(&mut server, home, ids::PIG).len(), 1, "{case}");
    let riding = on(&mut server, home, |w| {
        let entities = w.entities();
        let mut all = entities.store.ids();
        all.any(|id| !entities.passengers_of(id).is_empty())
    });
    assert!(riding, "{case}: the pig still sits in the boat");
    for kind in travellers.into_iter().chain([ids::PIG]) {
        assert_eq!(found(&mut server, NETHER, kind).len(), 0, "{case}");
    }
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// The other side is at hand.
#[test]
fn entities_without_a_landing_stay() {
    stay("near", false, 8);
}

/// The chunks of the other side load first.
#[test]
fn entities_without_a_landing_come_back() {
    stay("far", false, FAR);
}

/// The other side ticks on its own thread.
#[test]
fn entities_without_a_landing_come_back_from_another_thread() {
    stay("own", true, FAR);
}

/// While a cart waits for the chunks of the other side, its world is not unloaded and no save
/// point is made without it; a stop then finds it no landing and saves it at home, once.
fn stop_on_the_way(case: &str, parallel: bool) {
    const CART: u128 = 0x2101;
    const LOBBY: &str = "[extra-worlds.lobby]\ngenerator = \"void\"\n";
    let lobby_of = |server: &Server| {
        let dims = &server.global.world.dimensions;
        dims.world("minecraft:lobby").unwrap()
    };
    let name = format!("refused-stop-{case}");
    let (dir, mut server) = start_mode(&name, parallel, LOBBY, false);
    let lobby = lobby_of(&server);
    portal(&mut server, lobby, FAR);
    server.run_console_command(&format!(
            "execute in minecraft:lobby run summon chest_minecart {FAR} 200 8.5 \
             {{UUID:[I;0,0,0,{CART}],NoGravity:1b,Items:[{{Slot:3b,id:\"minecraft:diamond\",count:9}}]}}"
        ));
    let waits = step_until(&mut server, |server| {
        let mut worlds = lent::LentWorlds::new(server);
        worlds.lend();
        worlds.travelling(CART)
    });
    assert!(waits, "{case}: it waits for the Nether");
    for save in [true, false] {
        assert!(
            server.unload_world(lobby, save).is_err(),
            "{case}: unloaded"
        );
    }
    {
        let mut worlds = lent::LentWorlds::new(&mut server);
        worlds.lend();
        assert!(!worlds.capture_group(), "{case}: a save point without it");
    }
    server.shutdown();

    let mut server = start_again(&dir, parallel, LOBBY, true);
    let lobby = lobby_of(&server);
    let back = step_until(&mut server, |server| {
        !found(server, lobby, ids::CHEST_MINECART).is_empty()
    });
    assert!(back, "{case}: saved at home");
    assert!(
        diamonds(&mut server, lobby, ids::CHEST_MINECART, "Items", 9),
        "{case}"
    );
    let there = found(&mut server, NETHER, ids::CHEST_MINECART);
    assert_eq!(there.len(), 0, "{case}");
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_stop_on_the_way_keeps_the_entity() {
    stop_on_the_way("one", false);
}

#[test]
fn a_stop_on_the_way_from_another_thread_keeps_the_entity() {
    stop_on_the_way("own", true);
}
