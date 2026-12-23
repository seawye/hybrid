use super::*;

use hybrid_chunk::slots::{ChunkGeneratorProvider, WorldInfo as GenInfo};
use hybrid_handover::Refused;
use hybrid_plugin_host::Handover;
use hybrid_plugin_host::api::Subject;

/// What a plugin read of the world `key` got while its generator was built, as a plugin
/// generator's `WorldInitEvent` reads it: whether the world could be lent, and its spawn.
type Seen = Arc<Mutex<Vec<(Result<(), Refused>, Option<Location>)>>>;

/// The built-in generators, reading the world they build a generator for first.
struct ReadWhileBuilt {
    inner: Box<dyn ChunkGeneratorProvider>,
    services: crate::plugins::Services,
    dimensions: crate::dimensions::Dimensions,
    key: &'static str,
    seen: Seen,
}

impl ChunkGeneratorProvider for ReadWhileBuilt {
    fn create(
        &self,
        world: &GenInfo,
    ) -> Result<Arc<dyn hybrid_chunk::slots::ChunkGenerator>, String> {
        if world.dimension == self.key {
            // Not loaded yet: `Dimensions::world` skips it.
            let id = (0..self.dimensions.len())
                .filter_map(|i| u16::try_from(i).ok().map(WorldId))
                .find(|&w| self.dimensions.name(w) == Some(self.key))
                .expect("registered");
            let handle = WorldHandle {
                index: u32::from(id.0),
                generation: self.dimensions.generation(id).expect("registered"),
            };
            let lent = self
                .services
                .with_world(handle.index, false, &mut |_, _| {});
            let mut spawn = None;
            self.services.building(&Subject::World(handle), &mut |w| {
                spawn = WorldsRead::spawn(w, handle).ok();
            });
            self.seen.lock().unwrap().push((lent, spawn));
        }
        self.inner.create(world)
    }
}

/// Stands in for the generators while they are wrapped.
struct Placeholder;

impl ChunkGeneratorProvider for Placeholder {
    fn create(&self, _: &GenInfo) -> Result<Arc<dyn hybrid_chunk::slots::ChunkGenerator>, String> {
        Err("no generator".into())
    }
}

fn read_while_built(server: &mut Server, key: &'static str) -> Seen {
    let seen = Seen::default();
    let inner = std::mem::replace(&mut server.factory.generator, Box::new(Placeholder));
    server.factory.generator = Box::new(ReadWhileBuilt {
        inner,
        services: server.services(),
        dimensions: server.global.world.dimensions.clone(),
        key,
        seen: Arc::clone(&seen),
    });
    seen
}

fn spawn_of(seen: &Seen) -> (Result<(), Refused>, [f64; 3], f32, f32) {
    let (lent, spawn) = seen.lock().unwrap().pop().expect("the generator was built");
    let at = spawn.expect("the spawn is answered while the world is built");
    (lent, [at.pos.x, at.pos.y, at.pos.z], at.yaw, at.pitch)
}

/// A new world's spawn read while its generator is built (a plugin generator's
/// `WorldInitEvent`) is Vanilla's default of its new level data, as Paper fires the event
/// before it searches the initial spawn; once attached the world answers it itself.
#[test]
fn a_new_world_answers_the_default_spawn_while_it_is_built() {
    let (dir, mut server) = start("building-spawn-new", "");
    let seen = read_while_built(&mut server, "minecraft:arena");
    let services = server.services();
    let arena = open(&services, "Arena", world_create_flag::SEED).unwrap();
    let arena = WorldId(u16::try_from(arena.index).unwrap());
    server.step_until_loaded(arena);
    assert_eq!(
        spawn_of(&seen),
        (Err(Refused::Closed), [0.0, 0.0, 0.0], 0.0, 0.0)
    );
    assert_eq!(server.global.world.dimensions.building_spawn(arena), None);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}

/// A saved world's spawn read while its generator is built again is its saved spawn.
#[test]
fn a_saved_world_answers_its_saved_spawn_while_it_is_built() {
    let (dir, mut server) = start("building-spawn-saved", "");
    let services = server.services();
    let arena = open(&services, "Arena", world_create_flag::SEED).unwrap();
    let arena = WorldId(u16::try_from(arena.index).unwrap());
    server.step_until_loaded(arena);
    check_extra_spawn(&mut server, arena, 31, true);
    services
        .unload(&Caller::server(), handle(&services, arena), true)
        .unwrap();
    server.step_once();
    assert!(!server.global.world.dimensions.is_loaded(arena));

    let seen = read_while_built(&mut server, "minecraft:arena");
    open(&services, "Arena", world_create_flag::EXISTING).unwrap();
    server.step_until_loaded(arena);
    assert_eq!(
        spawn_of(&seen),
        (Err(Refused::Closed), [31.0, 89.0, -20.0], 47.5, -18.0)
    );
    check_extra_spawn(&mut server, arena, 31, false);
    server.shutdown();
    let _ = fs::remove_dir_all(&dir);
}
