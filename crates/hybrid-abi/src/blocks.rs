//! `hybrid.blocks`: blocks of a world on their owner: states, boxes of states, block
//! entities, biomes and light.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// How blocks are changed (`set`, `set_box`): `UPDATE` or `NO_PHYSICS`, since 1.8
        /// optionally with `SKIP_BLOCK_ENTITY_DROPS`. Other bits are invalid.
        pub mod set_mode: u32 {
            /// Vanilla's `setBlock` with neighbour and shape updates.
            UPDATE = 0,
            /// Without physics (Paper API semantics of `Block.setType(type, false)`): no
            /// neighbour or shape updates and no `onPlace` of the new block (a sponge does not
            /// absorb, TNT does not prime, fluids do not flow); clients still see the change.
            NO_PHYSICS = 1,
            /// Since 1.8. A bit for `UPDATE` or `NO_PHYSICS`: a block entity the change removes
            /// goes without its side effects (Vanilla's `UPDATE_SKIP_BLOCK_ENTITY_SIDEEFFECTS`),
            /// as Bukkit's `Block.setType` removes it first: container contents, a furnace's
            /// experience, a jukebox's record and a lectern's book are not dropped but lost.
            SKIP_BLOCK_ENTITY_DROPS = 1 << 8,
            /// Since 1.13. A bit for `set` with `UPDATE` (other calls and `NO_PHYSICS` ignore
            /// it): first loads the neighbour chunks a block physics handler may read, as one
            /// `chunks.load` each of those not loaded: the chunk beside a position within two
            /// blocks of a chunk's x or z edge, and the diagonal chunk when the position is on
            /// both edges. Handlers get the world read-only and cannot load them themselves. A
            /// chunk that cannot load does not stop the change.
            LOAD_EDGE_CHUNKS = 1 << 9,
            /// Since 1.15. For `set` and `set_box`: the upper 16 bits of the mode are Vanilla's
            /// update flags (`Block.UPDATE_*`, for example `18 << 16`), passed to `setBlock` as
            /// they are, instead of `UPDATE` or `NO_PHYSICS` and `SKIP_BLOCK_ENTITY_DROPS`
            /// (which must be zero then). `LOAD_EDGE_CHUNKS` acts when the flags update
            /// neighbours or their shapes.
            VANILLA_FLAGS = 1 << 10,
        }
        /// Limits of block boxes.
        pub mod block_limits: u32 {
            /// The most blocks one `get_box` or `set_box` call covers.
            MAX_BOX_VOLUME = 1 << 24,
        }
        /// Since 1.6. Properties of a block position for `prop` and `set_prop`.
        pub mod block_prop: u32 {
            /// The temperature there (`Biome.getTemperature(pos, seaLevel)`: the biome's
            /// with its modifier, lowered above the sea level), a [`value_tag::FLOAT`]; read
            /// only.
            TEMPERATURE = 1,
            /// A sign's `playerWhoMayEdit`, a [`value_tag::UUID`], nil for nobody. Not saved.
            SIGN_EDITOR = 2,
            /// Whether a plugin keeps a chest, ender chest, barrel or shulker box open
            /// (Paper's `Lidded.isOpen`). Setting true opens it as Paper's `Lidded.open` (the
            /// plugin counts as one viewer more: the lid opens, the sound plays), false takes
            /// that viewer away (`Lidded.close`; it closes unless players look into it). Not
            /// saved.
            LID_OPEN = 3,
            /// Whether a chest cannot be opened (`ChestBlock.isChestBlockedAt`: a block that
            /// conducts redstone or a sitting cat above it), read only.
            CHEST_BLOCKED = 4,
            /// Since 1.7. How fast a furnace, smoker or blast furnace cooks against Vanilla
            /// (Paper's `cookSpeedMultiplier`, 0 to 200, 1 by default), a
            /// [`value_tag::FLOAT`]. Saved as `Paper.CookSpeedMultiplier`.
            FURNACE_COOK_SPEED = 5,
            /// Since 1.7. The slots of a campfire that do not cook (Paper's `stopCooking`), a
            /// bit mask of slots 0 to 3. Saved as `Paper.StopCooking`.
            CAMPFIRE_STOPPED = 6,
            /// Since 1.7. The ticks a brewing stand's brewing takes (Paper's
            /// `recipeBrewTime`, 400 by default, at least 1). Saved as `Paper.RecipeBrewTime`.
            BREWING_RECIPE_TIME = 7,
            /// Since 1.7. The range a sculk sensor or calibrated sculk sensor hears vibrations
            /// in (Paper's listener range, 8 by default, at least 1). Saved as
            /// `Paper.ListenerRange`.
            SCULK_LISTENER_RANGE = 8,
            /// Since 1.7. The creaking a creaking heart protects (`creakingInfo`), a
            /// [`value_tag::UUID`], nil for none. Set a creaking of the world to bind it to the
            /// heart (`setCreakingInfo`, the creaking's home becomes the heart), nil to unbind
            /// the old one (`clearCreakingInfo`).
            CREAKING_HEART_CREAKING = 9,
            /// Since 1.7. Whether an ender chest cannot be opened (`EnderChestBlock`: a block
            /// that conducts redstone above it), read only.
            ENDER_CHEST_BLOCKED = 10,
            /// Since 1.11. Write true to remove the custom name of a block entity.
            CLEAR_CUSTOM_NAME = 11,
            /// Since 1.11. Write true to clear a skull's profile.
            CLEAR_PROFILE = 12,
            /// Since 1.11. Write true to clear a skull's note block sound.
            CLEAR_NOTE_BLOCK_SOUND = 13,
            /// Since 1.11. Write true to clear an end gateway's exit position.
            CLEAR_EXIT_PORTAL = 14,
            /// Since 1.11. Write true to clear a beehive's flower position.
            CLEAR_FLOWER = 15,
        }
        /// Since 1.7. Actions of [`Blocks::act`] on the block at a position. Each says what it
        /// takes from [`BlockActionSpec`] and what it writes; [`status::INVALID_ARGUMENT`] for
        /// a block of another kind.
        pub mod block_action: u32 {
            /// A jukebox with a disc starts its song from the beginning
            /// (`JukeboxSongPlayer.play`). Writes whether it started (false without a disc or
            /// while it plays).
            JUKEBOX_START = 1,
            /// A jukebox drops its disc as `popOutTheItem` and stops. Writes whether it had
            /// one.
            JUKEBOX_EJECT = 2,
            /// A decorated pot wobbles (`wobble`: the block event, no sound): `arg` 0
            /// positive (a hit it took), 1 negative (it is full). Writes true.
            POT_WOBBLE = 3,
            /// A sculk catalyst blooms as after a death near it: `charges` at `at` go to its
            /// sculk spreader (`SculkSpreader.addCursors`) and it sends the bloom block event.
            /// Writes true.
            CATALYST_BLOOM = 4,
            /// A sculk shrieker tries to shriek as on a vibration of the player `target` (nil:
            /// none; `tryShriek`, the warning level included). Writes true.
            SHRIEKER_SHRIEK = 5,
            /// A creaking heart spawns its creaking as at night (`spawnProtector`). Writes the
            /// creaking's UUID, none when none could spawn.
            CREAKING_HEART_SPAWN = 6,
            /// A creaking heart spreads resin once (`spreadResin`, the block events included).
            /// Writes where the resin went as a [`value_tag::VEC3`] block position, none when
            /// nowhere.
            CREAKING_HEART_SPREAD = 7,
            /// Since 1.12. Break as player `target` now. Writes whether removal succeeded.
            /// Requires exclusive access to both the player and the loaded block.
            BREAK_AS_PLAYER = 8,
        }
        /// What `destroy` does besides removing the block. Since 1.1.
        pub mod destroy_flag: u32 {
            /// Drops the block's loot (rolled with the tool and the breaker).
            DROP_ITEMS = 1,
            /// Drops the block's experience (with `DROP_ITEMS`).
            DROP_XP = 2,
            /// Shows the break particles and plays the break sound.
            EFFECTS = 4,
            /// Drops only if the block needs no correct tool or the tool is correct for it.
            CHECK_TOOL = 8,
        }
        /// Which redstone signal `signal` reads. Since 1.1.
        pub mod signal_kind: u32 {
            /// The strongest direct signal into the block from its neighbours (`getDirectSignalTo`).
            DIRECT_TO = 0,
            /// The strongest signal into the block from its neighbours (`getBestNeighborSignal`).
            NEIGHBOR = 1,
            /// The signal the neighbour at `pos` gives towards `face`, through conductors
            /// (`getSignal(pos, face)`).
            SIGNAL = 2,
            /// The direct signal the block at `pos` gives towards `face` (`getDirectSignal`).
            DIRECT = 3,
        }
        /// Which tick `tick_block` runs. Since 1.1.
        pub mod tick_kind: u32 {
            /// The block's scheduled tick (`BlockState.tick`).
            SCHEDULED = 0,
            /// The block's random tick (`BlockState.randomTick`).
            RANDOM = 1,
            /// The fluid's scheduled tick (`FluidState.tick`).
            FLUID = 2,
        }
        /// Which support of a face `face_sturdy` checks (`SupportType`). Since 1.4.
        pub mod support_type: u32 {
            /// The whole face.
            FULL = 0,
            /// The centre of the face (a lantern hangs from it).
            CENTER = 1,
            /// The rim of the face (a bell's support).
            RIGID = 2,
        }
        /// Since 1.10. The heightmaps of a chunk Vanilla keeps (`Heightmap.Types`) for
        /// `heights`.
        pub mod heightmap: u32 {
            /// The highest block that is not air (`WORLD_SURFACE`).
            WORLD_SURFACE = 0,
            /// The highest block that blocks motion (`OCEAN_FLOOR`).
            OCEAN_FLOOR = 1,
            /// The highest block that blocks motion or holds a fluid (`MOTION_BLOCKING`).
            MOTION_BLOCKING = 2,
            /// As `MOTION_BLOCKING` without leaves (`MOTION_BLOCKING_NO_LEAVES`).
            MOTION_BLOCKING_NO_LEAVES = 3,
        }
    }
    structs {
        /// The light at a position.
        pub struct Light {
            /// Sky light, 0 to 15.
            pub sky: u32,
            /// Block light, 0 to 15.
            pub block: u32,
        }
        /// Since 1.7. An action of [`Blocks::act`].
        pub struct BlockActionSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// One of [`block_action`].
            pub action: u32,
            /// The number the action takes, 0 otherwise.
            pub arg: i64,
            /// The entity the action is aimed at, [`Uuid::NIL`] otherwise.
            pub target: Uuid,
            /// A second position the action takes.
            pub at: BlockPos,
            /// Text the action takes, empty otherwise.
            pub data: Str,
        }
        /// Since 1.12. A single block and optional block entity change.
        pub struct BlockUpdate {
            /// Record size in bytes.
            pub size: u32,
            /// Target state.
            pub state: BlockState,
            /// One of [`set_mode`]. Replacement always suppresses container drops.
            pub mode: u32,
            /// Allow changing the block type.
            pub force: Bool,
            /// Required live block entity identity, or zero for an unbound snapshot.
            pub identity: u32,
            /// Top-level replacements as a binary named compound, or empty.
            pub nbt: Bytes,
            /// Top-level fields to remove.
            pub remove: Items<Str>,
        }
        /// Since 1.9. A world's read key ([`Blocks::read_key`]): opaque, compared only for
        /// equality of both fields.
        pub struct ReadKey {
            /// The world's chunk table: a world loaded again has another one.
            pub table: u64,
            /// The table's state: it only grows within a table.
            pub epoch: u64,
        }
        /// Since 1.3. A bell's state (`BellBlockEntity`).
        pub struct BellState {
            /// 1 while it swings (`shaking`).
            pub shaking: u32,
            /// Ticks since it was rung while it swings (`ticks`).
            pub shaking_ticks: i32,
            /// 1 while raiders near it make it resonate (`resonating`).
            pub resonating: u32,
            /// Ticks it resonated (`resonationTicks`).
            pub resonating_ticks: i32,
        }
    }
}

output_by_pointer!(Light);
output_by_pointer!(BellState);
output_by_pointer!(ReadKey);

interface! {
    /// Blocks on their owner. States are numeric ([`BlockState`]); `parse_state` and
    /// `state_text` convert them from and to text. Block arrays over a [`BlockBox`] are indexed
    /// `((y - min.y) * size_z + (z - min.z)) * size_x + (x - min.x)`.
    pub interface Blocks = "hybrid.blocks" (1, 15), export hybrid_blocks {
        /// The state of a text (`minecraft:stone`, `minecraft:oak_log[axis=x]`).
        fn parse_state(plugin: PluginId, text: Str) -> BlockState [global];
        /// The text of a state, e.g. `minecraft:oak_log[axis=y]`.
        fn state_text(plugin: PluginId, state: BlockState) -> Str [global];
        /// The block type of a state.
        fn state_type(plugin: PluginId, state: BlockState) -> Key [global];
        /// The state at a position; [`status::NOT_LOADED`] outside loaded chunks.
        fn get(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> BlockState [read(world, pos)];
        /// Sets a state (`mode` from [`set_mode`]); writes whether the block changed.
        fn set(ctx: Ctx, world: WorldHandle, pos: BlockPos, state: BlockState, mode: u32) -> Bool [write(world, pos)];
        /// The states of a box into `out` (its volume, at most
        /// [`block_limits::MAX_BOX_VOLUME`]); [`block_state::NONE`] outside loaded chunks.
        fn get_box(ctx: Ctx, world: WorldHandle, area: BlockBox, out: ItemsMut<BlockState>) [read(world)];
        /// Sets the states of a box (its volume, in array order); entries of
        /// [`block_state::NONE`] and positions outside loaded chunks are skipped. Writes how
        /// many blocks changed.
        fn set_box(ctx: Ctx, world: WorldHandle, area: BlockBox, states: Items<BlockState>, mode: u32) -> u64 [write(world)];
        /// The block entity as `/data get block` shows it, as SNBT; [`status::NOT_FOUND`]
        /// without one.
        fn entity_nbt(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> Str [read(world, pos)];
        /// Merges SNBT into a block entity as `/data merge block`; persistent data
        /// (`PublicBukkitValues`) and other servers' keys replace the old value instead (an
        /// empty compound removes it). Since 1.5 a beacon reads Paper's `Paper.Range` (its
        /// effect range in blocks; negative: Vanilla's) and a beehive Paper's
        /// `Bukkit.MaxEntities` (how many bees it holds, 3 in Vanilla) from these keys.
        fn merge_entity_nbt(ctx: Ctx, world: WorldHandle, pos: BlockPos, snbt: Str) [write(world, pos)];
        /// The biome at a position.
        fn biome(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> Key [read(world, pos)];
        /// Sets the biome of a box as `/fillbiome` (loaded chunks; clients get the chunks
        /// again).
        fn set_biome(ctx: Ctx, world: WorldHandle, area: BlockBox, biome: Key) [write(world)];
        /// The sky and block light at a position.
        fn light(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> Light [read(world, pos)];
        /// Since 1.1. Destroys the block as Vanilla's `destroyBlock`: it becomes the fluid it
        /// holds; `flags` from [`destroy_flag`]. The loot is rolled with `tool`
        /// ([`item_stack::EMPTY`]: none) and `breaker` (nil: none), without a drop event.
        /// Writes whether the block changed; air does not.
        fn destroy(ctx: Ctx, world: WorldHandle, pos: BlockPos, tool: ItemStack, breaker: Uuid, flags: u32) -> Bool [write(world, pos)];
        /// Since 1.1. The loot the block would drop when broken with `tool` by `breaker`
        /// (`Block.getDrops`), rolled once with a random of its own; nothing changes. A breaker
        /// that is not in this world counts as one the loot knows nothing about.
        fn drops(ctx: Ctx, world: WorldHandle, pos: BlockPos, tool: ItemStack, breaker: Uuid) -> Each<ItemStack> [read(world, pos)];
        /// Since 1.1. A redstone signal at `pos` ([`signal_kind`]; `face` from [`face`],
        /// ignored by `DIRECT_TO` and `NEIGHBOR`), 0 to 15.
        fn signal(ctx: Ctx, world: WorldHandle, pos: BlockPos, face: u32, kind: u32) -> u32 [read(world, pos)];
        /// Since 1.1. Bone meal on the block (`BoneMealItem.applyBonemeal` without an item or a
        /// player; `face` from [`face`] for water plants): writes whether it was used.
        fn bone_meal(ctx: Ctx, world: WorldHandle, pos: BlockPos, face: u32) -> Bool [write(world, pos)];
        /// Since 1.1. Runs one tick of the block now ([`tick_kind`]).
        fn tick_block(ctx: Ctx, world: WorldHandle, pos: BlockPos, kind: u32) [write(world, pos)];
        /// Since 1.2. Whether `state` could stay at `pos` (`BlockState.canSurvive`: its
        /// support), as Bukkit's `Block.canPlace` asks; nothing changes.
        fn can_survive(ctx: Ctx, world: WorldHandle, pos: BlockPos, state: BlockState) -> Bool [read(world, pos)];
        /// Since 1.2. Rings the bell at `pos` (`BellBlock.attemptToRing`): `entity` rings it
        /// (nil: none), `face` from [`face`] is the side it is hit on (any other value: the
        /// bell's facing). Writes whether it rang; a block that is no bell does not.
        fn ring_bell(ctx: Ctx, world: WorldHandle, pos: BlockPos, entity: Uuid, face: u32) -> Bool [write(world, pos)];
        /// Since 1.3. The state of the bell at `pos`; [`status::NOT_FOUND`] for a block that is
        /// no bell.
        fn bell(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> BellState [read(world, pos)];
        /// Since 1.3. Releases the bees of the beehive or bee nest at `pos` as Paper's
        /// `releaseBees(state, BEE_RELEASED, true)`: `releaseOccupant` also at night, in rain
        /// and with a blocked front. Writes the bees that came out;
        /// [`status::NOT_FOUND`] for a block that is no hive.
        fn release_bees(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> Each<Uuid> [write(world, pos)];
        /// Since 1.3. The bee `bee` of the same world enters the hive at `pos` as `addOccupant`
        /// (it leaves its vehicle, passengers and lead and is saved into the hive). Writes
        /// false when the hive is full; [`status::NOT_FOUND`] for a block that is no hive,
        /// [`status::INVALID_ARGUMENT`] for an entity that is no bee.
        fn add_bee(ctx: Ctx, world: WorldHandle, pos: BlockPos, bee: Uuid) -> Bool [write(world, pos)];
        /// Since 1.4. Whether a face of a state gives a support (`isFaceSturdy` on an empty
        /// level; `face` from [`face`], `support` from [`support_type`]).
        fn face_sturdy(plugin: PluginId, state: BlockState, face: u32, support: u32) -> Bool [global];
        /// Since 1.4. The collision boxes of a state at `pos` without an entity
        /// (`getCollisionShape`), relative to the block's corner: the random offset of bamboo
        /// and pointed dripstone at `pos` included.
        fn state_shape(plugin: PluginId, state: BlockState, pos: BlockPos) -> Each<Aabb> [global];
        /// Since 1.5. A dispenser or dropper dispenses once as on a redstone pulse
        /// (`dispenseFrom`, Bukkit's `Dispenser.dispense` and `Dropper.drop`); false for
        /// another block.
        fn dispense(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> Bool [write(world, pos)];
        /// Since 1.5. The song of the jukebox at `pos` stops (`JukeboxSongPlayer.stop`); its
        /// disc stays in. False for another block or a jukebox that plays nothing.
        fn stop_jukebox(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> Bool [write(world, pos)];
        /// Since 1.5. The part of the block at `pos` the player `player` of this world breaks
        /// per tick (`getDestroyProgress`, Bukkit's `Block.getBreakSpeed`): its main hand,
        /// equipment, mining attributes, effects, water and ground.
        fn destroy_progress(ctx: Ctx, world: WorldHandle, pos: BlockPos, player: Uuid) -> f32 [read(world, pos)];
        /// Since 1.5. Whether the block at `pos` suffocates entities in it
        /// (`BlockState.isSuffocating`).
        fn is_suffocating(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> Bool [read(world, pos)];
        /// Since 1.6. A property of the block position ([`block_prop`]);
        /// [`status::INVALID_ARGUMENT`] where the block has none.
        fn prop(ctx: Ctx, world: WorldHandle, pos: BlockPos, prop: u32) -> Value [read(world, pos)];
        /// Since 1.6. Sets a property of the block position ([`block_prop`]).
        fn set_prop(ctx: Ctx, world: WorldHandle, pos: BlockPos, prop: u32, value: In<Value>) [write(world, pos)];
        /// Since 1.7. Runs an action of the block at `pos` ([`block_action`]); the
        /// [`Value`] it wrote. [`status::NOT_LOADED`] outside loaded chunks.
        fn act(ctx: Ctx, world: WorldHandle, pos: BlockPos, spec: In<BlockActionSpec>) -> Value [write(world, pos)];
        /// Since 1.9. The world's read key: while it stays the same, the world's blocks and
        /// its set of loaded chunks stay the same, whatever changes them (ticks, plugins,
        /// players, world generation, other threads), so reads made under one key can be kept
        /// until it changes. A key that differs says something may have changed, not what.
        fn read_key(ctx: Ctx, world: WorldHandle) -> ReadKey [read(world)];
        /// Since 1.10. A heightmap of the loaded chunk `chunk_x`, `chunk_z` in one call: for
        /// each of its 256 columns (index `x + z * 16` of the chunk's own coordinates) the
        /// first Y above the highest matching block (the world's minimum Y for none), as
        /// Vanilla's `getHeight` answers; Bukkit's `getHighestBlockYAt` is one less. `out`
        /// holds 256 entries. [`status::NOT_LOADED`] for a chunk that is not loaded.
        fn heights(ctx: Ctx, world: WorldHandle, chunk_x: i32, chunk_z: i32, heightmap: u32, out: ItemsMut<i32>) [read(world)];
        /// Since 1.10. A persistent data value (one element) of the block entity at `pos`;
        /// [`status::NOT_FOUND`] when there is none or no block entity. Keys as for entities;
        /// saved with the block entity in `PublicBukkitValues` as Bukkit servers save it, so
        /// values of their worlds stay.
        fn data(ctx: Ctx, world: WorldHandle, pos: BlockPos, key: Str) -> Each<DataValue> [read(world, pos)];
        /// Since 1.10. Sets a persistent data value of the block entity at `pos` (no event, no
        /// block update); [`status::NOT_FOUND`] without a block entity.
        fn set_data(ctx: Ctx, world: WorldHandle, pos: BlockPos, key: Str, value: In<DataValue>) [write(world, pos)];
        /// Since 1.10. Removes a persistent data value of the block entity at `pos`; OK when
        /// there is none.
        fn remove_data(ctx: Ctx, world: WorldHandle, pos: BlockPos, key: Str) [write(world, pos)];
        /// Since 1.10. The persistent data keys of the block entity at `pos`.
        fn data_keys(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> Each<Str> [read(world, pos)];
        /// Since 1.10. `entity_nbt` as binary NBT (an uncompressed compound with an empty
        /// name), without formatting text.
        fn entity_nbt_bytes(ctx: Ctx, world: WorldHandle, pos: BlockPos) -> Bytes [read(world, pos)];
        /// Since 1.10. `merge_entity_nbt` from binary NBT (an uncompressed compound with an
        /// empty name).
        fn merge_entity_nbt_bytes(ctx: Ctx, world: WorldHandle, pos: BlockPos, nbt: Bytes) [write(world, pos)];
        /// Since 1.12. Commit state and block entity together before physics. False for
        /// a type or identity mismatch. A later physics change does not undo success.
        fn update_state(ctx: Ctx, world: WorldHandle, pos: BlockPos, spec: In<BlockUpdate>) -> Bool [write(world, pos)];
        /// Since 1.14. The outline (selection) boxes of a state at `pos` without an entity
        /// (`getShape`, Bukkit's `Block.getBoundingBox`), relative to the block's corner: the
        /// random offset of flowers and other offset outlines at `pos` included.
        fn state_outline(plugin: PluginId, state: BlockState, pos: BlockPos) -> Each<Aabb> [global];
    }
}

unit!(Blocks);
