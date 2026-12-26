//! A world's side of the server's part of the joint input phase (`server/joint_input.rs`):
//! the steps of a player's input before and after its plugin event, on the world the player
//! is in at that moment.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use hybrid_abi::events::event;
use hybrid_game::player::input_class::{self, InputClass, class_of};
use hybrid_protocol::text::Component;

use super::ServerWorld;
use crate::global::Global;
use crate::players::{JointInput, Leave, Leaving};

impl ServerWorld {
    /// The next input the world queued for the server's part of the joint input phase.
    pub(crate) fn take_joint(&mut self) -> Option<JointInput> {
        self.players.take_joint()
    }

    /// Whether the player `uuid` is in this world.
    pub(crate) fn holds_player(&self, uuid: u128) -> bool {
        self.level.entities.player_by_uuid(uuid).is_some()
    }

    /// The connection of the player `uuid`.
    pub(crate) fn player_sink(
        &self,
        uuid: u128,
    ) -> Option<Arc<dyn hybrid_game::player::PacketSink>> {
        let id = self.level.entities.player_by_uuid(uuid)?;
        let player = self.level.entities.player(id)?;
        Some(Arc::clone(&player.connection.sink))
    }

    /// The next chat request of the player `uuid` ([`crate::chat::next_joint_request`]).
    pub(crate) fn joint_request(
        &mut self,
        global: &Global,
        uuid: u128,
    ) -> Option<crate::chat::JointRequest> {
        let id = self.level.entities.player_by_uuid(uuid)?;
        let frame = Arc::clone(&self.frame);
        crate::chat::next_joint_request(&mut self.level, global, &frame, (id, self.id))
    }

    /// A chat message of the player `uuid` was delivered: its spam limit.
    pub(crate) fn chat_spam(&mut self, global: &Global, uuid: u128) -> Option<Component> {
        let id = self.level.entities.player_by_uuid(uuid)?;
        crate::chat::chat_spam(&mut self.level, global, id, uuid)
    }

    /// A command after its event, run by its player here.
    pub(crate) fn finish_command(
        &mut self,
        global: &Global,
        ready: hybrid_command_exec::ReadyCommand,
        decision: hybrid_plugin_host::TextDecision,
    ) -> Option<Component> {
        let id = self.level.entities.player_by_uuid(ready.uuid)?;
        let frame = Arc::clone(&self.frame);
        hybrid_command_exec::finish_player_command(
            &mut self.level,
            &global.parts(),
            &*frame,
            id,
            self.id,
            ready,
            decision,
        )
    }

    /// The player `uuid` leaves: up to its quit event.
    pub(crate) fn leave_start(
        &mut self,
        global: &Global,
        uuid: u128,
        how: Leave,
    ) -> Option<Leaving> {
        let id = self.level.entities.player_by_uuid(uuid)?;
        self.players.leave_start(&mut self.level, global, id, how)
    }

    /// The player leaves after its quit event: saved and removed here.
    pub(crate) fn leave_end(
        &mut self,
        global: &Global,
        leaving: Leaving,
        message: Option<Component>,
    ) {
        let Some(id) = self.level.entities.player_by_uuid(leaving.uuid) else {
            return;
        };
        let frame = Arc::clone(&self.frame);
        self.players
            .leave_end(&mut self.level, global, &frame, id, leaving, message);
    }
}

/// Decides, once per tick before the worlds tick, how many worlds handle their players' input in
/// the joint input phase (`server/input.rs`): all up to the last one where a packet waits that
/// can fire an event plugins listen to, or a player leaves whose quit they hear. So the worlds'
/// input keeps its order, and the worlds after it handle theirs (moves nobody listens to) in
/// parallel as they tick. Every world does while input waits that an earlier tick left for this
/// phase ([`wait_for_joint_input`]).
pub(crate) fn decide_shared_input(global: &Global) -> usize {
    let plugins = &global.plugin.plugins;
    let classes = listened_classes(|kind| plugins.wants(kind), || plugins.wanted_kinds());
    global.plugin.joint_input.store(
        classes & !(input_class::CHAT | input_class::PAYLOAD),
        Ordering::Release,
    );
    let waiting = &global.plugin.input_waiting;
    if (waiting.load(Ordering::Acquire) && waiting.swap(false, Ordering::AcqRel))
        || classes & input_class::ALWAYS != 0
    {
        return global.world.dimensions.len();
    }
    let leaves = plugins.wants(event::PLAYER_LEAVE) || classes & input_class::ACT != 0;
    if classes == 0 && !leaves {
        return 0;
    }
    let last = global.roster.players.last_world(|p| {
        (leaves && (p.sink.is_closed() || p.sink.reconfigure_requested() || p.inbound.ended()))
            || (classes != 0 && p.inbound.any(|packet| class_of(packet) & classes != 0))
    });
    last.map_or(0, |world| world.index() + 1)
}

/// The next tick has the joint input phase in every world: input waits for it.
pub(crate) fn wait_for_joint_input(global: &Global) {
    global.plugin.input_waiting.store(true, Ordering::Release);
}

/// A tick without input (held, or a plugin reload began): no joint input phase this tick. A
/// waiting chat, command or plugin message keeps waiting for the next tick with input.
pub(crate) fn clear_shared_input(global: &Global) {
    global.plugin.joint_input.store(0, Ordering::Release);
}

/// The packets that only the joint input phase handles this tick. Not chat messages, commands
/// and plugin messages, which wait by themselves.
pub(crate) fn joint_classes(global: &Global) -> InputClass {
    global.plugin.joint_input.load(Ordering::Acquire)
}

/// The packets that can fire an event plugins listen to. `kinds` gives the event kinds with
/// listeners.
fn listened_classes<I: Iterator<Item = u32>>(
    wants: impl Fn(u32) -> bool,
    kinds: impl FnOnce() -> I,
) -> InputClass {
    let mut classes = 0;
    if wants(event::PLAYER_CHAT) || wants(event::PLAYER_COMMAND) {
        classes |= input_class::CHAT;
    }
    if wants(event::PLAYER_PLUGIN_MESSAGE) {
        classes |= input_class::PAYLOAD;
    }
    if INPUT_EVENTS.into_iter().any(wants) {
        classes |= kinds().fold(0, |all, kind| all | sources(kind));
    }
    classes
}

/// While plugins listen to one of these, the events of the players' input run in the joint
/// input phase.
const INPUT_EVENTS: [u32; 13] = [
    event::PLAYER_JOIN,
    event::PLAYER_LEAVE,
    event::PLAYER_INTERACT,
    event::PLAYER_INTERACT_ENTITY,
    event::PLAYER_ATTACK_ENTITY,
    event::BLOCK_BREAK,
    event::PLAYER_TOGGLE_SNEAK,
    event::PLAYER_TOGGLE_SPRINT,
    event::PLAYER_TOGGLE_FLIGHT,
    event::PLAYER_ITEM_HELD,
    event::PLAYER_SWAP_HANDS,
    event::PLAYER_DROP_ITEM,
    event::ENTITY_DAMAGE,
];

/// The packets whose handling can fire the event `kind`. An event that is not listed counts as
/// one that any input fires, so its listeners always get the joint input phase: list one only
/// where the handlers of all other packets cannot fire it, else add it to the test's `ANY_INPUT`.
fn sources(kind: u32) -> InputClass {
    match kind {
        // Not fired by the handling of a packet: joins and quits wait for the phase
        // themselves, like chat messages, commands and plugin messages.
        event::PLAYER_JOIN
        | event::PLAYER_LEAVE
        | event::PLAYER_PRE_LOGIN
        | event::PLAYER_LOGIN
        | event::PLAYER_CONFIGURE
        | event::PLAYER_CONNECTION_CLOSE
        | event::PLAYER_SPAWN_LOCATION
        | event::PLAYER_CHAT
        | event::PLAYER_COMMAND
        | event::PLAYER_PLUGIN_MESSAGE
        | event::SERVER_COMMAND
        | event::SERVER_LIST_PING
        | event::TICK_START
        | event::TICK_END
        | event::WORLD_INIT
        | event::WORLD_LOAD
        | event::WORLD_UNLOAD
        | event::PLUGIN_ENABLE
        | event::PLUGIN_DISABLE
        | event::RESOURCES_RELOADED
        // Of the global owner, between the worlds' ticks.
        | event::PERMISSIONS_CHANGED => 0,
        // Only a plugin's code fires a plugin event. Where that runs in the players' input, it
        // is a handler of another event, which counts here itself.
        event::FIRST_CUSTOM.. => 0,
        event::PLAYER_TOGGLE_SNEAK | event::PLAYER_INPUT => input_class::KEYS,
        event::PLAYER_TOGGLE_SPRINT => input_class::SPRINT,
        event::PLAYER_TOGGLE_FLIGHT => input_class::FLY,
        event::PLAYER_ITEM_HELD => input_class::SLOT,
        event::PLAYER_CLIENT_OPTIONS
        | event::PLAYER_LOCALE_CHANGE
        | event::PLAYER_RESOURCE_PACK
        | event::PLAYER_CUSTOM_CLICK
        | event::COOKIE_RESPONSE => input_class::CLIENT,
        // Damage without an attack (falls, explosions) counts as the world's own.
        event::ENTITY_DAMAGE | event::PLAYER_ATTACK_ENTITY | event::PLAYER_INTERACT_ENTITY => {
            input_class::ATTACK
        }
        _ if acted(kind) => input_class::ACT,
        _ => input_class::ANY,
    }
}

/// Whether the event `kind` comes of what a player does ([`input_class::ACT`]), or of the world's
/// own tick, but never of the handling of a move, a key, sprinting, flying or another slot.
fn acted(kind: u32) -> bool {
    matches!(
        kind,
        event::PLAYER_INTERACT
            | event::PLAYER_ARM_SWING
            | event::PLAYER_BUCKET
            | event::PLAYER_BED_ENTER
            | event::PLAYER_BED_LEAVE
            | event::PLAYER_CHANGE_WORLD
            | event::PLAYER_DEATH
            | event::PLAYER_DROP_ITEM
            | event::PLAYER_EDIT_BOOK
            | event::PLAYER_EGG_THROW
            | event::PLAYER_EXP_CHANGE
            | event::PLAYER_LEVEL_CHANGE
            | event::PLAYER_FISH
            | event::PLAYER_FOOD_LEVEL_CHANGE
            | event::PLAYER_GAME_MODE_CHANGE
            | event::PLAYER_HARVEST_BLOCK
            | event::PLAYER_ITEM_CONSUME
            | event::PLAYER_ITEM_MEND
            | event::PLAYER_KICK
            | event::PLAYER_LAUNCH_PROJECTILE
            | event::PLAYER_PICKUP_ARROW
            | event::PLAYER_PICK_BLOCK
            | event::PLAYER_PICK_ENTITY
            | event::PLAYER_RESPAWN
            | event::PLAYER_RESPAWN_LOCATION
            | event::PLAYER_SHEAR_BLOCK
            | event::PLAYER_SPAWN_CHANGE
            | event::PLAYER_SWAP_HANDS
            | event::PLAYER_TELEPORT
            | event::PLAYER_TRADE
            | event::TAB_COMPLETE
            | event::BLOCK_BREAK
            | event::BLOCK_BURN
            | event::BLOCK_CAN_BUILD
            | event::BLOCK_DAMAGE
            | event::BLOCK_DAMAGE_ABORT
            | event::BLOCK_DISPENSE
            | event::BLOCK_DROP
            | event::BLOCK_FADE
            | event::BLOCK_FERTILIZE
            | event::BLOCK_FLUID_FLOW
            | event::BLOCK_FORM
            | event::BLOCK_GROW
            | event::BLOCK_IGNITE
            | event::BLOCK_PHYSICS
            | event::BLOCK_PISTON
            | event::BLOCK_PLACE
            | event::BLOCK_REDSTONE
            | event::BLOCK_SPREAD
            | event::CAULDRON_LEVEL_CHANGE
            | event::LEAVES_DECAY
            | event::SPONGE_ABSORB
            | event::STRUCTURE_GROW
            | event::TNT_PRIME
            | event::CHUNK_LOAD
            | event::CHUNK_UNLOAD
            | event::WEATHER_CHANGE
            | event::LIGHTNING_STRIKE
            | event::PORTAL_CREATE
            | event::ENTITY_BLOCK_FORM
            | event::ENTITY_BREED
            | event::ENTITY_CHANGE_BLOCK
            | event::ENTITY_COMBUST
            | event::ENTITY_DEATH
            | event::ENTITY_DROPS
            | event::ENTITY_DYING
            | event::ENTITY_EXPLODE
            | event::ENTITY_PICKUP_ITEM
            | event::ENTITY_PORTAL
            | event::ENTITY_POTION_EFFECT
            | event::ENTITY_REGAIN_HEALTH
            | event::ENTITY_RESURRECT
            | event::ENTITY_SHOOT_BOW
            | event::ENTITY_SPAWN
            | event::ENTITY_TAME
            | event::ENTITY_TARGET
            | event::ENTITY_WORLD_CHANGE
            | event::PROJECTILE_HIT
            | event::PROJECTILE_LAUNCH
            | event::POTION_SPLASH
            | event::ITEM_BREAK
            | event::ITEM_DAMAGE
            | event::ITEM_DESPAWN
            | event::VEHICLE_CREATE
            | event::VEHICLE_DAMAGE
            | event::VEHICLE_DESTROY
            | event::VEHICLE_ENTER
            | event::ANVIL_PREPARE
            | event::CRAFT_ITEM
            | event::CRAFT_PREPARE
            | event::ENCHANT_ITEM
            | event::ENCHANT_PREPARE
            | event::PREPARE_RESULT
            | event::FURNACE_BURN
            | event::FURNACE_EXTRACT
            | event::FURNACE_SMELT
            | event::INVENTORY_CLICK
            | event::INVENTORY_CLOSE
            | event::INVENTORY_CREATIVE
            | event::INVENTORY_DRAG
            | event::INVENTORY_MOVE_ITEM
            | event::INVENTORY_OPEN
            | event::INVENTORY_PICKUP_ITEM
            | event::MENU_SELECT
            | event::MENU_LOCK
            | event::SIGN_CHANGE
            | event::PLAYER_RECIPE_BOOK_CLICK
            | event::PLAYER_RECIPE_BOOK_SETTINGS
            | event::ANVIL_DAMAGE
            | event::BEACON_EFFECT
            | event::BUNDLE_SELECT
            | event::LECTERN_INSERT
            | event::LECTERN_PAGE
            | event::LECTERN_TAKE
            | event::TRADE_SELECT
            | event::BREW
            | event::BREWING_FUEL
            | event::BREWING_START
            | event::CAMPFIRE_COOK
            | event::CAMPFIRE_START
            | event::CRAFTER_CRAFT
            | event::FURNACE_START_SMELT
            | event::BORDER_CENTER_CHANGE
            | event::BORDER_SIZE_CHANGE
            | event::BORDER_SIZE_FINISH
            | event::DIFFICULTY_CHANGE
            | event::GAME_RULE_CHANGE
            | event::SPAWN_CHANGE
            | event::TIME_SKIP
            | event::CHUNKS_SAVED
            | event::WORLD_SAVE
            | event::WORLD_OVERLOAD
            | event::WORLD_PREGEN_START
            | event::WORLD_PREGEN_FINISH
            | event::SERVER_BACKUP_START
            | event::SERVER_BACKUP_FINISH
            | event::SERVER_RESTART_SCHEDULE
            | event::SERVER_RESTART_CANCEL
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The events that count as fired by any input: a step, the end of a client tick or the
    /// input of a player without a packet can fire them (moves, statistics, what the inventory
    /// check notices, chunks a step loads or unloads), or nobody has shown yet that none can.
    /// While a plugin listens to one, all players' input runs on one thread.
    const ANY_INPUT: &[u32] = &[
        event::PLAYERS_MOVED,
        event::PLAYER_MOVE,
        event::PLAYER_STATISTIC,
        event::PLAYER_ADVANCEMENT_DONE,
        event::PLAYER_ADVANCEMENT_CRITERION_REVOKE,
        event::PLAYER_ADVANCEMENT_REVOKE,
        event::PLAYER_TRACK_ENTITY,
        event::PLAYER_UNTRACK_ENTITY,
        event::BLOCK_COMMAND,
        event::PLAYER_ADVANCEMENT_CRITERION,
        event::PLAYER_CLIENT_LOADED,
        event::PLAYER_USE_UNKNOWN_ENTITY,
        event::UNKNOWN_COMMAND,
        event::VOICE_CONNECTED,
        event::VOICE_DISCONNECTED,
        event::VOICE_SPEAK,
        event::ENTITY_TRANSFORM,
        event::SHEEP_DYE_WOOL,
        event::ENTITY_DROP_ITEM,
        event::ENTITY_ATTRIBUTE_CHANGE,
        event::ENTITY_PORTAL_ENTER,
        event::ENTITY_PORTAL_READY,
        event::ENTITY_PORTAL_EXIT,
        event::EQUIPMENT_CHANGE,
        event::ENTITY_EXHAUSTION,
        event::ENTITY_TOGGLE,
        event::ENTITY_MERGE,
        event::PRE_CREATURE_SPAWN,
        event::GAMEPLAY_ACTION,
        event::ENTITY_AIR_CHANGE,
        event::CLIENT_TICK_END,
        event::ENTITY_MOVE,
        event::PLAYER_CHUNK_SEND,
        event::ENTITY_COLLIDE,
        event::ENTITY_EFFECT_TICK,
        event::ENTITY_JUMP,
        event::ENTITY_PATHFIND,
        event::ENDERMAN_ATTACK_PLAYER,
        event::ENTITY_INSIDE_BLOCK,
        event::SLIME_PATHFIND,
        event::PLAYER_NATURAL_SPAWN,
        event::ENTITY_LOAD_CROSSBOW,
        event::AREA_EFFECT_CLOUD_APPLY,
        event::VEHICLE_EXIT,
        event::VEHICLE_MOVE,
        event::VEHICLE_UPDATE,
        event::VEHICLE_BLOCK_COLLISION,
        event::VEHICLE_ENTITY_COLLISION,
        event::BLOCK_RECEIVE_GAME_EVENT,
        event::NOTE_PLAY,
        event::BELL_RING,
        event::BELL_RESONATE,
        event::MOISTURE_CHANGE,
        event::FLUID_LEVEL_CHANGE,
        event::BLOCK_DISPENSE_ARMOR,
        event::BLOCK_SHEAR_ENTITY,
        event::BLOCK_DISPENSE_LOOT,
        event::SCULK_BLOOM,
        event::VAULT_DISPLAY_ITEM,
        event::VAULT_CHANGE_STATE,
        event::BEACON_ACTIVATE,
        event::BEACON_DEACTIVATE,
        event::BEACON_APPLY_EFFECT,
        event::BLOCK_BREAK_BLOCK,
        event::BLOCK_BREAK_PROGRESS,
        event::BLOCK_FAILED_DISPENSE,
        event::BLOCK_PRE_DISPENSE,
        event::DRAGON_EGG_FORM,
        event::TARGET_HIT,
        event::BLOCK_DESTROY,
        event::COMPOST_ITEM,
        event::BLOCK_PHYSICS_BATCH,
        event::HOPPER_SEARCH,
        event::VILLAGER_ACQUIRE_TRADE,
        event::VILLAGER_REPLENISH_TRADE,
        event::INVENTORY_SLOT_CHANGE,
        event::ARMOR_CHANGE,
        event::RECIPE_DISCOVER,
        event::TRADE_RESULT_UPDATE,
        event::GENERIC_GAME_EVENT,
        event::LOOT_GENERATE,
        event::STRUCTURE_GENERATE,
        event::STRUCTURES_LOCATE,
        event::RAID_TRIGGER,
        event::RAID_SPAWN_WAVE,
        event::RAID_FINISH,
        event::RAID_STOP,
        event::BEDROCK_FORM_RESPONSE,
        event::SERVER_MAINTENANCE,
        event::PLAYER_ITEM_FRAME_CHANGE,
        event::ENTITIES_LOAD,
        event::ENTITIES_UNLOAD,
    ];

    /// Every event has its place on purpose: a new kind fails here until it is in `sources` or,
    /// where any input may fire it, in `ANY_INPUT`.
    #[test]
    fn every_event_kind_is_placed() {
        let kinds = hybrid_abi::meta::EVENT_RECORDS.iter().map(|r| r.kind);
        let any: Vec<u32> = kinds.filter(|&k| sources(k) == input_class::ANY).collect();
        let new: Vec<_> = any.iter().filter(|k| !ANY_INPUT.contains(k)).collect();
        assert!(new.is_empty(), "events without a place: {new:#x?}");
        let placed: Vec<_> = ANY_INPUT.iter().filter(|k| !any.contains(k)).collect();
        assert!(placed.is_empty(), "events with two places: {placed:#x?}");
    }

    /// What handling a step fires itself never counts as harmless.
    #[test]
    fn events_of_a_step_keep_the_joint_phase() {
        for kind in [
            event::PLAYER_MOVE,
            event::PLAYERS_MOVED,
            event::CLIENT_TICK_END,
            event::GAMEPLAY_ACTION,
            event::INVENTORY_SLOT_CHANGE,
            event::ENTITIES_UNLOAD,
        ] {
            let heard = [event::PLAYER_JOIN, kind];
            let classes = listened_classes(|k| heard.contains(&k), || heard.into_iter());
            assert_ne!(classes & input_class::MOVE, 0, "{kind:#x}");
        }
    }
}
