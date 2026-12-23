//! Event records of blocks.

use crate::prelude::*;

decl! {
    types {}
    consts {
        /// What set a block on fire ([`IgniteEvent::cause`]).
        pub mod ignite_cause: u32 {
            /// Anything else.
            UNKNOWN = 0,
            /// Flint and steel or a fire charge used by a player.
            FLINT_AND_STEEL = 1,
            /// Lava.
            LAVA = 2,
            /// Lightning.
            LIGHTNING = 3,
            /// Fire spreading.
            SPREAD = 4,
            /// A fireball.
            FIREBALL = 5,
            /// An explosion.
            EXPLOSION = 6,
            /// A burning projectile.
            ARROW = 7,
        }
        /// What primed TNT ([`TntPrimeEvent::cause`]).
        pub mod tnt_cause: u32 {
            /// Fire or lava next to it, or a burning projectile's fire.
            FIRE = 0,
            /// Redstone power.
            REDSTONE = 1,
            /// A player (flint and steel, fire charge).
            PLAYER = 2,
            /// An explosion.
            EXPLOSION = 3,
            /// A burning projectile.
            PROJECTILE = 4,
            /// An unstable TNT block was broken.
            BLOCK_BREAK = 5,
            /// A dispenser placed it primed.
            DISPENSER = 6,
        }
        /// Why a cauldron changes ([`CauldronEvent::reason`]).
        pub mod cauldron_reason: u32 {
            /// Anything else.
            UNKNOWN = 0,
            /// A bucket was filled from it.
            BUCKET_FILL = 1,
            /// A bucket was emptied into it.
            BUCKET_EMPTY = 2,
            /// A bottle was filled from it.
            BOTTLE_FILL = 3,
            /// A bottle was emptied into it.
            BOTTLE_EMPTY = 4,
            /// A banner was washed.
            BANNER_WASH = 5,
            /// Dyed armor was washed.
            ARMOR_WASH = 6,
            /// A shulker box was washed.
            SHULKER_WASH = 7,
            /// A burning entity was put out.
            EXTINGUISH = 8,
            /// Its content evaporated.
            EVAPORATE = 9,
            /// Rain, snow or dripstone filled it.
            NATURAL_FILL = 10,
        }
    }
    structs {
        /// `BLOCK_DROP`.
        pub struct BlockDropEvent {
            /// Header; cancellable: nothing drops.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// Who broke it ([`Uuid::NIL`] for none).
            pub player: Uuid,
            /// The block.
            pub pos: BlockPos,
            /// The broken state.
            pub state: BlockState,
            /// The drops.
            pub drops: Items<ItemStack>,
            /// Replaces the drops.
            pub drops_out: *const ItemsOut,
            /// The experience; changeable.
            pub experience: i32,
            /// Since 1.34. The block entity before a player removed it, as SNBT, or empty.
            pub block_entity: Str,
            /// Since 1.48. The item entity of each entry of `drops`, made but not yet in the
            /// world: a handler reads and changes them (their stacks too) with the entity
            /// functions, and one it removes does not drop. Entity queries leave them out. What
            /// is left joins the world after the event.
            pub entities: Items<Uuid>,
            /// Since 1.48. One byte per entry of `entities`, 1 at the start: a handler sets an
            /// entry to 0 so that item does not drop.
            pub add: ItemsMut<u8>,
        }
        /// `BLOCK_GROW`, `BLOCK_FORM`, `BLOCK_SPREAD`, `BLOCK_FADE`, `LEAVES_DECAY` and
        /// `BLOCK_BURN`.
        pub struct BlockChangeEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The block.
            pub pos: BlockPos,
            /// Its state now.
            pub old_state: BlockState,
            /// The state it gets ([`block_state::NONE`] for leaves that decay and burnt blocks:
            /// they become air).
            pub new_state: BlockState,
        }
        /// `BLOCK_FLUID_FLOW`.
        pub struct FluidFlowEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The block the fluid flows from.
            pub from: BlockPos,
            /// The block it flows into.
            pub pos: BlockPos,
            /// That block's state now.
            pub old_state: BlockState,
            /// The state it gets.
            pub new_state: BlockState,
        }
        /// `BLOCK_IGNITE`.
        pub struct IgniteEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The fire's block.
            pub pos: BlockPos,
            /// One of [`ignite_cause`].
            pub cause: u32,
            /// The entity that caused it ([`Uuid::NIL`] when unknown).
            pub entity: Uuid,
            /// The player that caused it ([`Uuid::NIL`] when unknown).
            pub player: Uuid,
        }
        /// `STRUCTURE_GROW`.
        pub struct StructureGrowEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The sapling or mushroom.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The player when bone meal did it ([`Uuid::NIL`] otherwise).
            pub player: Uuid,
        }
        /// `BLOCK_PISTON`.
        pub struct PistonEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The piston.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// Whether it extends (else it retracts).
            pub extending: Bool,
            /// Its facing, one of [`face`].
            pub facing: u32,
            /// The blocks it moves.
            pub moved: Items<BlockPos>,
            /// The blocks it breaks.
            pub broken: Items<BlockPos>,
        }
        /// `SIGN_CHANGE`.
        pub struct SignChangeEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// The sign.
            pub pos: BlockPos,
            /// Whether the front side changes (else the back).
            pub front: Bool,
            /// The four lines as plain text.
            pub lines: Items<Str>,
            /// Replaces the lines: a JSON array of four texts (strings or components).
            pub lines_out: *const TextOut,
        }
        /// `BLOCK_DISPENSE`.
        pub struct DispenseEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The dispenser or dropper.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The stack it dispenses; changeable.
            pub item: ItemStack,
        }
        /// `BLOCK_REDSTONE`.
        pub struct RedstoneEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The component.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The power it had (0 to 15).
            pub old_power: i32,
            /// The power it gets; changeable (0 to 15).
            pub new_power: i32,
        }
        /// `NOTE_PLAY`.
        pub struct NotePlayEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The note block.
            pub pos: BlockPos,
            /// Its instrument as the block state names it, e.g. `harp`.
            pub instrument: Str,
            /// The note (0 to 24); changeable.
            pub note: i32,
        }
        /// `BELL_RING`.
        pub struct BellRingEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The bell.
            pub pos: BlockPos,
            /// The side it was hit on, one of [`face`].
            pub face: u32,
            /// Who rang it ([`Uuid::NIL`] for redstone).
            pub entity: Uuid,
        }
        /// `BELL_RESONATE`.
        pub struct BellResonateEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The bell.
            pub pos: BlockPos,
            /// The raiders it reveals.
            pub raiders: Items<Uuid>,
            /// Per raider: 1 reveals it; a handler sets 0 to keep it hidden.
            pub reveal: ItemsMut<Bool>,
        }
        /// `TNT_PRIME`.
        pub struct TntPrimeEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The TNT.
            pub pos: BlockPos,
            /// One of [`tnt_cause`].
            pub cause: u32,
            /// The entity that primed it ([`Uuid::NIL`] for none).
            pub entity: Uuid,
            /// Whether `source` is set.
            pub has_source: Bool,
            /// The block that primed it: the fire, the redstone source or the dispenser.
            pub source: BlockPos,
        }
        /// `SPONGE_ABSORB`.
        pub struct SpongeAbsorbEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The sponge.
            pub pos: BlockPos,
            /// The water blocks it takes.
            pub blocks: Items<BlockPos>,
            /// Per block: 1 takes it; a handler sets 0 to leave it.
            pub keep: ItemsMut<Bool>,
        }
        /// `CAULDRON_LEVEL_CHANGE`.
        pub struct CauldronEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The cauldron.
            pub pos: BlockPos,
            /// Its state now.
            pub old_state: BlockState,
            /// The state it gets; changeable.
            pub new_state: BlockState,
            /// The entity behind it ([`Uuid::NIL`] for none).
            pub entity: Uuid,
            /// One of [`cauldron_reason`].
            pub reason: u32,
        }
        /// `BLOCK_PHYSICS`.
        pub struct PhysicsEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The block that reacts.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The block that changed next to it.
            pub source: BlockPos,
            /// That block's state.
            pub source_state: BlockState,
        }
        /// `BLOCK_PHYSICS_BATCH`. Since 1.29. The `BLOCK_PHYSICS` events of one block change's
        /// neighbours, in the order the single events would fire, for a handler with
        /// [`subscribe_flag::BATCH`](crate::events::subscribe_flag::BATCH). Each entry is one
        /// event; the world does not change between them.
        pub struct PhysicsBatchEvent {
            /// Header; `cancelled` is unused and stays 0: each entry has its own.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The state of the block that changed (the `source_state` of every entry).
            pub source_state: BlockState,
            /// The events (at least 2); valid only during the call.
            pub entries: ItemsMut<PhysicsEntry>,
        }
        /// One event of a [`PhysicsBatchEvent`]. Since 1.29.
        pub struct PhysicsEntry {
            /// The block that reacts.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The block that changed next to it.
            pub source: BlockPos,
            /// Cancelled (in: 0; out: the handlers' decision): it keeps its state.
            pub cancelled: u32,
        }
        /// `BLOCK_DAMAGE` and `BLOCK_DAMAGE_ABORT`.
        pub struct BlockDamageEvent {
            /// Header; cancellable (`BLOCK_DAMAGE`).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// The block.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The side it is hit on, one of [`face`].
            pub face: u32,
            /// The player's item.
            pub item: ItemStack,
            /// Whether it breaks at once; changeable (`BLOCK_DAMAGE`).
            pub insta_break: Bool,
        }
        /// `BLOCK_CAN_BUILD`.
        pub struct CanBuildEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player ([`Uuid::NIL`] for none).
            pub player: Uuid,
            /// The block.
            pub pos: BlockPos,
            /// The state to place.
            pub state: BlockState,
            /// The hand, one of [`hand`].
            pub hand: u32,
            /// Whether it may be placed; changeable.
            pub buildable: Bool,
        }
        /// `BLOCK_DISPENSE_ARMOR` and `BLOCK_SHEAR_ENTITY`.
        pub struct DispenseEntityEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The dispenser.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The armor or the shears.
            pub item: ItemStack,
            /// The entity.
            pub entity: Uuid,
            /// What shearing drops.
            pub drops: Items<ItemStack>,
            /// Replaces the drops.
            pub drops_out: *const ItemsOut,
        }
        /// `BLOCK_DISPENSE_LOOT` and `LOOT_GENERATE`.
        pub struct LootEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The block (trial spawner, vault, container).
            pub pos: BlockPos,
            /// The container entity, e.g. a chest minecart ([`Uuid::NIL`] for a block).
            pub entity: Uuid,
            /// The player behind it ([`Uuid::NIL`] for none).
            pub player: Uuid,
            /// The loot table, e.g. `minecraft:chests/simple_dungeon`.
            pub loot_table: Str,
            /// The loot.
            pub drops: Items<ItemStack>,
            /// Replaces the loot.
            pub drops_out: *const ItemsOut,
        }
        /// `GENERIC_GAME_EVENT`.
        pub struct GameSignalEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The game event, e.g. `minecraft:step`.
            pub event: Key,
            /// Where it happened.
            pub at: Vec3,
            /// The entity behind it ([`Uuid::NIL`] for none).
            pub entity: Uuid,
            /// How far it reaches in blocks; changeable (`GENERIC_GAME_EVENT`).
            pub radius: i32,
        }
        /// `ENTITY_BLOCK_FORM`.
        pub struct EntityBlockFormEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The block.
            pub pos: BlockPos,
            /// Its state now.
            pub old_state: BlockState,
            /// The state it gets.
            pub new_state: BlockState,
            /// The entity.
            pub entity: Uuid,
        }
        /// `SCULK_BLOOM`.
        pub struct SculkBloomEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The catalyst.
            pub pos: BlockPos,
            /// The charge it spreads; changeable.
            pub charge: i32,
        }
        /// `VAULT_DISPLAY_ITEM`.
        pub struct BlockItemEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The block.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The item; changeable.
            pub item: ItemStack,
        }
        /// `VAULT_CHANGE_STATE`.
        pub struct PlayerBlockChangeEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player behind it ([`Uuid::NIL`] for none).
            pub player: Uuid,
            /// The block.
            pub pos: BlockPos,
            /// Its state now.
            pub old_state: BlockState,
            /// The state it gets.
            pub new_state: BlockState,
        }
        /// `BEACON_APPLY_EFFECT`.
        pub struct BeaconApplyEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The beacon.
            pub pos: BlockPos,
            /// The player.
            pub player: Uuid,
            /// The effect.
            pub effect: Key,
            /// Its amplifier; changeable.
            pub amplifier: i32,
            /// Its duration in ticks; changeable.
            pub duration: i32,
            /// Whether it is the primary effect.
            pub primary: Bool,
        }
        /// `BLOCK_BREAK_BLOCK`.
        pub struct BlockBreakBlockEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The broken block.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The block that broke it.
            pub source: BlockPos,
            /// The drops.
            pub drops: Items<ItemStack>,
            /// Replaces the drops.
            pub drops_out: *const ItemsOut,
        }
        /// `BLOCK_BREAK_PROGRESS`.
        pub struct BreakProgressEvent {
            /// Header (not cancellable).
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The block.
            pub pos: BlockPos,
            /// Who breaks it.
            pub entity: Uuid,
            /// The progress (0 to 1).
            pub progress: f32,
        }
        /// `BLOCK_PRE_DISPENSE`.
        pub struct PreDispenseEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The dispenser or dropper.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The stack in the slot.
            pub item: ItemStack,
            /// The slot.
            pub slot: i32,
        }
        /// `PLAYER_SHEAR_BLOCK`.
        pub struct ShearBlockEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The player.
            pub player: Uuid,
            /// The block.
            pub pos: BlockPos,
            /// Its state.
            pub state: BlockState,
            /// The shears.
            pub item: ItemStack,
            /// The hand, one of [`hand`].
            pub hand: u32,
            /// The drops.
            pub drops: Items<ItemStack>,
            /// Replaces the drops.
            pub drops_out: *const ItemsOut,
        }
        /// `TARGET_HIT`.
        pub struct TargetHitEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The target block.
            pub pos: BlockPos,
            /// The projectile.
            pub projectile: Uuid,
            /// The side it hit, one of [`face`].
            pub face: u32,
            /// The signal strength (1 to 15); changeable.
            pub signal: i32,
        }
        /// `BLOCK_DESTROY`.
        pub struct BlockDestroyEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The block.
            pub pos: BlockPos,
            /// Its state.
            pub old_state: BlockState,
            /// The state it gets.
            pub new_state: BlockState,
            /// Whether it drops; changeable.
            pub drops: Bool,
            /// Whether the break effect plays; changeable.
            pub effect: Bool,
        }
        /// `COMPOST_ITEM`.
        pub struct CompostEvent {
            /// Header; cancellable.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The composter.
            pub pos: BlockPos,
            /// The villager or player ([`Uuid::NIL`] for a hopper).
            pub entity: Uuid,
            /// The item.
            pub item: ItemStack,
            /// Whether the level rises; changeable. Before 1.52 it was set for every item.
            pub raise: Bool,
            /// Since 1.52. By how many levels it rises, 0 for none; changeable.
            pub levels: i32,
        }
        /// `BLOCK_RECEIVE_GAME_EVENT`. Since 1.3.
        pub struct BlockGameEvent {
            /// Header; cancellable: the block ignores the game event.
            pub header: EventHeader,
            /// The world.
            pub world: WorldHandle,
            /// The listening block.
            pub pos: BlockPos,
            /// The game event, e.g. the key of `minecraft:step`.
            pub event: Key,
            /// The entity that caused it (zero for none).
            pub source: Uuid,
        }
    }
}
