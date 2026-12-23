use crate::sink::PacketSink;
use crate::state::player::chunks::PlayerChunks;
use crate::state::player::connection::chat_state::PlayerChatState;
use crate::state::player::connection::guard::InteractionGuard;
use crate::state::player::movement::{Kick, Movement};
use crate::state::player::play::Digging;
use hybrid_base::Vec3;
use hybrid_protocol::packets::play::serverbound::Hand;
use hybrid_protocol::sets::ServerboundPlay;
use hybrid_protocol::{Inbound, InboundReceiver};
use std::sync::Arc;

/// The attacker as its `attack` packet found it. Vanilla handles the attack when it arrives,
/// before the move and the `STOP_SPRINTING` the client sends after its own attack in the same
/// client tick; the world resolves attacks after all of the tick's packets, with this state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackPose {
    pub pos: Vec3,
    pub y_rot: f32,
    pub x_rot: f32,
    pub on_ground: bool,
    pub sprinting: bool,
    pub fall_flying: bool,
    /// The selected hotbar slot.
    pub selected: usize,
    pub known_movement: Vec3,
    /// The moves of the tick handled before the attack (`Movement::moves`).
    pub moves: usize,
    /// [`Connection::sprint_changes`] at the attack.
    pub sprint_changes: u32,
    /// `fallDistance` after those moves, filled in when the moves are applied; `None`: the
    /// current one.
    pub fall_distance: Option<f64>,
}

/// An attack or interaction of a player with an entity, by network id.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EntityAction {
    /// `attack`.
    Attack { entity: i32, pose: AttackPose },
    /// `interact`: hand, hit location relative to the entity, sneaking.
    Interact {
        entity: i32,
        hand: Hand,
        location: Vec3,
        sneaking: bool,
    },
    /// `use_item` (after the block handling): items used on air that need the entities
    /// (boats, carrot on a stick, shields, eating, throwing), with the player's known movement
    /// when the packet arrived (later moves of the tick change it).
    /// `slot` is the hotbar slot selected then: the use acts on that stack.
    UseItem {
        hand: Hand,
        known_movement: Vec3,
        held: HeldAt,
        /// The player's position, rotation (yaw, pitch) and ground contact when the packet
        /// arrived: Vanilla uses the item right then, before later moves of the tick (a thrown
        /// projectile takes the vertical known movement only off the ground).
        pos: Vec3,
        rot: (f32, f32),
        on_ground: bool,
    },
    /// `use_item_on` with an item that acts on entities (spawn eggs, leads on fences).
    UseItemOn {
        hand: Hand,
        pos: hybrid_base::BlockPos,
        face: hybrid_base::Direction,
        /// The clicked point (`BlockHitResult.getLocation`).
        location: Vec3,
        /// The player is an operator (`entity_data` of op-only entity types).
        op: bool,
        held: HeldAt,
    },
    /// `FenceBlock.useWithoutItem`: the player's leashed mobs get tied to the fence.
    BindToFence(hybrid_base::BlockPos),
    /// `BlockItem.useOn` falling back to `Item.use`: the consumable in this hand is used
    /// (`startUsingItem`), with the hands as they were then.
    StartUsing(Hand, HeldAt),
    /// `player_action` `RELEASE_USE_ITEM`: `releaseUsingItem` of the item in use, with the
    /// hands, the known movement, the position, the rotation (yaw, pitch) and the ground
    /// contact of when the packet came (a bow shoots from there).
    ReleaseUseItem {
        held: HeldAt,
        known_movement: Vec3,
        pos: Vec3,
        rot: (f32, f32),
        on_ground: bool,
    },
    /// `player_command` `OPEN_INVENTORY` while riding: the vehicle's inventory opens
    /// (`HasCustomInventoryScreen`: chest boats).
    OpenVehicleInventory,
    /// `spectator_action` of a spectator: spectate the entity of this network id.
    Spectate(i32),
    /// `pick_item_from_entity`: the entity's pick result goes to the hand.
    PickItem { entity: i32, include_data: bool },
    /// `player_action` `STAB`: a jab with the piercing weapon in the main hand.
    Stab,
    /// `player_command` `START_FALL_FLYING`.
    StartFallFlying,
    /// `player_action` `START_DESTROY_BLOCK` of a survival player: the `hit_block` effects
    /// of its main hand on the block and the state it hit.
    HitBlock(hybrid_base::BlockPos, hybrid_data::block::BlockState),
    /// `punch`: the swing resets the attack strength (`resetAttackStrengthTicker`).
    Punch,
    /// `stopUsingItem` (a new hotbar slot while the main hand is in use: `main_hand_only`; a
    /// hand swap: any hand).
    StopUsing { main_hand_only: bool },
}

/// The hands as a queued item use saw them when its packet came: Vanilla handles each
/// packet in order, while the hotbar slot and a hand swap of a later packet of the tick
/// change the inventory at once, before the world runs the queued use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldAt {
    /// The hotbar slot selected when the packet came.
    pub slot: usize,
    /// Where the stacks of the hotbar slots (0 to 8) and of the offhand ([`Self::OFFHAND`])
    /// are now: later packets of the tick swapped hotbar slots with the offhand
    /// (`SWAP_ITEM_WITH_OFFHAND`).
    pub now: [u8; 10],
}

impl HeldAt {
    /// The place of the offhand in [`Self::now`], after the hotbar.
    pub const OFFHAND: u8 = 9;
}

/// What a player sends to steer its vehicle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct VehicleInput {
    /// The last `player_input`.
    pub input: hybrid_protocol::packets::play::serverbound::Input,
    /// `paddle_boat`: left and right paddle.
    pub paddles: (bool, bool),
    /// The last `move_vehicle` since the world took it: position, yaw, pitch, on ground.
    pub moved: Option<(Vec3, f32, f32, bool)>,
    /// The last `move_vehicle` leads into a chunk the client has no terrain of
    /// (`movement.unsent-chunk-check`): the vehicle stays.
    pub held: bool,
    /// The player is in `movement.too-fast-exempt`: no "vehicle moved too quickly" check.
    pub too_fast_exempt: bool,
    /// `player_command` `START_RIDING_JUMP` with its strength, taken by the world.
    pub jump: Option<i32>,
}

/// Inputs and observed damage of a recorded player, drained by the session recorder.
#[derive(Debug, Default)]
pub struct RecordedPlay {
    /// Anonymous session name, retained across travel and respawns.
    pub name: String,
    pub packets: Vec<ServerboundPlay>,
    /// Damage type and health lost before clamping to zero.
    pub damage: Vec<(String, f32)>,
}

/// A player's connection: packet queues and per-connection protocol state.
pub struct Connection {
    /// Clientbound packets.
    pub sink: Arc<dyn PacketSink>,
    pub(crate) inbound: InboundReceiver,
    /// The packets taken from `inbound` for this tick (kept for its capacity).
    pub(crate) taken: Vec<Inbound>,
    /// This tick's packets are in `taken` already ([`Connection::take_ahead`]): whether the
    /// client was gone then.
    pub(crate) taken_ahead: Option<bool>,
    /// A chat packet handled ahead ([`Connection::handle_chat_ahead`]) kicks the player: the
    /// tick's other packets are not handled.
    pub(crate) kick_ahead: Option<Kick>,
    /// `taken` holds packets of this tick that wait for the queued entity actions
    /// ([`Connection::waits_for_actions`]); [`Connection::resume_packets`] handles them.
    pub(crate) waiting: bool,
    /// Movement validation and teleports.
    pub movement: Movement,
    /// Chunk view and sending.
    pub chunks: PlayerChunks,
    /// Chat and commands.
    pub chat: PlayerChatState,
    /// Attacks and interactions with entities since the last tick (`attack`, `interact`), in
    /// packet order; the world resolves them with the entities.
    pub entity_actions: Vec<EntityAction>,
    /// Sprint changes by `player_command` so far (wrapping), to tell whether one came after
    /// an attack of the tick ([`AttackPose::sprint_changes`]).
    pub sprint_changes: u32,
    /// `STOP_SLEEPING` (leave bed) arrived; the world wakes the player after its packets.
    pub leave_bed: bool,
    /// `ServerPlayer.camera`: the entity a spectator watches through (`None`: itself).
    pub camera: Option<hybrid_world::entity::EntityId>,
    /// Vehicle input: the last `player_input`, `paddle_boat` and `move_vehicle`.
    pub vehicle: VehicleInput,
    /// Digging, placing and item handling.
    pub play: Digging,
    /// The `anticheat.interaction` checks.
    pub guard: InteractionGuard,
    /// A virtual connection (test bot, Bedrock player). These have no chat session, so their
    /// chat is accepted unsigned even when the server enforces secure chat.
    pub is_virtual: bool,
    /// The last action of the player (`lastActionTime`, for `player-idle-timeout`).
    pub last_action: hybrid_platform::time::Instant,
    /// The packets handled since the session recording (`debug.session-recording`) last took
    /// them; `None` while the player is not recorded.
    pub recorded: Option<Box<RecordedPlay>>,
    /// Where the other worlds see the player (shared through the player list).
    pub presence: Arc<crate::state::presence::Presence>,
    pub paper: crate::state::plugin_state::extra::PaperPlayer,
    /// Where the player stood and looked when the packets of this tick dropped stacks: the
    /// first index into the tick's drops with that pose (Vanilla throws them right away).
    pub(crate) drop_poses: Vec<(usize, Vec3, f32, f32)>,
}
pub(crate) mod chat_state {
    use crate::state::player::admin::AdminRequest;
    use crate::state::player::chat::{ChatInbox, MessageChain, TickThrottler};
    use hybrid_base::BlockPos;
    use hybrid_protocol::chat::{ArgumentSignature, ChatSessionData, MessageSignature};
    use hybrid_protocol::packets::play::serverbound::Hand;
    use std::sync::{Arc, Mutex};

    /// The signed part of a `chat_command_signed` packet.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct SignedCommand {
        /// Epoch milliseconds.
        pub timestamp: i64,
        /// Salt.
        pub salt: i64,
        /// Signatures of the message arguments.
        pub signatures: Vec<ArgumentSignature>,
        /// The signatures the client had seen.
        pub last_seen: Vec<MessageSignature>,
    }

    /// A chat or command request of a player, handled by the server after the player's packets in
    /// packet order (Vanilla runs them on the server thread through `chatMessageChain`).
    #[derive(Clone, Debug)]
    pub enum ChatRequest {
        /// A chat message; its last-seen update is already applied.
        Chat {
            /// The text (at most 256 characters, no illegal characters).
            message: String,
            /// Epoch milliseconds.
            timestamp: i64,
            /// Salt.
            salt: i64,
            /// The signature, if the client signed it.
            signature: Option<MessageSignature>,
            /// The signatures the client had seen.
            last_seen: Vec<MessageSignature>,
        },
        /// A command without the leading slash.
        Command {
            /// The command line.
            command: String,
            /// Signature data of `chat_command_signed`.
            signed: Option<SignedCommand>,
        },
        /// The player started a new, validated chat session; other players learn it through the
        /// tab list.
        Session(ChatSessionData),
        /// `openItemGui`: the written book in the hand is resolved for the player (selectors,
        /// scores, NBT), then opened.
        OpenBook(Hand),
        /// `LecternBlockEntity.resolveBook`: the written book put on the lectern at the position is
        /// resolved for the player.
        ResolveLecternBook(BlockPos),
        /// `LecternBlockEntity.loadAdditional`: the written book of a lectern placed with a
        /// `Book` in its block entity data is resolved for the lectern (no player).
        ResolvePlacedLecternBook(BlockPos),
        /// An operator screen packet; the server checks the permissions.
        Admin(AdminRequest),
    }

    /// A player's chat state.
    #[derive(Debug)]
    pub struct PlayerChatState {
        /// The sender side: session and signed message chain.
        pub chain: MessageChain,
        /// The receiver side, shared with everyone who sends chat to this player.
        pub inbox: Arc<Mutex<ChatInbox>>,
        /// `chatSpamThrottler`.
        pub chat_spam: TickThrottler,
        /// `commandSpamThrottler`.
        pub command_spam: TickThrottler,
        /// The latest tab completion request (Vanilla answers the latest one, one per tick).
        pub suggestion: Option<(i32, String)>,
        /// Requests of this tick, in packet order.
        pub requests: Vec<ChatRequest>,
    }
}

pub(crate) mod guard {
    use hybrid_platform::time::Instant;

    /// The interaction checks of one connection and their counts.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct InteractionGuard {
        /// `anticheat.interaction.immobile-check`.
        pub immobile_check: bool,
        /// `anticheat.interaction.throttle`.
        pub throttle: bool,
        pub(crate) window: Option<Instant>,
        pub(crate) uses: u8,
        pub(crate) drops: u16,
    }
}
