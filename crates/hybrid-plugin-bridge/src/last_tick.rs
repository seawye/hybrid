//! Players of other worlds as their worlds ended their last tick, for plugin callbacks that
//! hold only their own world while the other worlds tick: what such a callback reads of them is
//! what Paper shows when the other world ticked before. Each world publishes its players at
//! the end of its tick ([`player_values`]); writes stay with the player's own world.

use hybrid_abi::entities::prop;
use hybrid_abi::worlds::{BiomeHit, BiomeSearch};
use hybrid_abi::{Key, Location, Uuid, Value, Vec3, WorldHandle, value_tag};
use hybrid_command_exec::systems::RegistryTags;
use hybrid_game::entities::Entities;
use hybrid_game::hooks::Place;
use hybrid_game::presence::{PLAYER_PROPS, PlayerValues};
use hybrid_plugin_host::api::{self, EntitiesRead, Error, Owned, Result, Subject, keys};
use hybrid_world::entity::{EntityFlags, EntityId};

use super::entities::tagged;
use crate::world_slots::PublishedTerrain;

/// The properties a world publishes of its players, in [`PlayerValues::props`] order: the
/// numbers and flags plugins commonly read of other players.
pub(crate) const PROPS: [u32; PLAYER_PROPS] = [
    prop::HEALTH,
    prop::MAX_HEALTH,
    prop::ABSORPTION,
    prop::AIR,
    prop::FIRE_TICKS,
    prop::FREEZE_TICKS,
    prop::FALL_DISTANCE,
    prop::TICKS_LIVED,
    prop::ON_GROUND,
    prop::SNEAKING,
    prop::SPRINTING,
    prop::SWIMMING,
    prop::GLIDING,
    prop::INVISIBLE,
    prop::GLOWING,
    prop::PLAYER_FOOD,
    prop::PLAYER_SATURATION,
    prop::PLAYER_EXHAUSTION,
    prop::PLAYER_XP_LEVEL,
    prop::PLAYER_XP_PROGRESS,
    prop::PLAYER_XP_TOTAL,
    prop::PLAYER_GAME_MODE,
    prop::PLAYER_FLYING,
    prop::PLAYER_MAY_FLY,
    prop::PLAYER_FLY_SPEED,
    prop::PLAYER_WALK_SPEED,
    prop::PLAYER_SELECTED_SLOT,
    prop::PLAYER_SLEEPING_IGNORED,
];

/// What a callback of another world reads of the player `id` until its world ends the next
/// tick: the same values its own world's `entities.get` answers now (a test holds them equal).
/// `None` for no such player.
pub fn player_values(
    entities: &Entities,
    id: EntityId,
    world: u16,
    generation: u32,
) -> Option<PlayerValues> {
    let e = entities.store.get(id)?;
    let p = entities.player(id)?;
    let s = &p.survival;
    let flags = e.flags();
    let flag = |f: EntityFlags| if flags.contains(f) { 1.0 } else { 0.0 };
    let bool = |b: bool| if b { 1.0 } else { 0.0 };
    let rot = e.rot();
    let pos = e.pos();
    Some(PlayerValues {
        world,
        generation,
        pos,
        rot: (rot.y_rot, rot.x_rot),
        velocity: e.velocity(),
        props: [
            f64::from(s.health),
            f64::from(s.max_health()),
            f64::from(s.absorption),
            f64::from(s.air),
            f64::from(s.fire_ticks),
            f64::from(s.ticks_frozen),
            s.fall_distance,
            f64::from(s.tick_count),
            flag(EntityFlags::ON_GROUND),
            flag(EntityFlags::CROUCHING),
            flag(EntityFlags::SPRINTING),
            flag(EntityFlags::SWIMMING),
            flag(EntityFlags::FALL_FLYING),
            flag(EntityFlags::INVISIBLE),
            flag(EntityFlags::GLOWING_TAG),
            f64::from(s.food.food_level),
            f64::from(s.food.saturation),
            f64::from(s.food.exhaustion),
            f64::from(s.xp.level),
            f64::from(s.xp.progress),
            f64::from(s.xp.total),
            f64::from(super::plugin_game_mode(p.game_mode)),
            bool(s.flying),
            bool(s.abilities.mayfly),
            f64::from(s.abilities.flying_speed),
            f64::from(s.abilities.walking_speed),
            f64::from(u32::try_from(p.inventory.selected).unwrap_or(0)),
            bool(s.sleeping_ignored),
        ],
    })
}

/// Runs `visitor` with the player `subject` of another world, or travelling between worlds, as
/// published before this world's tick, when `entities` finds it there.
pub(crate) fn visit(
    entities: &Entities,
    subject: &Subject,
    visitor: &mut dyn FnMut(&mut dyn api::World),
) {
    let Subject::Entity(uuid) = *subject else {
        return;
    };
    if let Some((values, between_worlds)) = entities.elsewhere.values(uuid.to_u128()) {
        visitor(&mut LastTick {
            uuid,
            values,
            between_worlds,
        });
    }
}

/// Runs `visitor` with the online player `subject` as its world published it last
/// ([`hybrid_plugin_host::Handover::published_player`]).
pub(crate) fn visit_published(
    players: &hybrid_server_state::player_list::PlayerList,
    subject: &Subject,
    visitor: &mut dyn FnMut(&mut dyn api::World),
) {
    let Subject::Entity(uuid) = *subject else {
        return;
    };
    let player = hybrid_server_state::player_list::Uuid(uuid.to_u128());
    let Some((_, presence)) = players.presence(player) else {
        return;
    };
    if let Some(values) = presence.read_values(u64::MAX) {
        visitor(&mut LastTick {
            uuid,
            values,
            between_worlds: presence.in_transit(),
        });
    }
}

/// Runs `visitor` with the world `world` as it publishes itself to every thread: read-only,
/// its spawn `spawn` ([`crate::world_slots::WorldSlot::published_spawn`]) and its generator with
/// the registry tags ([`crate::world_slots::WorldSlot::published_terrain`]).
pub(crate) fn visit_world(
    world: WorldHandle,
    spawn: Option<Place>,
    terrain: Option<(PublishedTerrain, std::sync::Arc<RegistryTags>)>,
    visitor: &mut dyn FnMut(&mut dyn api::World),
) {
    visitor(&mut Published {
        world,
        spawn,
        terrain,
    });
}

/// A world as it publishes itself to every thread: what Paper reads of a world from any thread
/// without its lock; everything else belongs to the world's owner.
struct Published {
    world: WorldHandle,
    spawn: Option<Place>,
    terrain: Option<(PublishedTerrain, std::sync::Arc<RegistryTags>)>,
}

impl Owned for Published {
    fn handle(&self) -> WorldHandle {
        self.world
    }

    fn owns(&self, subject: &Subject) -> bool {
        matches!(*subject, Subject::World(w) if (w.index, w.generation) == (self.world.index, self.world.generation))
    }

    fn missing_write(&self) -> Error {
        Error::wrong_owner()
    }
}

impl api::WorldsRead for Published {
    fn spawn(&self, _world: WorldHandle) -> Result<Location> {
        let spawn = self.spawn.as_ref().ok_or_else(Error::wrong_owner)?;
        let [x, y, z] = spawn.pos;
        Ok(Location {
            world: self.world,
            pos: Vec3 { x, y, z },
            yaw: spawn.yaw,
            pitch: spawn.pitch,
        })
    }

    /// On the world's generator, as Paper searches on the calling thread.
    fn locate_biome(&self, _world: WorldHandle, search: &BiomeSearch) -> Result<BiomeHit> {
        let (terrain, tags) = self.terrain.as_ref().ok_or_else(Error::wrong_owner)?;
        crate::world_extras::locate_biome_in(
            terrain.generation.as_ref(),
            terrain.heights,
            tags,
            search,
        )
    }
}

/// A player of another world as its world ended its last tick: read-only; what it does not
/// hold belongs to the player's own world.
struct LastTick {
    uuid: Uuid,
    values: PlayerValues,
    /// The player travels between worlds.
    between_worlds: bool,
}

impl Owned for LastTick {
    fn handle(&self) -> WorldHandle {
        WorldHandle {
            index: u32::from(self.values.world),
            generation: self.values.generation,
        }
    }

    fn owns(&self, subject: &Subject) -> bool {
        matches!(*subject, Subject::Entity(uuid) if uuid.to_u128() == self.uuid.to_u128())
    }

    fn missing_write(&self) -> Error {
        Error::wrong_owner()
    }

    fn between_worlds(&self) -> bool {
        self.between_worlds
    }
}

impl EntitiesRead for LastTick {
    fn location(&self, _entity: Uuid) -> Result<Location> {
        let v = &self.values;
        Ok(Location {
            world: self.handle(),
            pos: Vec3 {
                x: v.pos.x,
                y: v.pos.y,
                z: v.pos.z,
            },
            yaw: v.rot.0,
            pitch: v.rot.1,
        })
    }

    fn velocity(&self, _entity: Uuid) -> Result<Vec3> {
        let v = self.values.velocity;
        Ok(Vec3 {
            x: v.x,
            y: v.y,
            z: v.z,
        })
    }

    fn kind(&self, _entity: Uuid) -> Result<Key> {
        keys::intern(hybrid_data::entity::ids::PLAYER.name())
    }

    fn get(&self, _entity: Uuid, p: u32) -> Result<Value> {
        let i = PROPS
            .iter()
            .position(|&q| q == p)
            .ok_or_else(Error::wrong_owner)?;
        Ok(tagged(p, self.values.props[i]))
    }

    fn get_many(&self, entity: Uuid, props: &[u32], out: &mut [Value]) -> Result<()> {
        if props.len() != out.len() {
            return Err(Error::invalid("out must hold one value per property"));
        }
        for (&p, slot) in props.iter().zip(out.iter_mut()) {
            *slot = self.get(entity, p).unwrap_or(Value {
                tag: value_tag::NONE,
                ..tagged(p, 0.0)
            });
        }
        Ok(())
    }
}

impl api::AdvancementsRead for LastTick {}
impl api::AiRead for LastTick {}
impl api::AiWrite for LastTick {}
impl api::BlocksRead for LastTick {}
impl api::BlocksWrite for LastTick {}
impl api::BossBarsRead for LastTick {}
impl api::BossBarsWrite for LastTick {}
impl api::ChunksRead for LastTick {}
impl api::ChunksWrite for LastTick {}
impl api::CommandsWrite for LastTick {}
impl api::EntitiesWrite for LastTick {}
impl api::InventoriesRead for LastTick {}
impl api::InventoriesWrite for LastTick {}
impl api::MenuTargetsRead for LastTick {}
impl api::MenuTargetsWrite for LastTick {}
impl api::MenuStorageWrite for LastTick {}
impl api::LootRead for LastTick {}
impl api::PlayersRead for LastTick {}
impl api::PlayersWrite for LastTick {}
impl api::RaidsRead for LastTick {}
impl api::RaidsWrite for LastTick {}
impl api::FakePlayersWorld for LastTick {}
impl api::RecipesRead for LastTick {}
impl api::RecipesWrite for LastTick {}
impl api::StructuresRead for LastTick {}
impl api::StructuresWrite for LastTick {}
impl api::WorldsRead for LastTick {}
impl api::WorldsWrite for LastTick {}

impl EntitiesRead for Published {}
impl api::AdvancementsRead for Published {}
impl api::AiRead for Published {}
impl api::AiWrite for Published {}
impl api::BlocksRead for Published {}
impl api::BlocksWrite for Published {}
impl api::BossBarsRead for Published {}
impl api::BossBarsWrite for Published {}
impl api::ChunksRead for Published {}
impl api::ChunksWrite for Published {}
impl api::CommandsWrite for Published {}
impl api::EntitiesWrite for Published {}
impl api::InventoriesRead for Published {}
impl api::InventoriesWrite for Published {}
impl api::MenuTargetsRead for Published {}
impl api::MenuTargetsWrite for Published {}
impl api::MenuStorageWrite for Published {}
impl api::LootRead for Published {}
impl api::PlayersRead for Published {}
impl api::PlayersWrite for Published {}
impl api::RaidsRead for Published {}
impl api::RaidsWrite for Published {}
impl api::FakePlayersWorld for Published {}
impl api::RecipesRead for Published {}
impl api::RecipesWrite for Published {}
impl api::StructuresRead for Published {}
impl api::StructuresWrite for Published {}
impl api::WorldsWrite for Published {}

#[cfg(test)]
mod tests {
    use hybrid_game::hooks::HookWorld;
    use hybrid_game::player::PlayerData;
    use hybrid_plugin_host::api::{EntitiesRead, EntitiesWrite, Error};
    use hybrid_world::entity::{EntityFlags, Rotation};

    use super::{LastTick, PROPS, player_values};
    use crate::LevelView;

    fn number(v: &hybrid_abi::Value) -> (u32, f64) {
        #[allow(clippy::cast_precision_loss, reason = "test values are small")]
        let n = if v.tag == hybrid_abi::value_tag::FLOAT {
            v.f
        } else {
            v.i as f64
        };
        (v.tag, n)
    }

    #[test]
    fn published_values_read_as_the_players_own_world_reads_them() {
        let mut level = crate::test_level::flat_level();
        let ids = std::sync::Arc::clone(level.network_ids_arc());
        let id = level.entities.spawn_player(
            &ids,
            1,
            hybrid_base::Vec3::new(1.5, -60.0, 2.5),
            Rotation::default(),
            PlayerData::placeholder(),
        );
        if let Some(mut e) = level.entities.store.get_mut(id) {
            e.set_flags(EntityFlags::CROUCHING | EntityFlags::GLOWING_TAG, true);
        }
        let p = level.entities.player_mut(id).expect("player");
        let s = &mut p.survival;
        s.health = 7.5;
        s.absorption = 2.0;
        s.air = 120;
        s.fire_ticks = 40;
        s.ticks_frozen = 3;
        s.fall_distance = 1.25;
        s.tick_count = 99;
        s.food.food_level = 11;
        s.food.saturation = 1.5;
        s.food.exhaustion = 0.75;
        s.xp.level = 4;
        s.xp.progress = 0.5;
        s.xp.total = 31;
        s.flying = true;
        s.abilities.mayfly = true;
        s.abilities.flying_speed = 0.07;
        s.abilities.walking_speed = 0.2;
        s.sleeping_ignored = true;
        p.inventory.selected = 5;
        let stacks = crate::items::Stacks::default();
        let view = LevelView::new(HookWorld::of(&level), 0, 0, &stacks);
        let uuid = hybrid_abi::Uuid::from_u128(1);
        let values = player_values(&level.entities, id, 2, 9).expect("published");
        let mut last = LastTick {
            uuid,
            values,
            between_worlds: false,
        };
        for (i, &p) in PROPS.iter().enumerate() {
            let own = view.get(uuid, p).expect("own world reads it");
            let published = last.get(uuid, p).expect("published");
            assert_eq!(number(&own), number(&published), "property {p} (index {i})");
        }
        let at = last.location(uuid).expect("location");
        assert_eq!((at.world.index, at.world.generation), (2, 9));
        assert!((at.pos.x - 1.5).abs() < f64::EPSILON && (at.pos.z - 2.5).abs() < f64::EPSILON);
        // Writes stay with the player's own world.
        let health = super::tagged(hybrid_abi::entities::prop::HEALTH, 20.0);
        assert_eq!(
            last.set(uuid, hybrid_abi::entities::prop::HEALTH, &health),
            Err(Error::wrong_owner())
        );
    }
}
