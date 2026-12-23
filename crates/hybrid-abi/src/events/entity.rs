//! Event records of entities, projectiles and vehicles.

use crate::prelude::*;

decl! {
    types {}
    consts {
        /// Why an entity spawns ([`EntitySpawnEvent::reason`]): Vanilla's `EntitySpawnReason`
        /// from 1 on.
        pub mod spawn_reason: u32 {
            /// Entities without a Vanilla reason (items, projectiles, experience orbs,
            /// lightning).
            DEFAULT = 0,
            /// Natural spawning.
            NATURAL = 1,
            /// World generation.
            CHUNK_GENERATION = 2,
            /// A monster spawner.
            SPAWNER = 3,
            /// A structure being placed.
            STRUCTURE = 4,
            /// Breeding.
            BREEDING = 5,
            /// Summoned by a mob.
            MOB_SUMMONED = 6,
            /// A jockey's rider.
            JOCKEY = 7,
            /// An event (cat and phantom spawning, wandering traders).
            EVENT = 8,
            /// A conversion.
            CONVERSION = 9,
            /// Zombie reinforcements.
            REINFORCEMENT = 10,
            /// Triggered (golems built, ...).
            TRIGGERED = 11,
            /// Emptied from a bucket.
            BUCKET = 12,
            /// A spawn egg or another spawning item.
            SPAWN_ITEM_USE = 13,
            /// `/summon`.
            COMMAND = 14,
            /// A dispenser.
            DISPENSER = 15,
            /// A patrol.
            PATROL = 16,
            /// A trial spawner.
            TRIAL_SPAWNER = 17,
            /// Arrived from another world.
            DIMENSION_TRAVEL = 18,
            /// A plugin.
            PLUGIN = 19,
        }
        /// Why a mob changes its target ([`EntityTargetEvent::reason`]).
        pub mod target_reason: u32 {
            /// Anything else.
            UNKNOWN = 0,
            /// The nearest player.
            CLOSEST_PLAYER = 1,
            /// The nearest entity of a kind it hunts.
            CLOSEST_ENTITY = 2,
            /// It was hurt by the target.
            RETALIATE = 3,
            /// Its owner was hurt by or hurt the target.
            OWNER = 4,
            /// It defends a village.
            DEFEND_VILLAGE = 5,
            /// It forgets its target (lost, dead or out of reach).
            FORGET = 6,
            /// Anger (memories, neutral mobs, raids).
            ANGER = 7,
            /// A plugin.
            PLUGIN = 8,
        }
        /// Portals ([`PortalEvent::portal`]).
        pub mod portal_kind: u32 {
            /// A nether portal.
            NETHER = 0,
            /// An end portal.
            END = 1,
            /// An end gateway.
            END_GATEWAY = 2,
        }
        /// Why an entity turns into another ([`TransformEvent::reason`]).
        pub mod transform_reason: u32 {
            /// Anything else.
            UNKNOWN = 0,
            /// A zombie villager is cured.
            CURED = 1,
            /// A villager is killed by a zombie and becomes a zombie villager.
            INFECTION = 2,
            /// A zombie drowns, or a husk turns into a zombie.
            DROWNED = 3,
            /// A skeleton freezes into a stray.
            FROZEN = 4,
            /// Struck by lightning.
            LIGHTNING = 5,
            /// A piglin or hoglin zombifies in the overworld.
            PIGLIN_ZOMBIFIED = 6,
            /// A mooshroom is sheared.
            SHEARED = 7,
            /// A slime or magma cube splits.
            SPLIT = 8,
            /// A tadpole grows up.
            METAMORPHOSIS = 9,
        }
        /// What [`AttributeChangeEvent::change`] changes.
        pub mod attribute_change: u32 {
            /// The base value is set.
            BASE = 0,
            /// A modifier is added.
            MODIFIER_ADD = 1,
            /// A modifier is removed.
            MODIFIER_REMOVE = 2,
        }
        /// Why a living entity regains health ([`RegainHealthEvent::reason`]).
        pub mod regain_reason: u32 {
            /// Natural regeneration on peaceful.
            REGEN = 0,
            /// Natural regeneration of a fed player.
            SATIATED = 1,
            /// Eating (a tamed animal fed).
            EATING = 2,
            /// An end crystal heals the ender dragon.
            ENDER_CRYSTAL = 3,
            /// Instant Health (or Instant Damage on the undead).
            MAGIC = 4,
            /// The Regeneration effect.
            MAGIC_REGEN = 5,
            /// A wither charging up after it was built.
            WITHER_SPAWN = 6,
            /// A wither's skull killed something.
            WITHER = 7,
            /// Anything else (golems repaired, plugins).
            CUSTOM = 8,
        }
        /// What sets an entity on fire ([`CombustEvent::cause`]).
        pub mod combust_cause: u32 {
            /// Neither a block nor an entity (sunlight, lightning).
            OTHER = 0,
            /// An entity ([`CombustEvent::combuster`]): Fire Aspect, burning arrows,
            /// fireballs.
            ENTITY = 1,
            /// A block ([`CombustEvent::pos`]): fire, lava, campfires, magma-like blocks.
            BLOCK = 2,
        }
    }
    structs {
        /// `ENTITY_DAMAGE`.
        pub struct EntityDamageEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The damage type.
            pub damage_type: Key,
            /// The damage after armour-independent scaling; changeable.
            pub amount: f32,
            /// The entity responsible (the shooter of a projectile; [`Uuid::NIL`] for none).
            pub attacker: Uuid,
            /// The entity that hit directly (the projectile; [`Uuid::NIL`] for none).
            pub direct: Uuid,
            /// Since 1.21. The damage protection of the entity's enchanted equipment against
            /// this damage (`EnchantmentHelper.getDamageProtection`, before the cap of 20); 0
            /// for none or damage that bypasses enchantments. Chance conditions of an
            /// enchantment's effect count as met.
            pub protection: f32,
            /// Since 1.41. The entity's armour (`getArmorValue`) when the event fires: what
            /// the server reduces the damage with after the event unless the damage type
            /// bypasses armour. 0 for an entity without armour.
            pub armor: f32,
            /// Since 1.41. Its armour toughness (`ARMOR_TOUGHNESS`) when the event fires.
            pub toughness: f32,
            /// Since 1.41. The amplifier of its Resistance effect, -1 for none.
            pub resistance: i32,
            /// Since 1.41. Its absorption (`getAbsorptionAmount`), which takes the damage left
            /// before its health.
            pub absorption: f32,
            /// Since 1.41. It wears something on its head: damage of `#damages_helmet` is cut
            /// to three quarters (Bukkit's `HARD_HAT` modifier).
            pub helmet: Bool,
        }
        /// `ENTITY_DEATH`.
        pub struct EntityDeathEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The damage type that killed it.
            pub damage_type: Key,
            /// The entity responsible ([`Uuid::NIL`] for none).
            pub killer: Uuid,
        }
        /// Since 1.50. `ENTITY_DYING`: before anything of the death happens. The handlers run with
        /// the entity still in the world and what it carries still on it; it loses that after the
        /// event, whatever they put there.
        pub struct EntityDyingEvent {
            /// Header; cancellable: it lives on with `revive_health`.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The entity responsible ([`Uuid::NIL`] for none).
            pub killer: Uuid,
            /// The damage type that kills it.
            pub damage_type: Key,
            /// What it drops.
            pub drops: Items<ItemStack>,
            /// Replaces the drops (none for no drops).
            pub drops_out: *const ItemsOut,
            /// The experience it drops; changeable.
            pub experience: i32,
            /// The sound of the death; changeable, [`key::NONE`](crate::key::NONE)
            /// for none.
            pub sound: Key,
            /// Its category, one of
            /// [`sound_source`](crate::players::sound_source); changeable.
            pub sound_source: u32,
            /// Its volume; changeable.
            pub sound_volume: f32,
            /// Its pitch; changeable.
            pub sound_pitch: f32,
            /// Whether it plays; changeable.
            pub play_sound: Bool,
            /// The health it lives on with when a handler cancels the event (its maximum health);
            /// changeable.
            pub revive_health: f64,
        }
        /// `ENTITY_SPAWN`.
        pub struct EntitySpawnEvent {
            /// Header; cancellable: it is not added.
            pub header: EventHeader,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// One of [`spawn_reason`].
            pub reason: u32,
            /// Where.
            pub at: Location,
            /// The parent or spawner entity, [`Uuid::NIL`] for none.
            pub parent: Uuid,
        }
        /// `ENTITY_DROPS`.
        pub struct EntityDropsEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The killer ([`Uuid::NIL`] for none).
            pub killer: Uuid,
            /// The damage type.
            pub damage_type: Key,
            /// The drops (a player's: its inventory).
            pub drops: Items<ItemStack>,
            /// Replaces the drops (none for no drops).
            pub drops_out: *const ItemsOut,
            /// The experience; changeable.
            pub experience: i32,
        }
        /// `ENTITY_TARGET`.
        pub struct EntityTargetEvent {
            /// Header; cancellable: it keeps its target.
            pub header: EventHeader,
            /// The mob.
            pub entity: Uuid,
            /// The new target, [`Uuid::NIL`] when it forgets it.
            pub target: Uuid,
            /// One of [`target_reason`].
            pub reason: u32,
        }
        /// `ENTITY_EXPLODE`.
        pub struct ExplodeEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// Its source entity, [`Uuid::NIL`] for a block.
            pub source: Uuid,
            /// The block that exploded (a bed or respawn anchor), when the source is no entity.
            pub source_pos: BlockPos,
            /// That block's state, [`block_state::NONE`] for an entity source.
            pub source_state: BlockState,
            /// The centre.
            pub center: Vec3,
            /// The radius; changeable.
            pub radius: f32,
            /// Flags from [`worlds::explode_flag`]; changeable.
            pub flags: u32,
            /// The blocks (not air) it would blow up.
            pub blocks: Items<BlockPos>,
            /// One byte per entry of `blocks`, 1 at the start: a handler sets an entry to 0 to
            /// keep that block.
            pub destroy: ItemsMut<u8>,
        }
        /// `ENTITY_PICKUP_ITEM`.
        pub struct PickupEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The entity that picks up (a player or a mob).
            pub entity: Uuid,
            /// The item, arrow or trident entity.
            pub item_entity: Uuid,
            /// The stack.
            pub item: ItemStack,
            /// How many it takes.
            pub count: u32,
        }
        /// `ENTITY_TAME`.
        pub struct TameEvent {
            /// Header; cancellable: the attempt fails.
            pub header: EventHeader,
            /// The animal.
            pub entity: Uuid,
            /// The new owner.
            pub owner: Uuid,
        }
        /// `ENTITY_BREED`.
        pub struct BreedEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The child (not yet added).
            pub child: Uuid,
            /// One parent.
            pub mother: Uuid,
            /// The other parent.
            pub father: Uuid,
            /// The player who bred them ([`Uuid::NIL`] for none).
            pub breeder: Uuid,
            /// The experience; changeable.
            pub experience: i32,
        }
        /// `ENTITY_PORTAL`.
        pub struct PortalEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The entity (players too).
            pub entity: Uuid,
            /// One of [`portal_kind`].
            pub portal: u32,
            /// Where it is.
            pub from: Location,
            /// The destination; changeable, also its world.
            pub to: Location,
        }
        /// `ENTITY_TRANSFORM`.
        pub struct TransformEvent {
            /// Header; cancellable: it stays.
            pub header: EventHeader,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The new entity.
            pub new_entity: Uuid,
            /// The new type.
            pub new_kind: Key,
            /// One of [`transform_reason`].
            pub reason: u32,
        }
        /// `ENTITY_RESURRECT`.
        pub struct EntityEvent {
            /// Header; cancellable where the kind says so.
            pub header: EventHeader,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
        }
        /// `SHEEP_DYE_WOOL`.
        pub struct SheepDyeEvent {
            /// Header; cancellable: the dye stays.
            pub header: EventHeader,
            /// The sheep.
            pub entity: Uuid,
            /// The player.
            pub player: Uuid,
            /// The dye colour, e.g. `lime`.
            pub color: Str,
        }
        /// `ENTITY_DROP_ITEM`.
        pub struct EntityDropItemEvent {
            /// Header; cancellable: nothing drops.
            pub header: EventHeader,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The item type.
            pub item: Key,
            /// Since 1.32. The item entity, made but not yet in the world (Bukkit's
            /// `getItemDrop`; its stack is the drop); cancelled, it goes again.
            pub drop: Uuid,
        }
        /// `ENTITY_ATTRIBUTE_CHANGE` (not for the transient modifiers of effects and
        /// equipment).
        pub struct AttributeChangeEvent {
            /// Header; cancellable: the command fails.
            pub header: EventHeader,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The attribute.
            pub attribute: Key,
            /// One of [`attribute_change`].
            pub change: u32,
            /// The modifier id (empty for the base value).
            pub modifier: Str,
            /// The new base value or the modifier's amount.
            pub amount: f64,
            /// The modifier's operation ([`entities::attribute_op`]).
            pub operation: u32,
        }
        /// `PROJECTILE_LAUNCH`.
        pub struct ProjectileLaunchEvent {
            /// Header; cancellable: it is removed.
            pub header: EventHeader,
            /// The projectile.
            pub projectile: Uuid,
            /// Its type.
            pub kind: Key,
            /// Its shooter ([`Uuid::NIL`] for none).
            pub shooter: Uuid,
        }
        /// `PROJECTILE_HIT`.
        pub struct ProjectileHitEvent {
            /// Header; cancellable: the hit is ignored.
            pub header: EventHeader,
            /// The projectile.
            pub projectile: Uuid,
            /// Its shooter ([`Uuid::NIL`] for none).
            pub shooter: Uuid,
            /// The entity hit ([`Uuid::NIL`] for a block).
            pub entity: Uuid,
            /// The block hit.
            pub pos: BlockPos,
            /// Its state ([`block_state::NONE`] for an entity hit).
            pub state: BlockState,
            /// The face hit, one of [`face`].
            pub face: u32,
        }
        /// `VEHICLE_ENTER` and `VEHICLE_EXIT`.
        pub struct VehicleEvent {
            /// Header; cancellable where the kind says so.
            pub header: EventHeader,
            /// The passenger.
            pub passenger: Uuid,
            /// The vehicle.
            pub vehicle: Uuid,
        }
        /// `ENTITY_REGAIN_HEALTH`. Since 1.3.
        pub struct RegainHealthEvent {
            /// Header; cancellable: no health is regained.
            pub header: EventHeader,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The health regained; changeable.
            pub amount: f32,
            /// One of [`regain_reason`].
            pub reason: u32,
            /// Since 1.18. `SATIATED`: the fast regeneration of a full food bar with saturation.
            pub fast: Bool,
        }
        /// `ENTITY_COMBUST`. Since 1.3.
        pub struct CombustEvent {
            /// Header; cancellable: the entity does not catch fire.
            pub header: EventHeader,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// How long it burns, in seconds; changeable.
            pub seconds: f32,
            /// One of [`combust_cause`].
            pub cause: u32,
            /// The entity that sets it on fire ([`Uuid::NIL`] unless the cause is an entity).
            pub combuster: Uuid,
            /// The block that sets it on fire (for the cause block).
            pub pos: BlockPos,
        }
        /// `ENTITY_SHOOT_BOW`. Since 1.3.
        pub struct ShootBowEvent {
            /// Header; cancellable: no projectile and no wear of the weapon, the ammunition is used
            /// up (a crossbow with all it had loaded). Before 1.49 it stayed.
            pub header: EventHeader,
            /// The shooter.
            pub shooter: Uuid,
            /// Its type.
            pub kind: Key,
            /// The bow or crossbow.
            pub bow: ItemStack,
            /// The ammunition shot.
            pub consumable: ItemStack,
            /// The projectile (not in the world yet). Since 1.49 handlers read and write it like
            /// any entity, and it is changeable: another entity's UUID (or [`Uuid::NIL`]) takes
            /// its place. It does not fly then, but the shot counts: the ammunition is used up
            /// and the weapon wears.
            pub projectile: Uuid,
            /// Its type.
            pub projectile_kind: Key,
            /// The hand holding the bow ([`hand`]).
            pub hand: u32,
            /// The force: a bow's draw (0 to 1), a crossbow's projectile speed. Before 1.48 a
            /// bow's was the arrow's speed: three times the draw of a player, 1.6 of a mob.
            pub force: f32,
        }
        /// `ENTITY_LOAD_CROSSBOW`. Since 1.52.
        pub struct LoadCrossbowEvent {
            /// Header; cancellable: the crossbow stays empty and nothing is used up.
            pub header: EventHeader,
            /// Who loads it.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The crossbow, not loaded yet.
            pub crossbow: ItemStack,
            /// The hand holding it ([`hand`]).
            pub hand: u32,
            /// Whether the load uses up the arrow or rocket; changeable. A projectile that cost
            /// nothing cannot be picked up, except in creative mode.
            pub consume: Bool,
        }
        /// `ENTITY_CHANGE_BLOCK`. Since 1.3.
        pub struct ChangeBlockEvent {
            /// Header; cancellable: the block stays.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The block.
            pub pos: BlockPos,
            /// The state the block is about to get.
            pub state: BlockState,
        }
        /// `POTION_SPLASH`. Since 1.3.
        pub struct PotionSplashEvent {
            /// Header; cancellable: no effects are applied (the potion breaks anyway).
            pub header: EventHeader,
            /// The potion.
            pub potion: Uuid,
            /// Its thrower ([`Uuid::NIL`] for none).
            pub shooter: Uuid,
            /// The entities in reach.
            pub entities: Items<Uuid>,
            /// Their intensities (0 to 1) in the order of `entities`; changeable (0 leaves the
            /// entity out).
            pub intensities: ItemsMut<f64>,
        }
        /// Since 1.8. A slot of an [`EquipmentChangeEvent`].
        pub struct EquipmentChange {
            /// The slot ([`equipment_slot`](crate::players::equipment_slot)).
            pub slot: u32,
            /// The stack before.
            pub old_item: ItemStack,
            /// The stack now.
            pub new_item: ItemStack,
        }
        /// Since 1.8. `EQUIPMENT_CHANGE`.
        pub struct EquipmentChangeEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The living entity.
            pub entity: Uuid,
            /// Its type.
            pub kind: Key,
            /// The slots that changed, in `EquipmentSlot` order.
            pub changes: Items<EquipmentChange>,
        }
    }
}
