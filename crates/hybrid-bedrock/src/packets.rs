//! Bedrock packet ids and the encoders and decoders the frontend needs, for every supported
//! protocol ([`crate::version`]: functions taking a [`Version`] differ between releases). Field
//! layouts follow the protocol as documented by the gophertunnel project (MIT); the code is
//! written for Hybrid.

use crate::io::{self, Reader, Result};
use crate::version::Version;

mod auth_input;
mod inventory;
mod world;
pub use auth_input::*;
pub use inventory::*;
pub use world::*;

pub mod id {
    pub const LOGIN: u32 = 1;
    pub const PLAY_STATUS: u32 = 2;
    pub const SERVER_TO_CLIENT_HANDSHAKE: u32 = 3;
    pub const CLIENT_TO_SERVER_HANDSHAKE: u32 = 4;
    pub const DISCONNECT: u32 = 5;
    pub const PACKET_VIOLATION_WARNING: u32 = 156;
    pub const RESOURCE_PACKS_INFO: u32 = 6;
    pub const RESOURCE_PACK_STACK: u32 = 7;
    pub const RESOURCE_PACK_CLIENT_RESPONSE: u32 = 8;
    pub const TEXT: u32 = 9;
    pub const START_GAME: u32 = 11;
    pub const ADD_PLAYER: u32 = 12;
    pub const ADD_ACTOR: u32 = 13;
    pub const REMOVE_ACTOR: u32 = 14;
    pub const MOVE_ACTOR_ABSOLUTE: u32 = 18;
    pub const MOVE_PLAYER: u32 = 19;
    pub const UPDATE_BLOCK: u32 = 21;
    pub const UPDATE_ATTRIBUTES: u32 = 29;
    pub const SET_ACTOR_DATA: u32 = 39;
    pub const SET_ACTOR_MOTION: u32 = 40;
    pub const SET_ACTOR_LINK: u32 = 41;
    pub const ANIMATE: u32 = 44;
    pub const LEVEL_CHUNK: u32 = 58;
    pub const SET_COMMANDS_ENABLED: u32 = 59;
    pub const UPDATE_SOFT_ENUM: u32 = 114;
    pub const SET_PLAYER_GAME_TYPE: u32 = 62;
    pub const PLAYER_LIST: u32 = 63;
    pub const REQUEST_CHUNK_RADIUS: u32 = 69;
    pub const CHUNK_RADIUS_UPDATED: u32 = 70;
    pub const GAME_RULES_CHANGED: u32 = 72;
    pub const AVAILABLE_COMMANDS: u32 = 76;
    pub const COMMAND_REQUEST: u32 = 77;
    pub const SET_LOCAL_PLAYER_AS_INITIALIZED: u32 = 113;
    pub const AVAILABLE_ACTOR_IDENTIFIERS: u32 = 119;
    pub const NETWORK_CHUNK_PUBLISHER_UPDATE: u32 = 121;
    pub const BIOME_DEFINITION_LIST: u32 = 122;
    pub const NETWORK_SETTINGS: u32 = 143;
    pub const PLAYER_AUTH_INPUT: u32 = 144;
    pub const CREATIVE_CONTENT: u32 = 145;
    pub const ITEM_REGISTRY: u32 = 162;
    pub const SYNC_ACTOR_PROPERTY: u32 = 165;
    pub const JIGSAW_STRUCTURE_DATA: u32 = 313;
    pub const VOXEL_SHAPES: u32 = 337;
    pub const UPDATE_ABILITIES: u32 = 187;
    pub const REQUEST_NETWORK_SETTINGS: u32 = 193;
    pub const SET_TIME: u32 = 10;
    pub const ADD_ITEM_ACTOR: u32 = 15;
    pub const TAKE_ITEM_ACTOR: u32 = 17;
    pub const LEVEL_EVENT: u32 = 25;
    pub const ACTOR_EVENT: u32 = 27;
    pub const MOB_EFFECT: u32 = 28;
    pub const INVENTORY_TRANSACTION: u32 = 30;
    pub const MOB_EQUIPMENT: u32 = 31;
    pub const MOB_ARMOUR_EQUIPMENT: u32 = 32;
    pub const INTERACT: u32 = 33;
    pub const BLOCK_PICK_REQUEST: u32 = 34;
    pub const PLAYER_ACTION: u32 = 36;
    pub const SET_SPAWN_POSITION: u32 = 43;
    pub const RESPAWN: u32 = 45;
    pub const CONTAINER_OPEN: u32 = 46;
    pub const CONTAINER_CLOSE: u32 = 47;
    pub const PLAYER_HOTBAR: u32 = 48;
    pub const INVENTORY_CONTENT: u32 = 49;
    pub const INVENTORY_SLOT: u32 = 50;
    pub const SET_DIFFICULTY: u32 = 60;
    pub const CHANGE_DIMENSION: u32 = 61;
    pub const BOSS_EVENT: u32 = 74;
    pub const PLAY_SOUND: u32 = 86;
    pub const SET_TITLE: u32 = 88;
    pub const PLAYER_SKIN: u32 = 93;
    pub const MODAL_FORM_REQUEST: u32 = 100;
    pub const MODAL_FORM_RESPONSE: u32 = 101;
    pub const SPAWN_PARTICLE_EFFECT: u32 = 118;
    pub const ITEM_STACK_REQUEST: u32 = 147;
    pub const ITEM_STACK_RESPONSE: u32 = 148;
    pub const DEATH_INFO: u32 = 189;
    pub const LEVEL_SOUND_EVENT: u32 = 123;
    pub const CLIENTBOUND_MAP_ITEM_DATA: u32 = 67;
    pub const MAP_INFO_REQUEST: u32 = 68;
    pub const BOOK_EDIT: u32 = 97;
    pub const PLAYER_START_ITEM_COOLDOWN: u32 = 176;
    pub const ADD_PAINTING: u32 = 22;
    pub const BLOCK_EVENT: u32 = 26;
    pub const CONTAINER_SET_DATA: u32 = 51;
    pub const CRAFTING_DATA: u32 = 52;
    pub const BLOCK_ACTOR_DATA: u32 = 56;
    pub const REMOVE_OBJECTIVE: u32 = 106;
    pub const SET_DISPLAY_OBJECTIVE: u32 = 107;
    pub const SET_SCORE: u32 = 108;
    pub const OPEN_SIGN: u32 = 303;
    pub const PLAYER_ENCHANT_OPTIONS: u32 = 146;
    pub const LECTERN_UPDATE: u32 = 125;
    pub const PLAYER_TOGGLE_CRAFTER_SLOT_REQUEST: u32 = 306;
    pub const TRANSFER: u32 = 85;
    pub const STOP_SOUND: u32 = 87;
    pub const TOAST_REQUEST: u32 = 186;
    pub const CLIENTBOUND_CLOSE_FORM: u32 = 310;
    pub const UPDATE_CLIENT_INPUT_LOCKS: u32 = 196;
    pub const CAMERA_PRESETS: u32 = 198;
    pub const CAMERA_INSTRUCTION: u32 = 300;
    pub const SHOW_CREDITS: u32 = 75;
    pub const MOVEMENT_EFFECT: u32 = 318;
    pub const CONTAINER_REGISTRY_CLEANUP: u32 = 317;
    pub const LOCATOR_BAR: u32 = 341;
    pub const POSITION_TRACKING_DB_BROADCAST: u32 = 153;
    pub const POSITION_TRACKING_DB_REQUEST: u32 = 154;
}

/// Inventory window ids.
pub mod window {
    pub const INVENTORY: u32 = 0;
    pub const OFFHAND: u32 = 119;
    pub const ARMOUR: u32 = 120;
    pub const UI: u32 = 124;
}

/// `FullContainerName` container ids used in item stack requests and responses.
pub mod container {
    pub const ARMOUR: u8 = 6;
    pub const COMBINED_INVENTORY: u8 = 12;
    pub const CRAFTING_INPUT: u8 = 13;
    pub const HOTBAR: u8 = 28;
    pub const INVENTORY: u8 = 29;
    pub const OFFHAND: u8 = 34;
    pub const LEVEL_ENTITY: u8 = 7;
    pub const BREWING_INPUT: u8 = 9;
    pub const BREWING_RESULT: u8 = 10;
    pub const BREWING_FUEL: u8 = 11;
    pub const FURNACE_FUEL: u8 = 24;
    pub const FURNACE_INGREDIENT: u8 = 25;
    pub const FURNACE_RESULT: u8 = 26;
    pub const SHULKER_BOX: u8 = 30;
    pub const BLAST_FURNACE_INGREDIENT: u8 = 45;
    pub const SMOKER_INGREDIENT: u8 = 46;
    pub const BARREL: u8 = 58;
    pub const CURSOR: u8 = 59;
    pub const CREATED_OUTPUT: u8 = 60;
    pub const ANVIL_INPUT: u8 = 0;
    pub const ANVIL_MATERIAL: u8 = 1;
    pub const SMITHING_INPUT: u8 = 3;
    pub const SMITHING_MATERIAL: u8 = 4;
    pub const ENCHANTING_INPUT: u8 = 22;
    pub const ENCHANTING_MATERIAL: u8 = 23;
    pub const GRINDSTONE_INPUT: u8 = 50;
    pub const GRINDSTONE_ADDITIONAL: u8 = 51;
    pub const STONECUTTER_INPUT: u8 = 53;
    pub const CARTOGRAPHY_INPUT: u8 = 55;
    pub const CARTOGRAPHY_ADDITIONAL: u8 = 56;
    pub const SMITHING_TEMPLATE: u8 = 61;
    pub const CRAFTER: u8 = 62;
    /// A dynamic container (the contents of a bundle), named by its dynamic id.
    pub const DYNAMIC: u8 = 63;
    pub const BEACON_PAYMENT: u8 = 8;
    pub const HORSE_EQUIP: u8 = 27;
    pub const LOOM_INPUT: u8 = 41;
    pub const LOOM_DYE: u8 = 42;
    pub const LOOM_MATERIAL: u8 = 43;
}

/// `ContainerType` of `container_open`.
pub mod container_type {
    pub const CONTAINER: i8 = 0;
    pub const WORKBENCH: i8 = 1;
    pub const FURNACE: i8 = 2;
    pub const BREWING_STAND: i8 = 4;
    pub const DISPENSER: i8 = 6;
    pub const HOPPER: i8 = 8;
    pub const CART_CHEST: i8 = 10;
    pub const CART_HOPPER: i8 = 11;
    pub const BLAST_FURNACE: i8 = 27;
    pub const SMOKER: i8 = 28;
    pub const CHEST_BOAT: i8 = 34;
    pub const ENCHANTMENT: i8 = 3;
    pub const ANVIL: i8 = 5;
    pub const GRINDSTONE: i8 = 26;
    pub const STONECUTTER: i8 = 29;
    pub const CARTOGRAPHY: i8 = 30;
    pub const SMITHING_TABLE: i8 = 33;
    pub const CRAFTER: i8 = 36;
    pub const HORSE: i8 = 12;
    pub const BEACON: i8 = 13;
    pub const LOOM: i8 = 24;
    pub const LECTERN: i8 = 25;
}

/// `player_action` / block action types used here.
pub mod action {
    pub const START_BREAK: i32 = 0;
    pub const ABORT_BREAK: i32 = 1;
    pub const STOP_SLEEPING: i32 = 6;
    pub const RESPAWN: i32 = 7;
    pub const DIMENSION_CHANGE_DONE: i32 = 14;
    pub const CRACK_BREAK: i32 = 18;
    pub const PREDICT_DESTROY_BLOCK: i32 = 26;
    pub const CONTINUE_DESTROY_BLOCK: i32 = 27;
}

/// `level_event` ids used here.
pub mod level_event {
    pub const PARTICLES_DESTROY_BLOCK: i32 = 2001;
    pub const START_RAIN: i32 = 3001;
    pub const START_THUNDER: i32 = 3002;
    pub const STOP_RAIN: i32 = 3003;
    pub const STOP_THUNDER: i32 = 3004;
    pub const START_BLOCK_CRACKING: i32 = 3600;
    pub const STOP_BLOCK_CRACKING: i32 = 3601;
    pub const UPDATE_BLOCK_CRACKING: i32 = 3602;
    pub const PARTICLES_TELEPORT: i32 = 2013;
}

/// `actor_event` ids used here.
pub mod actor_event {
    pub const HURT: u8 = 2;
    pub const DEATH: u8 = 3;
    pub const TAME_FAILED: u8 = 6;
    pub const TAME_SUCCEEDED: u8 = 7;
    pub const SHAKE_WETNESS: u8 = 8;
    pub const EAT_GRASS: u8 = 10;
    pub const FLOWER_OFFER: u8 = 19;
    pub const FLOWER_WITHDRAW: u8 = 20;
    pub const LOVE_PARTICLES: u8 = 21;
    pub const VILLAGER_ANGRY: u8 = 22;
    pub const VILLAGER_HAPPY: u8 = 23;
    pub const WITCH_HAT_MAGIC: u8 = 24;
    pub const FIREWORK_EXPLODE: u8 = 25;
    pub const GUARDIAN_ATTACK: u8 = 28;
    /// Data: the fuse in ticks.
    pub const PRIME_TNT_MINECART: u8 = 31;
    pub const DRAGON_START_DEATH_ANIM: u8 = 37;
    pub const TALISMAN_ACTIVATE: u8 = 65;
    pub const START_ATTACKING: u8 = 4;
    pub const STOP_ATTACKING: u8 = 5;
    pub const USE_ITEM: u8 = 9;
    pub const ELDER_GUARDIAN_CURSE: u8 = 35;
    /// The crossbow in use is loaded: the client ends its use.
    pub const FINISHED_CHARGING_ITEM: u8 = 74;
    pub const VIBRATION_DETECTED: u8 = 77;
    pub const SHAKE_WETNESS_STOP: u8 = 79;
    pub const KINETIC_DAMAGE_DEALT: u8 = 80;
}

/// `animate` actions.
pub mod animate {
    pub const SWING_ARM: u8 = 1;
    pub const WAKE_UP: u8 = 3;
    pub const CRITICAL_HIT: u8 = 4;
    pub const MAGIC_CRITICAL_HIT: u8 = 5;
}

/// `play_status` values.
pub mod status {
    pub const LOGIN_SUCCESS: i32 = 0;
    pub const FAILED_CLIENT: i32 = 1;
    pub const FAILED_SERVER: i32 = 2;
    pub const PLAYER_SPAWN: i32 = 3;
}

/// `move_player` modes.
pub mod move_mode {
    pub const NORMAL: u8 = 0;
    pub const TELEPORT: u8 = 2;
}

/// Bits of `player_auth_input`'s input flags used here.
pub mod input {
    pub const JUMP_DOWN: u32 = 3;
    pub const JUMPING: u32 = 6;
    pub const SNEAKING: u32 = 8;
    pub const START_SPRINTING: u32 = 25;
    pub const STOP_SPRINTING: u32 = 26;
    pub const START_SNEAKING: u32 = 27;
    pub const STOP_SNEAKING: u32 = 28;
    pub const UP: u32 = 10;
    pub const DOWN: u32 = 11;
    pub const LEFT: u32 = 12;
    pub const RIGHT: u32 = 13;
    pub const UP_LEFT: u32 = 14;
    pub const UP_RIGHT: u32 = 15;
    pub const START_SWIMMING: u32 = 29;
    pub const START_JUMPING: u32 = 31;
    pub const START_GLIDING: u32 = 32;
    pub const STOP_GLIDING: u32 = 33;
    pub const HANDLED_TELEPORT: u32 = 37;
    pub const MISSED_SWING: u32 = 39;
    pub const START_FLYING: u32 = 42;
    pub const STOP_FLYING: u32 = 43;
    pub const CLIENT_PREDICTED_VEHICLE: u32 = 45;
    pub const PADDLING_LEFT: u32 = 46;
    pub const PADDLING_RIGHT: u32 = 47;
    pub const HORIZONTAL_COLLISION: u32 = 49;
    pub const VERTICAL_COLLISION: u32 = 50;
    /// Number of flags of this protocol version.
    pub const COUNT: u32 = 66;
}

/// Entity metadata keys and flags used here.
pub mod meta {
    pub const FLAGS: u32 = 0;
    pub const COLOR: u32 = 3;
    /// The pattern colour of a tropical fish.
    pub const COLOR_TWO: u32 = 82;
    pub const NAME: u32 = 4;
    /// The line under a player's name tag (the Java `below_name` objective).
    pub const SCORE: u32 = 84;
    pub const OWNER: u32 = 5;
    pub const PLAYER_FLAGS: u32 = 26;
    pub const BED_POSITION: u32 = 28;
    /// The flags 64 and up (`FLAGS_TWO` bit = flag - 64).
    pub const FLAGS_TWO: u32 = 92;
    pub const FLAG_USING_ITEM: u32 = 4;
    pub const FLAG2_BLOCKING: u32 = 72 - 64;
    pub const FLAG2_SLEEPING: u32 = 76 - 64;
    /// `PLAYER_FLAGS` bit 1: the player sleeps in the bed at `BED_POSITION`.
    pub const PLAYER_FLAG_SLEEP: u8 = 2;
    pub const EFFECT_COLOR: u32 = 8;
    pub const MARK_VARIANT: u32 = 43;
    pub const FLAG_RIDING: u32 = 2;
    pub const FLAG_SADDLED: u32 = 8;
    pub const FLAG_SHEARED: u32 = 31;
    pub const SCALE: u32 = 38;
    pub const WIDTH: u32 = 53;
    pub const HEIGHT: u32 = 54;
    pub const ALWAYS_SHOW_NAME: u32 = 81;
    pub const FLAG_SNEAKING: u32 = 1;
    pub const FLAG_SPRINTING: u32 = 3;
    pub const FLAG_SHOW_NAME: u32 = 14;
    pub const FLAG_ALWAYS_SHOW_NAME: u32 = 15;
    pub const FLAG_BREATHING: u32 = 35;
    pub const FLAG_HAS_COLLISION: u32 = 48;
    pub const FLAG_HAS_GRAVITY: u32 = 49;
    pub const FLAG_ON_FIRE: u32 = 0;
    pub const FLAG_INVISIBLE: u32 = 5;
    pub const FLAG_BABY: u32 = 11;
    pub const FLAG_SWIMMING: u32 = 57;
    pub const FLAG_GLIDING: u32 = 32;
    pub const FLAG_IGNITED: u32 = 10;
    pub const VARIANT: u32 = 2;
    pub const FUSE: u32 = 55;
    pub const LEASH_HOLDER: u32 = 37;
    pub const CONTAINER_TYPE: u32 = 44;
    pub const CONTAINER_SIZE: u32 = 45;
    pub const CONTAINER_STRENGTH_MODIFIER: u32 = 46;
    pub const STRENGTH: u32 = 75;
    pub const STRENGTH_MAX: u32 = 76;
    pub const FLAG_POWERED: u32 = 9;
    pub const FLAG_RESTING: u32 = 23;
    pub const FLAG_SITTING: u32 = 24;
    pub const FLAG_ANGRY: u32 = 25;
    pub const FLAG_INTERESTED: u32 = 26;
    pub const FLAG_ELDER: u32 = 33;
    pub const FLAG_MOVING: u32 = 34;
    /// The base of an end crystal.
    pub const FLAG_SHOW_BOTTOM: u32 = 38;
    pub const FLAG_STANDING: u32 = 39;
    pub const FLAG_CASTING: u32 = 42;
    pub const FLAG_CHARGING: u32 = 43;
    pub const FLAG_PREGNANT: u32 = 59;
    pub const FLAG_TAMED: u32 = 28;
    pub const FLAG_LEASHED: u32 = 30;
    pub const FLAG_CHESTED: u32 = 36;
    pub const FLAG_SHAKING: u32 = 40;
    pub const FLAG_DAMAGE_NEARBY_MOBS: u32 = 56;
    pub const FLAG_CHARGED: u32 = 27;
    pub const FLAG_DANCING: u32 = 51;
    pub const FLAG_LAYING_EGG: u32 = 60;
    pub const FLAG_EATING: u32 = 63;
    /// 64.
    pub const FLAG2_LAYING_DOWN: u32 = 0;
    pub const FLAG2_SNEEZING: u32 = 65 - 64;
    pub const FLAG2_ROLLING: u32 = 67 - 64;
    pub const FLAG2_SCARED: u32 = 68 - 64;
    pub const FLAG2_STUNNED: u32 = 83 - 64;
    pub const FLAG2_ROARING: u32 = 84 - 64;
    pub const FLAG2_DELAYED_ATTACK: u32 = 85 - 64;
    pub const FLAG2_FACING_TARGET_TO_RANGE_ATTACK: u32 = 88 - 64;
    pub const FLAG2_STALKING: u32 = 91 - 64;
    pub const FLAG2_CELEBRATING: u32 = 93 - 64;
    pub const FLAG2_ADMIRING: u32 = 94 - 64;
    pub const FLAG2_CELEBRATING_SPECIAL: u32 = 95 - 64;
    pub const FLAG2_PLAYING_DEAD: u32 = 98 - 64;
    pub const FLAG2_CROAKING: u32 = 101 - 64;
    pub const FLAG2_EAT_MOB: u32 = 102 - 64;
    pub const FLAG2_JUMP_GOAL_JUMP: u32 = 103 - 64;
    pub const FLAG2_EMERGING: u32 = 104 - 64;
    pub const FLAG2_SNIFFING: u32 = 105 - 64;
    pub const FLAG2_DIGGING: u32 = 106 - 64;
    pub const FLAG2_SONIC_BOOM: u32 = 107 - 64;
    pub const FLAG2_HAS_DASH_COOLDOWN: u32 = 108 - 64;
    pub const FLAG2_SEARCHING: u32 = 113 - 64;
    pub const FLAG2_CRAWLING: u32 = 114 - 64;
    /// Goals of the sniffer: a long sniff, standing up, feeling happy.
    pub const FLAG2_TIMER_FLAG_1: u32 = 115 - 64;
    pub const FLAG2_TIMER_FLAG_2: u32 = 116 - 64;
    pub const FLAG2_TIMER_FLAG_3: u32 = 117 - 64;
    /// The runtime id of the entity a mob attacks (0: none).
    pub const TARGET: u32 = 6;
    /// `AbstractHorse`: 0x20 eats grass, 0x80 chews.
    pub const HORSE_FLAGS: u32 = 16;
    pub const WITHER_TARGET_A: u32 = 49;
    pub const WITHER_TARGET_B: u32 = 50;
    pub const WITHER_TARGET_C: u32 = 51;
    pub const SPELL_CASTING_COLOR: u32 = 77;
    /// How far a panda sat or lay down (0-1), now and a tick ago.
    pub const SITTING_AMOUNT: u32 = 89;
    pub const SITTING_AMOUNT_PREVIOUS: u32 = 90;
    pub const LAYING_AMOUNT: u32 = 93;
    pub const LAYING_AMOUNT_PREVIOUS: u32 = 94;
    pub const HEARTBEAT_INTERVAL_TICKS: u32 = 125;
    /// 1 while a ghast shoots; how far a crossbow is drawn (127: loaded).
    pub const CHARGE_AMOUNT: u32 = 22;
    /// The block an enderman carries.
    pub const CARRIED_BLOCK: u32 = 23;
    pub const WITHER_INVULNERABLE_TICKS: u32 = 48;
    /// 0 when the wither is armoured.
    pub const WITHER_AERIAL_ATTACK: u32 = 52;
    pub const SEAT_OFFSET: u32 = 56;
    pub const SHULKER_PEEK: u32 = 64;
    pub const SHULKER_ATTACH_FACE: u32 = 65;
    /// The level badge of a villager, from 0.
    pub const TRADE_TIER: u32 = 101;
    pub const GOAT_HORN_COUNT: u32 = 122;
    pub const SEAT_LOCK_RIDER_ROTATION: u32 = 57;
    pub const FREEZING_EFFECT_STRENGTH: u32 = 120;
}

/// Entity metadata, written in key order (some client features need sorted keys).
#[derive(Debug, Default)]
pub struct Metadata {
    /// Key and start in `data` of each entry, in call order.
    entries: Vec<(u32, usize)>,
    data: Vec<u8>,
    /// Encoded entity properties, sent along with the metadata (empty: none).
    properties: Vec<u8>,
}

impl Metadata {
    fn entry(&mut self, key: u32, kind: u8) {
        self.entries.push((key, self.data.len()));
        io::write_varu32(&mut self.data, key);
        io::write_varu32(&mut self.data, u32::from(kind));
        self.data.push(kind);
    }

    /// An `int64` entry (flags).
    pub fn long(mut self, key: u32, v: i64) -> Self {
        self.entry(key, 7);
        io::write_vari64(&mut self.data, v);
        self
    }

    /// A string entry.
    pub fn string(mut self, key: u32, v: &str) -> Self {
        self.entry(key, 4);
        io::write_str(&mut self.data, v);
        self
    }

    /// A float entry.
    pub fn float(mut self, key: u32, v: f32) -> Self {
        self.entry(key, 3);
        self.data.extend_from_slice(&v.to_le_bytes());
        self
    }

    /// An `int32` entry.
    pub fn int(mut self, key: u32, v: i32) -> Self {
        self.entry(key, 2);
        io::write_vari32(&mut self.data, v);
        self
    }

    /// An `int16` entry.
    pub fn short(mut self, key: u32, v: i16) -> Self {
        self.entry(key, 1);
        self.data.extend_from_slice(&v.to_le_bytes());
        self
    }

    /// A block position entry.
    pub fn block_pos(mut self, key: u32, v: [i32; 3]) -> Self {
        self.entry(key, 6);
        io::write_block_pos(&mut self.data, v);
        self
    }

    /// A `vec3` entry.
    pub fn vec3(mut self, key: u32, v: [f32; 3]) -> Self {
        self.entry(key, 8);
        io::write_vec3(&mut self.data, v);
        self
    }

    /// A byte entry.
    pub fn byte(mut self, key: u32, v: u8) -> Self {
        self.entry(key, 0);
        self.data.push(v);
        self
    }

    /// The entity properties of a mob.
    pub fn properties(
        mut self,
        mob: &crate::properties::Mob,
        values: &crate::properties::Values,
    ) -> Self {
        self.properties.clear();
        mob.write(values, &mut self.properties);
        self
    }

    /// Writes the entity properties, which follow the entries in the packets of actors.
    pub fn write_properties(&self, out: &mut Vec<u8>) {
        if self.properties.is_empty() {
            out.extend_from_slice(&[0, 0]);
        } else {
            out.extend_from_slice(&self.properties);
        }
    }

    /// Writes the entries.
    pub fn write(&self, out: &mut Vec<u8>) {
        io::write_len(out, self.entries.len());
        let mut order: Vec<(u32, usize, usize)> = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, &(key, start))| {
                let end = self
                    .entries
                    .get(i.saturating_add(1))
                    .map_or(self.data.len(), |e| e.1);
                (key, start, end)
            })
            .collect();
        order.sort_by_key(|e| e.0);
        for (_, start, end) in order {
            out.extend_from_slice(self.data.get(start..end).unwrap_or_default());
        }
    }
}

/// The flags word of an entity.
pub fn entity_flags(sneaking: bool, sprinting: bool) -> i64 {
    let mut flags = 0i64;
    for bit in [
        meta::FLAG_SHOW_NAME,
        meta::FLAG_ALWAYS_SHOW_NAME,
        meta::FLAG_BREATHING,
        meta::FLAG_HAS_COLLISION,
        meta::FLAG_HAS_GRAVITY,
    ] {
        flags |= 1i64.wrapping_shl(bit);
    }
    if sneaking {
        flags |= 1i64.wrapping_shl(meta::FLAG_SNEAKING);
    }
    if sprinting {
        flags |= 1i64.wrapping_shl(meta::FLAG_SPRINTING);
    }
    flags
}

/// `network_settings`: deflate above `threshold` bytes.
pub fn network_settings(threshold: u16, v: &Version) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&threshold.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.push(0);
    out.push(0);
    out.extend_from_slice(&0f32.to_le_bytes());
    if !v.before_26_70() {
        out.push(0); // SCTP recovery profile: default
    }
    out
}

/// `play_status`.
pub fn play_status(status: i32) -> Vec<u8> {
    status.to_be_bytes().to_vec()
}

/// `server_to_client_handshake`.
pub fn server_to_client_handshake(jwt: &str) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_str(&mut out, jwt);
    out
}

/// `disconnect` with a message.
pub fn disconnect(message: &str) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari32(&mut out, 0);
    io::write_varu32(&mut out, 0);
    io::write_str(&mut out, message);
    io::write_str(&mut out, message);
    out
}

/// `resource_packs_info` without packs.
pub fn resource_packs_info() -> Vec<u8> {
    let mut out = vec![0, 0, 0, 0];
    io::write_uuid(&mut out, 0);
    io::write_str(&mut out, "");
    io::write_varu32(&mut out, 0);
    out
}

/// `resource_pack_stack` without packs.
pub fn resource_pack_stack() -> Vec<u8> {
    let mut out = vec![0];
    io::write_varu32(&mut out, 0);
    io::write_str(&mut out, "*");
    out.extend_from_slice(&0u32.to_le_bytes());
    out.push(0);
    out.push(0);
    out
}

/// Reads a `resource_pack_client_response`: the response code.
pub fn read_pack_response(body: &[u8]) -> Result<u32> {
    Reader::new(body).varu32()
}

/// What `start_game` needs.
#[derive(Debug, Clone)]
pub struct StartGame<'a> {
    pub entity_id: i64,
    pub game_mode: i32,
    pub position: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub dimension: i32,
    pub difficulty: i32,
    pub spawn: [i32; 3],
    pub hardcore: bool,
    pub world_name: &'a str,
    pub permission: u8,
    /// Coordinates on screen (`showcoordinates`): Java shows them without reduced debug info.
    pub show_coordinates: bool,
    /// `doimmediaterespawn`: no death screen.
    pub immediate_respawn: bool,
}

/// `start_game`.
/// `jigsaw_structure_data` without rules, sent before `start_game` as Geyser (MIT) does since
/// Bedrock 26.50.
pub fn jigsaw_structure_data() -> Vec<u8> {
    crate::nbt::Compound::default()
        .compounds("processors", &[])
        .compounds("template_pools", &[])
        .compounds("jigsaws", &[])
        .compounds("structure_sets", &[])
        .root()
}

/// `voxel_shapes` without shapes (no custom blocks), sent before `start_game` as Geyser (MIT)
/// does since Bedrock 26.20.
pub fn voxel_shapes() -> Vec<u8> {
    let mut out = Vec::with_capacity(4);
    io::write_varu32(&mut out, 0); // shapes
    io::write_varu32(&mut out, 0); // name map
    out.extend_from_slice(&0u16.to_le_bytes()); // custom shape count
    out
}

pub fn start_game(p: &StartGame<'_>, v: &Version) -> Vec<u8> {
    let properties = v.palette.block_properties;
    let mut out = Vec::with_capacity(properties.len().saturating_add(512));
    io::write_vari64(&mut out, p.entity_id);
    io::write_varu64(&mut out, u64::try_from(p.entity_id).unwrap_or(0));
    io::write_vari32(&mut out, p.game_mode);
    io::write_vec3(&mut out, p.position);
    out.extend_from_slice(&p.pitch.to_le_bytes());
    out.extend_from_slice(&p.yaw.to_le_bytes());
    out.extend_from_slice(&0i64.to_le_bytes()); // seed
    out.extend_from_slice(&0i16.to_le_bytes()); // spawn biome type
    io::write_str(&mut out, ""); // user defined biome
    io::write_vari32(&mut out, p.dimension);
    io::write_vari32(&mut out, 1); // generator: infinite
    io::write_vari32(&mut out, p.game_mode);
    out.push(u8::from(p.hardcore));
    io::write_vari32(&mut out, p.difficulty);
    io::write_block_pos(&mut out, p.spawn);
    out.push(1); // achievements disabled
    io::write_vari32(&mut out, 0); // editor world type
    out.push(0); // created in editor
    out.push(0); // exported from editor
    if !v.before_26_60() {
        out.push(0); // editor level migration version
    }
    io::write_vari32(&mut out, 0); // day cycle lock time
    io::write_varu32(&mut out, 0); // education offer
    out.push(0); // education features
    io::write_str(&mut out, ""); // education product id
    out.extend_from_slice(&0f32.to_le_bytes()); // rain
    out.extend_from_slice(&0f32.to_le_bytes()); // lightning
    out.push(0); // confirmed platform locked content
    out.push(1); // multiplayer
    out.push(0); // LAN broadcast
    io::write_vari32(&mut out, 4); // Xbox Live broadcast: public
    io::write_vari32(&mut out, 4); // platform broadcast: public
    out.push(1); // commands enabled
    out.push(0); // texture packs required
    // Game rules: the server decides; the client must not simulate these.
    io::write_varu32(&mut out, 5);
    game_rule_bool(&mut out, "naturalregeneration", false);
    game_rule_bool(&mut out, "dodaylightcycle", false);
    game_rule_bool(&mut out, "doweathercycle", false);
    game_rule_bool(&mut out, "showcoordinates", p.show_coordinates);
    game_rule_bool(&mut out, "doimmediaterespawn", p.immediate_respawn);
    // Experiments needed for the data-driven block properties.
    let experiments = [
        "data_driven_items",
        "upcoming_creator_features",
        "experimental_molang_features",
    ];
    out.extend_from_slice(&u32::try_from(experiments.len()).unwrap_or(0).to_le_bytes());
    for e in experiments {
        io::write_str(&mut out, e);
        out.push(1);
    }
    out.push(0); // experiments previously toggled
    out.push(0); // bonus chest
    out.push(0); // start with map
    out.push(p.permission);
    out.extend_from_slice(&4i32.to_le_bytes()); // server chunk tick radius
    out.extend_from_slice(&[0; 10]); // locked packs, templates, villagers, persona/skin/emote
    io::write_str(&mut out, "*"); // base game version
    out.extend_from_slice(&0i32.to_le_bytes()); // limited world width
    out.extend_from_slice(&0i32.to_le_bytes()); // limited world depth
    out.push(1); // new nether
    io::write_str(&mut out, ""); // education button name
    io::write_str(&mut out, ""); // education link
    out.push(0); // no forced experimental gameplay
    out.push(0); // chat restriction level
    out.push(0); // player interactions enabled
    io::write_vari32(&mut out, 0); // editor connection policy
    out.push(0); // anonymous block drops in editor worlds
    io::write_str(&mut out, p.world_name); // level id
    io::write_str(&mut out, p.world_name); // world name
    io::write_str(&mut out, ""); // template content identity
    out.push(0); // trial
    io::write_vari32(&mut out, 0); // rewind history size
    out.push(1); // server authoritative block breaking
    out.extend_from_slice(&0i64.to_le_bytes()); // time
    io::write_vari32(&mut out, 0); // enchantment seed
    out.extend_from_slice(properties);
    io::write_str(&mut out, ""); // multiplayer correlation id
    out.push(1); // server authoritative inventory (item stack requests)
    io::write_str(&mut out, "*"); // game version
    out.extend_from_slice(&[0x0a, 0, 0]); // player property data: empty compound
    out.extend_from_slice(&0u64.to_le_bytes()); // block state checksum: unchecked
    io::write_uuid(&mut out, 0); // world template id
    out.push(0); // client side generation
    out.push(0); // block network ids are not hashes
    out.push(0); // server authoritative sound
    out.push(0); // no server join information
    for _ in 0..4 {
        io::write_str(&mut out, ""); // server, scenario, world and owner id
    }
    out
}

fn game_rule_bool(out: &mut Vec<u8>, name: &str, value: bool) {
    io::write_str(out, name);
    out.push(0); // not editable by the player
    io::write_varu32(out, 1);
    out.push(u8::from(value));
}

/// `chunk_radius_updated`.
pub fn chunk_radius_updated(radius: i32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari32(&mut out, radius);
    out
}

/// Reads `request_chunk_radius`: the requested radius.
pub fn read_chunk_radius(body: &[u8]) -> Result<i32> {
    Reader::new(body).vari32()
}

/// `network_chunk_publisher_update`: the client keeps chunks within `radius` blocks of `pos`.
pub fn chunk_publisher_update(pos: [i32; 3], radius: u32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_block_pos(&mut out, pos);
    io::write_varu32(&mut out, radius);
    out.extend_from_slice(&0u32.to_le_bytes());
    out
}

/// `move_player`.
#[allow(clippy::too_many_arguments, reason = "one parameter per field")]
pub fn move_player(
    runtime_id: u64,
    pos: [f32; 3],
    pitch: f32,
    yaw: f32,
    head_yaw: f32,
    mode: u8,
    on_ground: bool,
    tick: u64,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(40);
    io::write_varu64(&mut out, runtime_id);
    io::write_vec3(&mut out, pos);
    for v in [pitch, yaw, head_yaw] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.push(mode);
    out.push(u8::from(on_ground));
    io::write_varu64(&mut out, 0);
    if mode == move_mode::TELEPORT {
        out.push(1);
        out.extend_from_slice(&0i32.to_le_bytes()); // cause: unknown
        out.extend_from_slice(&0i32.to_le_bytes()); // source entity type
    } else {
        out.push(0);
    }
    io::write_varu64(&mut out, tick);
    out
}

/// `move_actor_absolute`.
pub fn move_actor_absolute(
    runtime_id: u64,
    on_ground: bool,
    teleport: bool,
    pos: [f32; 3],
    rot: [f32; 3],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(24);
    io::write_varu64(&mut out, runtime_id);
    out.push(u8::from(on_ground) | if teleport { 2 } else { 0 });
    io::write_vec3(&mut out, pos);
    for r in rot {
        out.push(angle_byte(r));
    }
    out
}

/// An angle in degrees as a 1/256 turn byte.
pub fn angle_byte(degrees: f32) -> u8 {
    let turns = (degrees / 360.0).rem_euclid(1.0) * 256.0;
    crate::num::f32_to_u8(turns)
}

/// `remove_actor`.
pub fn remove_actor(unique_id: i64) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari64(&mut out, unique_id);
    out
}

/// What `add_player` needs.
#[derive(Debug)]
pub struct AddPlayer<'a> {
    pub uuid: u128,
    pub name: &'a str,
    pub entity_id: i64,
    pub pos: [f32; 3],
    pub pitch: f32,
    pub yaw: f32,
    pub head_yaw: f32,
    pub game_mode: i32,
    pub sneaking: bool,
    /// A player head block's model: tiny bounding box, no name, a little larger than a player's
    /// head like Java's skull.
    pub skull: bool,
}

/// `add_player`.
pub fn add_player(p: &AddPlayer<'_>, v: &Version) -> Vec<u8> {
    let mut out = Vec::with_capacity(256);
    io::write_uuid(&mut out, p.uuid);
    io::write_str(&mut out, p.name);
    io::write_varu64(&mut out, u64::try_from(p.entity_id).unwrap_or(0));
    io::write_str(&mut out, ""); // platform chat id
    io::write_vec3(&mut out, p.pos);
    io::write_vec3(&mut out, [0.0; 3]);
    for v in [p.pitch, p.yaw, p.head_yaw] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    write_empty_item(&mut out);
    io::write_vari32(&mut out, p.game_mode);
    if p.skull {
        Metadata::default()
            .long(meta::FLAGS, 0)
            .string(meta::NAME, "")
            .float(meta::SCALE, 1.08)
            .float(meta::WIDTH, 0.001)
            .float(meta::HEIGHT, 0.001)
            .byte(meta::ALWAYS_SHOW_NAME, 0)
            .write(&mut out);
    } else {
        Metadata::default()
            .long(meta::FLAGS, entity_flags(p.sneaking, false))
            .string(meta::NAME, p.name)
            .float(meta::SCALE, 1.0)
            .float(meta::WIDTH, 0.6)
            .float(meta::HEIGHT, 1.8)
            .byte(meta::ALWAYS_SHOW_NAME, 1)
            .write(&mut out);
    }
    out.extend_from_slice(&[0, 0]); // no entity properties
    // Ability data: unique id, permissions and the base layer the client expects.
    out.extend_from_slice(&p.entity_id.to_le_bytes());
    out.push(1);
    out.push(0);
    io::write_varu32(&mut out, 1);
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&ability::ALL.to_le_bytes());
    let values = ability::BUILD
        | ability::MINE
        | ability::DOORS
        | ability::CONTAINERS
        | ability::ATTACK_PLAYERS
        | ability::ATTACK_MOBS;
    out.extend_from_slice(&values.to_le_bytes());
    for speed in [0.05f32, 1.0, 0.1] {
        out.extend_from_slice(&speed.to_le_bytes());
    }
    io::write_varu32(&mut out, 0); // entity links
    if !v.before_26_60() {
        out.push(0); // not a passenger of a block
    }
    io::write_str(&mut out, ""); // device id
    out.extend_from_slice(&BUILD_PLATFORM_UNKNOWN.to_le_bytes());
    out
}

/// `add_actor` for a non-player entity with its metadata.
#[allow(clippy::too_many_arguments, reason = "one parameter per field")]
pub fn add_actor(
    v: &Version,
    entity_id: i64,
    kind: &str,
    pos: [f32; 3],
    vel: [f32; 3],
    pitch: f32,
    yaw: f32,
    head_yaw: f32,
    metadata: &Metadata,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(96);
    io::write_vari64(&mut out, entity_id);
    io::write_varu64(&mut out, u64::try_from(entity_id).unwrap_or(0));
    io::write_str(&mut out, kind);
    io::write_vec3(&mut out, pos);
    io::write_vec3(&mut out, vel);
    for v in [pitch, yaw, head_yaw, yaw] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    io::write_varu32(&mut out, 0); // attributes
    metadata.write(&mut out);
    metadata.write_properties(&mut out);
    io::write_varu32(&mut out, 0); // links
    if !v.before_26_60() {
        out.push(0); // not a passenger of a block
    }
    out
}

/// An empty item stack (`ItemInstance` of air): id, count, metadata, no stack id, block
/// runtime id and empty user data.
fn write_empty_item(out: &mut Vec<u8>) {
    out.extend_from_slice(&[0; 8]);
}

/// Build platform (device OS) of players the server does not know the device of. The client
/// rejects 0 as an invalid enum value: the known platforms start at 1 (Android).
const BUILD_PLATFORM_UNKNOWN: i32 = -1;

/// One `player_list` entry to add.
#[derive(Debug)]
pub struct ListEntry<'a> {
    pub uuid: u128,
    pub entity_id: i64,
    pub name: &'a str,
    pub xuid: &'a str,
    pub skin: &'a crate::skin::Skin,
}

/// `player_list` adding entries.
pub fn player_list_add(entries: &[ListEntry<'_>], v: &Version) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_len(&mut out, entries.len());
    for e in entries {
        io::write_varu32(&mut out, 1);
        out.push(0);
        io::write_uuid(&mut out, e.uuid);
        io::write_vari64(&mut out, e.entity_id);
        io::write_str(&mut out, e.name);
        io::write_str(&mut out, e.xuid);
        if !v.before_26_60() {
            io::write_str(&mut out, ""); // PlayFab id
        }
        io::write_str(&mut out, ""); // platform chat id
        out.extend_from_slice(&BUILD_PLATFORM_UNKNOWN.to_le_bytes());
        e.skin.write(&mut out, v);
        out.extend_from_slice(&[0, 0, 0]); // teacher, host, sub-client
        out.extend_from_slice(&0i32.to_be_bytes()); // player colour
    }
    out
}

/// `player_list` removing entries.
pub fn player_list_remove(uuids: &[u128]) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_len(&mut out, uuids.len());
    for &u in uuids {
        io::write_varu32(&mut out, 0);
        out.push(1);
        io::write_uuid(&mut out, u);
    }
    out
}

/// `text` of type raw (a message without author).
pub fn text_raw(message: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(0); // needs translation
    out.push(0); // category: message only
    out.push(0); // type: raw
    io::write_str(&mut out, message);
    io::write_str(&mut out, ""); // xuid
    io::write_str(&mut out, ""); // platform chat id
    out.push(0); // no filtered message
    out
}

/// `text` of type tip (above the hotbar).
pub fn text_tip(message: &str) -> Vec<u8> {
    let mut out = text_raw(message);
    if let Some(t) = out.get_mut(2) {
        *t = 5;
    }
    out
}

/// Reads a chat `text` from the client: the message.
pub fn read_text_message(body: &[u8]) -> Result<String> {
    let mut r = Reader::new(body);
    r.bool()?;
    let _category = r.u8()?;
    let kind = r.u8()?;
    if kind != 1 {
        return Err(io::Error::Invalid("text type"));
    }
    let _source = r.string("source name", 256)?;
    Ok(r.string("message", 512)?.to_owned())
}

/// Reads `command_request`: the command line.
pub fn read_command(body: &[u8]) -> Result<String> {
    Ok(Reader::new(body).string("command", 32_767)?.to_owned())
}

/// `set_player_game_type`.
pub fn set_player_game_type(mode: i32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_vari32(&mut out, mode);
    out
}

/// `update_attributes` with the movement speed.
pub fn update_movement_speed(runtime_id: u64, speed: f32, tick: u64) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_varu64(&mut out, runtime_id);
    io::write_varu32(&mut out, 1);
    for v in [0.0, f32::MAX, speed, 0.0, f32::MAX, 0.1] {
        out.extend_from_slice(&f32::to_le_bytes(v));
    }
    io::write_str(&mut out, "minecraft:movement");
    io::write_varu32(&mut out, 0);
    io::write_varu64(&mut out, tick);
    out
}

/// Ability bits.
pub mod ability {
    pub const BUILD: u32 = 1;
    pub const MINE: u32 = 1 << 1;
    pub const DOORS: u32 = 1 << 2;
    pub const CONTAINERS: u32 = 1 << 3;
    pub const ATTACK_PLAYERS: u32 = 1 << 4;
    pub const ATTACK_MOBS: u32 = 1 << 5;
    pub const INVULNERABLE: u32 = 1 << 8;
    pub const FLYING: u32 = 1 << 9;
    pub const MAY_FLY: u32 = 1 << 10;
    pub const INSTABUILD: u32 = 1 << 11;
    pub const NO_CLIP: u32 = 1 << 17;
    pub const ALL: u32 = (1 << 20) - 1;
}

/// `update_abilities` with one base layer.
pub fn update_abilities(
    entity_id: i64,
    operator: bool,
    values: u32,
    fly_speed: f32,
    walk_speed: f32,
) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&entity_id.to_le_bytes());
    out.push(if operator { 2 } else { 1 });
    out.push(u8::from(operator));
    io::write_varu32(&mut out, 1);
    out.extend_from_slice(&1u16.to_le_bytes()); // base layer
    out.extend_from_slice(&ability::ALL.to_le_bytes());
    out.extend_from_slice(&values.to_le_bytes());
    out.extend_from_slice(&fly_speed.to_le_bytes());
    out.extend_from_slice(&1f32.to_le_bytes());
    out.extend_from_slice(&walk_speed.to_le_bytes());
    out
}

/// `update_block` in layer `layer`.
pub fn update_block(pos: [i32; 3], runtime_id: u32, layer: u32) -> Vec<u8> {
    let mut out = Vec::new();
    io::write_block_pos(&mut out, pos);
    io::write_varu32(&mut out, runtime_id);
    io::write_varu32(&mut out, 2); // network flag
    io::write_varu32(&mut out, layer);
    out
}

/// `add_painting`: a painting by its Bedrock motif name, centred on its wall area.
pub fn add_painting(entity_id: i64, pos: [f32; 3], direction: i32, title: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    io::write_vari64(&mut out, entity_id);
    io::write_varu64(&mut out, u64::try_from(entity_id).unwrap_or(0));
    io::write_vec3(&mut out, pos);
    io::write_vari32(&mut out, direction);
    io::write_str(&mut out, title);
    out
}

/// `set_commands_enabled`.
pub fn set_commands_enabled(on: bool) -> Vec<u8> {
    vec![u8::from(on)]
}

#[cfg(test)]
mod tests;
