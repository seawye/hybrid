//! The packets with a value form ([`crate::value`]), by state and direction.

use super::{configuration, handshake, login, play, status};
use crate::codec::{Reader, Result};
use crate::value::{Compound, Names, decode_as, encode_as};
use crate::{Direction, Packet, State};

macro_rules! by_id {
    ($($state:ident $dir:ident { $($ty:ty),* $(,)? })*) => {
        /// Decodes packet `id` of `state` and `direction` from `r` into its value form.
        pub(crate) fn decode(state: State, direction: Direction, id: i32, r: &mut Reader<'_>, names: Names<'_>) -> Result<Compound> {
            $(
                if state == State::$state && direction == Direction::$dir {
                    $(
                        if id == <$ty as Packet>::ID {
                            return decode_as::<$ty>(r, names);
                        }
                    )*
                }
            )*
            Err(crate::codec::Error::UnknownPacket { id })
        }

        /// Encodes packet `id` of `state` and `direction` from its value form.
        pub(crate) fn encode(state: State, direction: Direction, id: i32, value: &Compound, names: Names<'_>) -> Result<Vec<u8>> {
            $(
                if state == State::$state && direction == Direction::$dir {
                    $(
                        if id == <$ty as Packet>::ID {
                            return encode_as::<$ty>(value, names);
                        }
                    )*
                }
            )*
            Err(crate::codec::Error::UnknownPacket { id })
        }

        /// Every packet with a value form: (state, direction, name, fields kept as wire bytes).
        #[cfg(test)]
        pub(crate) fn all() -> Vec<(State, Direction, &'static str, Vec<&'static str>)> {
            let mut v = Vec::new();
            $($(
                v.push((
                    State::$state,
                    Direction::$dir,
                    <$ty as Packet>::NAME,
                    <$ty as crate::value::PacketFields>::wire_fields(),
                ));
            )*)*
            v
        }
    };
}

by_id! {
    Handshake Serverbound {
        handshake::Intention,
    }
    Status Serverbound {
        status::PingRequest,
        status::StatusRequest,
    }
    Status Clientbound {
        status::PongResponse,
        status::StatusResponse,
    }
    Login Serverbound {
        login::CookieResponse,
        login::CustomQueryAnswer,
        login::Hello,
        login::Key,
        login::LegacyKey,
        login::LoginAcknowledged,
        login::OptionsApplied,
    }
    Login Clientbound {
        login::ApplyOptions,
        login::CookieRequest,
        login::CustomQuery,
        login::KeyRequest,
        login::LegacyEncryptionRequest,
        login::LoginDisconnect,
        login::LoginFinished,
        login::SetupCompression,
    }
    Configuration Serverbound {
        configuration::serverbound::AcceptCodeOfConduct,
        configuration::serverbound::ClientInformation,
        configuration::serverbound::CookieResponse,
        configuration::serverbound::CustomClickAction,
        configuration::serverbound::CustomPayload,
        configuration::serverbound::FinishConfiguration,
        configuration::serverbound::KeepAlive,
        configuration::serverbound::Pong,
        configuration::serverbound::ResourcePack,
        configuration::serverbound::SelectKnownPacks,
    }
    Configuration Clientbound {
        configuration::clientbound::ClearDialog,
        configuration::clientbound::CodeOfConduct,
        configuration::clientbound::Commands,
        configuration::clientbound::CookieRequest,
        configuration::clientbound::CustomPayload,
        configuration::clientbound::CustomReportDetails,
        configuration::clientbound::Disconnect,
        configuration::clientbound::FinishConfiguration,
        configuration::clientbound::KeepAlive,
        configuration::clientbound::Ping,
        configuration::clientbound::PostEffects,
        configuration::clientbound::RegistryData,
        configuration::clientbound::ResetChat,
        configuration::clientbound::ResourcePackPop,
        configuration::clientbound::ResourcePackPush,
        configuration::clientbound::SelectKnownPacks,
        configuration::clientbound::ServerLinks,
        configuration::clientbound::ShowDialog,
        configuration::clientbound::StoreCookie,
        configuration::clientbound::Transfer,
        configuration::clientbound::UpdateEnabledFeatures,
        configuration::clientbound::UpdateTags,
    }
    Play Serverbound {
        play::serverbound::AcceptTeleportation,
        play::serverbound::Attack,
        play::serverbound::BlockEntityTagQuery,
        play::serverbound::ChangeDifficultyServerbound,
        play::serverbound::ChangeGameMode,
        play::serverbound::Chat,
        play::serverbound::ChatAck,
        play::serverbound::ChatCommand,
        play::serverbound::ChatCommandSigned,
        play::serverbound::ChatSessionUpdate,
        play::serverbound::ChunkBatchReceived,
        play::serverbound::ClientCommand,
        play::serverbound::ClientInformation,
        play::serverbound::ClientTickEnd,
        play::serverbound::CommandSuggestion,
        play::serverbound::ConfigurationAcknowledged,
        play::serverbound::ContainerButtonClick,
        play::serverbound::ContainerClick,
        play::serverbound::ContainerClose,
        play::serverbound::ContainerSlotStateChanged,
        play::serverbound::CookieResponse,
        play::serverbound::CustomClickAction,
        play::serverbound::CustomPayload,
        play::serverbound::DebugSubscriptionRequest,
        play::serverbound::EditBook,
        play::serverbound::EntityTagQuery,
        play::serverbound::Interact,
        play::serverbound::JigsawGenerate,
        play::serverbound::KeepAlive,
        play::serverbound::LockDifficulty,
        play::serverbound::MovePlayerPos,
        play::serverbound::MovePlayerPosRot,
        play::serverbound::MovePlayerRot,
        play::serverbound::MovePlayerStatusOnly,
        play::serverbound::MoveVehicle,
        play::serverbound::PaddleBoat,
        play::serverbound::PickItemFromBlock,
        play::serverbound::PickItemFromEntity,
        play::serverbound::PingRequest,
        play::serverbound::PlaceRecipe,
        play::serverbound::PlayerAbilitiesServerbound,
        play::serverbound::PlayerActionPacket,
        play::serverbound::PlayerCommand,
        play::serverbound::PlayerInput,
        play::serverbound::PlayerLoaded,
        play::serverbound::Pong,
        play::serverbound::Punch,
        play::serverbound::RecipeBookChangeSettings,
        play::serverbound::RecipeBookSeenRecipe,
        play::serverbound::RenameItem,
        play::serverbound::ResourcePack,
        play::serverbound::SeenAdvancementsPacket,
        play::serverbound::SelectBundleItem,
        play::serverbound::SelectTrade,
        play::serverbound::SetBeacon,
        play::serverbound::SetCarriedItem,
        play::serverbound::SetCommandBlock,
        play::serverbound::SetCommandMinecart,
        play::serverbound::SetCreativeModeSlot,
        play::serverbound::SetGameRule,
        play::serverbound::SetJigsawBlock,
        play::serverbound::SetStructureBlock,
        play::serverbound::SetTestBlock,
        play::serverbound::SignUpdate,
        play::serverbound::SpectatorAction,
        play::serverbound::TeleportToEntity,
        play::serverbound::TestInstanceBlockAction,
        play::serverbound::UseItem,
        play::serverbound::UseItemOn,
    }
    Play Clientbound {
        play::clientbound::AddEntity,
        play::clientbound::AddEntityMotion,
        play::clientbound::AddTransientBlock,
        play::clientbound::Animate,
        play::clientbound::AwardStats,
        play::clientbound::BlockChangedAck,
        play::clientbound::BlockDestruction,
        play::clientbound::BlockEntityData,
        play::clientbound::BlockEvent,
        play::clientbound::BlockUpdate,
        play::clientbound::BossEvent,
        play::clientbound::BundleDelimiter,
        play::clientbound::ChangeDifficulty,
        play::clientbound::ChunkBatchFinished,
        play::clientbound::ChunkBatchStart,
        play::clientbound::ChunksBiomes,
        play::clientbound::ClearDialog,
        play::clientbound::ClearTitles,
        play::clientbound::CommandSuggestions,
        play::clientbound::Commands,
        play::clientbound::ContainerCloseClientbound,
        play::clientbound::ContainerSetContent,
        play::clientbound::ContainerSetData,
        play::clientbound::ContainerSetSlot,
        play::clientbound::CookieRequest,
        play::clientbound::Cooldown,
        play::clientbound::CustomChatCompletions,
        play::clientbound::CustomPayload,
        play::clientbound::CustomReportDetails,
        play::clientbound::DamageEvent,
        play::clientbound::DebugBlockValue,
        play::clientbound::DebugChunkValue,
        play::clientbound::DebugEntityValue,
        play::clientbound::DebugEvent,
        play::clientbound::DebugSample,
        play::clientbound::DeleteChat,
        play::clientbound::Disconnect,
        play::clientbound::DisguisedChat,
        play::clientbound::EntityEvent,
        play::clientbound::EntityPositionSync,
        play::clientbound::Explode,
        play::clientbound::ForgetLevelChunk,
        play::clientbound::GameEvent,
        play::clientbound::GameRuleValues,
        play::clientbound::GameTestHighlightPos,
        play::clientbound::HurtAnimation,
        play::clientbound::InitializeBorder,
        play::clientbound::KeepAlive,
        play::clientbound::LevelChunkWithLight,
        play::clientbound::LevelEvent,
        play::clientbound::LevelParticles,
        play::clientbound::LightUpdate,
        play::clientbound::Login,
        play::clientbound::LowDiskSpaceWarning,
        play::clientbound::MapItemData,
        play::clientbound::MerchantOffers,
        play::clientbound::MountScreenOpen,
        play::clientbound::MoveEntityPos,
        play::clientbound::MoveEntityPosRot,
        play::clientbound::MoveEntityRot,
        play::clientbound::MoveMinecartAlongTrack,
        play::clientbound::MoveVehicleBack,
        play::clientbound::OpenBook,
        play::clientbound::OpenScreen,
        play::clientbound::OpenSignEditor,
        play::clientbound::Ping,
        play::clientbound::PlaceGhostRecipe,
        play::clientbound::PlayerAbilities,
        play::clientbound::PlayerChat,
        play::clientbound::PlayerCombatEnd,
        play::clientbound::PlayerCombatEnter,
        play::clientbound::PlayerCombatKill,
        play::clientbound::PlayerInfoRemove,
        play::clientbound::PlayerInfoUpdate,
        play::clientbound::PlayerLookAt,
        play::clientbound::PlayerPosition,
        play::clientbound::PlayerRotation,
        play::clientbound::PongResponse,
        play::clientbound::PostEffects,
        play::clientbound::ProjectilePower,
        play::clientbound::RecipeBookAdd,
        play::clientbound::RecipeBookRemove,
        play::clientbound::RecipeBookSettings,
        play::clientbound::RemoveEntities,
        play::clientbound::RemoveMobEffect,
        play::clientbound::ResetScore,
        play::clientbound::ResourcePackPop,
        play::clientbound::ResourcePackPush,
        play::clientbound::Respawn,
        play::clientbound::RotateHead,
        play::clientbound::SectionBlocksUpdate,
        play::clientbound::SelectAdvancementsTab,
        play::clientbound::ServerData,
        play::clientbound::ServerLinks,
        play::clientbound::SetActionBarText,
        play::clientbound::SetBorderCenter,
        play::clientbound::SetBorderLerpSize,
        play::clientbound::SetBorderSize,
        play::clientbound::SetBorderWarningDelay,
        play::clientbound::SetBorderWarningDistance,
        play::clientbound::SetCamera,
        play::clientbound::SetChunkCacheCenter,
        play::clientbound::SetChunkCacheRadius,
        play::clientbound::SetCursorItem,
        play::clientbound::SetDefaultSpawnPosition,
        play::clientbound::SetDisplayObjective,
        play::clientbound::SetEntityData,
        play::clientbound::SetEntityLink,
        play::clientbound::SetEntityMotion,
        play::clientbound::SetEquipment,
        play::clientbound::SetExperience,
        play::clientbound::SetHealth,
        play::clientbound::SetHeldSlot,
        play::clientbound::SetObjective,
        play::clientbound::SetPassengers,
        play::clientbound::SetPlayerInventory,
        play::clientbound::SetPlayerTeam,
        play::clientbound::SetScore,
        play::clientbound::SetSimulationDistance,
        play::clientbound::SetSubtitleText,
        play::clientbound::SetTime,
        play::clientbound::SetTitleText,
        play::clientbound::SetTitlesAnimation,
        play::clientbound::ShowDialog,
        play::clientbound::Sound,
        play::clientbound::SoundDirect,
        play::clientbound::SoundEntity,
        play::clientbound::StartConfiguration,
        play::clientbound::StopSound,
        play::clientbound::StoreCookie,
        play::clientbound::SwingAnimation,
        play::clientbound::SystemChat,
        play::clientbound::TabList,
        play::clientbound::TagQuery,
        play::clientbound::TakeItemEntity,
        play::clientbound::TeleportEntity,
        play::clientbound::TestInstanceBlockStatus,
        play::clientbound::TickingState,
        play::clientbound::TickingStep,
        play::clientbound::Transfer,
        play::clientbound::UpdateAdvancements,
        play::clientbound::UpdateAttributes,
        play::clientbound::UpdateMobEffect,
        play::clientbound::UpdateRecipes,
        play::clientbound::UpdateTags,
        play::clientbound::Waypoint,
    }
}

/// Packets that may lack a value form or keep fields as wire bytes, each with the reason; empty
/// while every packet has one.
#[cfg(test)]
const WITHOUT_VALUE_FORM: &[(&str, &str)] = &[];

#[cfg(test)]
mod tests {
    use super::WITHOUT_VALUE_FORM;
    use super::play::clientbound as cb;
    use crate::codec::Encode;
    use crate::item::{InstalledRegistries, ItemStack};
    use crate::text::Component;
    use crate::types::{BlockPos, LpVec3, Uuid, Vec3};
    use crate::value::{Compound, Tag, decode_body, encode_body};
    use crate::{Direction, Packet, State};

    /// Decodes a packet into its value form, checks it and encodes the value back to the same
    /// bytes.
    fn round_trip<P: Packet>(packet: &P, check: impl Fn(&Compound)) {
        let body = crate::frame::encode_body(packet);
        let names = &InstalledRegistries;
        let value = decode_body(P::STATE, P::DIRECTION, &body, names).expect("decode");
        check(&value);
        let again = encode_body(P::STATE, P::DIRECTION, P::ID, &value, names).expect("encode");
        assert_eq!(again, body, "{}: {value:?}", P::NAME);
    }

    #[test]
    fn packets_round_trip_with_stable_names() {
        round_trip(
            &cb::SystemChat {
                content: Component::text("hi"),
                overlay: true,
            },
            |v| {
                assert_eq!(v.get("content"), Some(&Tag::String("hi".into())));
                assert_eq!(v.get("overlay"), Some(&Tag::Byte(1)));
            },
        );
        let state = hybrid_data::block::BlockId::by_name("oak_stairs")
            .expect("block")
            .default_state();
        round_trip(
            &cb::BlockUpdate {
                pos: BlockPos::new(1, -2, 3),
                state: i32::from(state.0),
            },
            |v| {
                assert_eq!(v.get("pos"), Some(&Tag::IntArray(vec![1, -2, 3])));
                let s = v.get("state").and_then(Tag::as_str).expect("state");
                assert!(s.starts_with("minecraft:oak_stairs[facing=north,"), "{s}");
            },
        );
        let zombie = hybrid_data::registry::ENTITY_TYPE
            .id("zombie")
            .expect("zombie");
        round_trip(
            &cb::AddEntity {
                entity_id: 7,
                uuid: Uuid(5),
                entity_type: i32::from(zombie),
                position: Vec3::new(1.5, 64.0, -3.25),
                movement: LpVec3(Vec3::default()),
                x_rot: 0,
                y_rot: 64,
                y_head_rot: 64,
                data: 0,
            },
            |v| {
                assert_eq!(
                    v.get("entity_type").and_then(Tag::as_str),
                    Some("minecraft:zombie")
                );
            },
        );
        let stone = hybrid_data::registry::ITEM.id("stone").expect("stone");
        round_trip(
            &cb::SetEquipment {
                entity_id: 7,
                slots: vec![(0, ItemStack::new(stone, 3)), (5, ItemStack::EMPTY)],
            },
            |v| {
                let Some(Tag::List(slots)) = v.get("slots") else {
                    panic!("slots")
                };
                let first = slots.0.first().and_then(Tag::as_compound).expect("slot");
                assert_eq!(first.get("slot").and_then(Tag::as_str), Some("main_hand"));
                let item = first.get("item").and_then(Tag::as_compound).expect("item");
                assert_eq!(
                    item.get("id").and_then(Tag::as_str),
                    Some("minecraft:stone")
                );
            },
        );
        round_trip(
            &cb::ContainerSetSlot {
                container_id: 1,
                state_id: 2,
                slot: 3,
                item: ItemStack::new(stone, 1),
            },
            |v| assert_eq!(v.get("slot"), Some(&Tag::Short(3))),
        );
        round_trip(
            &cb::PlayerInfoUpdate {
                actions: cb::info_action::UPDATE_LISTED | cb::info_action::UPDATE_DISPLAY_NAME,
                entries: vec![cb::PlayerInfoEntry {
                    id: Uuid(9),
                    listed: true,
                    display_name: Some(Component::text("x")),
                    ..Default::default()
                }],
            },
            |v| {
                let Some(Tag::List(actions)) = v.get("actions") else {
                    panic!("actions")
                };
                assert_eq!(
                    actions.0.first().and_then(Tag::as_str),
                    Some("update_listed")
                );
            },
        );
    }

    /// The entry `i` of list `name` of `c` as a compound.
    fn nth<'a>(c: &'a Compound, name: &str, i: usize) -> &'a Compound {
        match c.get(name) {
            Some(Tag::List(l)) => l.0.get(i).and_then(Tag::as_compound).expect("entry"),
            other => panic!("{name}: {other:?}"),
        }
    }

    fn str_of<'a>(c: &'a Compound, name: &str) -> Option<&'a str> {
        c.get(name).and_then(Tag::as_str)
    }

    /// Part of [`hand_written_forms_round_trip`]: chat and recipe types.
    fn chat_and_recipe_forms(stone: u16) {
        use crate::chat::{ChatTypeBound, FilterMask, MessageSignature, PackedSignature};
        use crate::recipe_display::{ItemSet, RecipeDisplay, RecipeDisplayEntry, SlotDisplay};
        use crate::types::BitSet;

        let sig = MessageSignature(Box::new([7; 256]));
        round_trip(
            &cb::PlayerChat {
                global_index: 1,
                sender: Uuid(2),
                index: 0,
                signature: Some(sig.clone()),
                content: "hi".into(),
                timestamp: 5,
                salt: 6,
                last_seen: vec![PackedSignature::Id(3), PackedSignature::Full(sig)],
                unsigned_content: None,
                filter_mask: FilterMask::PartiallyFiltered(BitSet(vec![1])),
                chat_type: ChatTypeBound {
                    chat_type: 0,
                    name: Component::text("n"),
                    target_name: None,
                },
            },
            |v| {
                let mask = v
                    .get("filter_mask")
                    .and_then(Tag::as_compound)
                    .expect("mask");
                assert_eq!(str_of(mask, "type"), Some("partially_filtered"));
            },
        );
        let item = SlotDisplay::ItemStack(ItemStack::new(stone, 1));
        round_trip(
            &cb::RecipeBookAdd {
                entries: vec![(
                    RecipeDisplayEntry {
                        id: 1,
                        display: RecipeDisplay::Shaped {
                            width: 1,
                            height: 1,
                            ingredients: vec![SlotDisplay::Tag(ItemSet {
                                tag: Some("minecraft:planks".into()),
                                items: Box::default(),
                            })],
                            result: item,
                            station: SlotDisplay::Item(stone),
                        },
                        group: Some(2),
                        category: 0,
                        requirements: Some(vec![ItemSet::direct(vec![stone])]),
                    },
                    3,
                )],
                replace: true,
            },
            |v| {
                let entry = nth(v, "entries", 0);
                assert_eq!(entry.get("highlight"), Some(&Tag::Byte(1)));
                let display = entry.get("display").and_then(Tag::as_compound).expect("d");
                let tag = nth(display, "ingredients", 0);
                assert_eq!(str_of(tag, "tag"), Some("#minecraft:planks"));
            },
        );
        round_trip(
            &super::handshake::Intention {
                protocol_version: 1,
                host: "h".into(),
                port: 25565,
                intent: super::handshake::Intent::Login,
            },
            |v| assert_eq!(str_of(v, "intent"), Some("login")),
        );
    }

    /// The forms of hand-written codecs and of nested types round-trip too.
    #[test]
    fn hand_written_forms_round_trip() {
        use crate::commands::{CommandTree, Node, NodeKind, Parser, ParserProps, Suggestions};
        use crate::packets::common::{RegistryTags, TagEntries};
        use crate::types::{Identifier, VarIntList};
        use hybrid_data::names;

        let stone = hybrid_data::registry::ITEM.id("stone").expect("stone");
        let node = |kind, children, redirect: Option<i32>| Node {
            kind,
            executable: redirect.is_some(),
            restricted: false,
            children,
            redirect,
        };
        let argument = NodeKind::Argument {
            name: "x".into(),
            parser: Parser {
                name: names::command_argument_type::FLOAT,
                props: ParserProps::Float {
                    min: Some(0.5),
                    max: None,
                },
            },
            suggestions: Some(Suggestions::Type(
                names::command_suggestion_type::ASK_SERVER,
            )),
        };
        round_trip(
            &cb::Commands(CommandTree {
                nodes: vec![
                    node(NodeKind::Root, vec![1], None),
                    node(NodeKind::Literal("tp".into()), vec![2], None),
                    node(argument, vec![], Some(0)),
                ],
                root: 0,
            }),
            |v| {
                let parser = nth(v, "nodes", 2).get("parser").and_then(Tag::as_compound);
                assert_eq!(
                    parser.and_then(|p| str_of(p, "type")),
                    Some("minecraft:float")
                );
            },
        );
        round_trip(
            &cb::BossEvent {
                id: Uuid(1),
                operation: cb::BossEventOperation::Add {
                    name: Component::text("b"),
                    progress: 0.5,
                    color: cb::BossBarColor::Red,
                    overlay: cb::BossBarOverlay::Notched10,
                    flags: cb::BossBarFlags {
                        darken_screen: true,
                        play_music: false,
                        create_fog: true,
                    },
                },
            },
            |v| {
                let op = v.get("operation").and_then(Tag::as_compound).expect("op");
                assert_eq!(str_of(op, "type"), Some("add"));
                assert_eq!(str_of(op, "overlay"), Some("notched10"));
            },
        );
        round_trip(
            &cb::MoveEntityPos {
                entity_id: 3,
                delta: cb::VecDelta::Stepped(vec![(1, [1, -2, 3]), (2, [4, 5, 6])], true),
                on_ground: true,
            },
            |v| {
                let delta = v.get("delta").and_then(Tag::as_compound).expect("delta");
                assert_eq!(nth(delta, "steps", 1).get("ticks"), Some(&Tag::Int(2)));
            },
        );
        let state = hybrid_data::block::BlockId::by_name("stone")
            .expect("block")
            .default_state();
        let section = ((-2_i64 & 0x3F_FFFF) << 42) | (3 << 20) | (4 & 0xF_FFFF);
        round_trip(
            &cb::SectionBlocksUpdate {
                section,
                changes: vec![(i64::from(state.0) << 12) | (1 << 8) | (2 << 4) | 3],
            },
            |v| {
                assert_eq!(v.get("section"), Some(&Tag::IntArray(vec![-2, 4, 3])));
                let change = nth(v, "changes", 0);
                assert_eq!(change.get("pos"), Some(&Tag::IntArray(vec![1, 3, 2])));
                assert_eq!(str_of(change, "state"), Some("minecraft:stone"));
            },
        );
        let mut body = Vec::new();
        for v in [5, 1, 0] {
            crate::codec::write_varint(&mut body, v);
        }
        body.extend_from_slice(&20.0_f64.to_be_bytes());
        crate::codec::write_varint(&mut body, 1);
        Identifier::vanilla("test").encode(&mut body);
        body.extend_from_slice(&1.5_f64.to_be_bytes());
        crate::codec::write_varint(&mut body, 1);
        round_trip(&cb::UpdateAttributes { body }, |v| {
            let modifier = nth(nth(v, "attributes", 0), "modifiers", 0);
            assert_eq!(str_of(modifier, "operation"), Some("add_multiplied_base"));
        });
        chat_and_recipe_forms(stone);
        round_trip(
            &super::play::serverbound::ContainerClick {
                container_id: 1,
                state_id: 2,
                slot: 3,
                button: 0,
                input: super::play::serverbound::ContainerInput::QuickMove,
                changed: vec![(5, super::play::serverbound::HashedStack { item: None })],
                carried: super::play::serverbound::HashedStack {
                    item: Some(super::play::serverbound::HashedItem {
                        item: i32::from(stone),
                        count: 2,
                        added: vec![(1, 123)],
                        removed: vec![2],
                    }),
                },
            },
            |v| assert_eq!(str_of(v, "input"), Some("quick_move")),
        );
        round_trip(
            &super::configuration::clientbound::UpdateTags {
                registries: vec![RegistryTags {
                    registry: Identifier::vanilla("item"),
                    tags: vec![TagEntries {
                        name: Identifier::vanilla("planks"),
                        entries: VarIntList(vec![i32::from(stone)]),
                    }],
                }],
            },
            |v| {
                let tag = nth(nth(v, "registries", 0), "tags", 0);
                assert_eq!(
                    tag.get("entries"),
                    Some(&Tag::List(hybrid_nbt::List(vec![Tag::String(
                        "minecraft:stone".into()
                    )])))
                );
            },
        );
    }

    #[test]
    fn entity_data_items_have_names() {
        let mut items = vec![0u8, 0, 0x40, 2, 6, 1];
        Component::text("Bob").encode(&mut items);
        items.extend_from_slice(&[6, 20, 5, 0xff]);
        round_trip(
            &cb::SetEntityData {
                entity_id: 3,
                items: crate::types::RawBytes(items),
            },
            |v| {
                let Some(Tag::List(items)) = v.get("items") else {
                    panic!("items")
                };
                let kinds: Vec<_> = items
                    .0
                    .iter()
                    .filter_map(|i| i.as_compound()?.get("type")?.as_str())
                    .collect();
                assert_eq!(kinds, ["byte", "optional_component", "pose"]);
                let pose = items
                    .0
                    .get(2)
                    .and_then(Tag::as_compound)
                    .and_then(|c| c.get("value"));
                assert_eq!(pose.and_then(Tag::as_str), Some("crouching"));
            },
        );
    }

    /// Every packet of the protocol has a value form without wire byte fields, except those
    /// listed with the reason they cannot have one.
    #[test]
    fn every_packet_has_a_value_form() {
        use crate::ids;
        let all = super::all();
        let tables: [(State, Direction, &[&str]); 9] = [
            (
                State::Handshake,
                Direction::Serverbound,
                &ids::handshake::serverbound::NAMES,
            ),
            (
                State::Status,
                Direction::Serverbound,
                &ids::status::serverbound::NAMES,
            ),
            (
                State::Status,
                Direction::Clientbound,
                &ids::status::clientbound::NAMES,
            ),
            (
                State::Login,
                Direction::Serverbound,
                &ids::login::serverbound::NAMES,
            ),
            (
                State::Login,
                Direction::Clientbound,
                &ids::login::clientbound::NAMES,
            ),
            (
                State::Configuration,
                Direction::Serverbound,
                &ids::configuration::serverbound::NAMES,
            ),
            (
                State::Configuration,
                Direction::Clientbound,
                &ids::configuration::clientbound::NAMES,
            ),
            (
                State::Play,
                Direction::Serverbound,
                &ids::play::serverbound::NAMES,
            ),
            (
                State::Play,
                Direction::Clientbound,
                &ids::play::clientbound::NAMES,
            ),
        ];
        let mut wrong = Vec::new();
        for (state, dir, names) in tables {
            for name in names {
                let name = name.trim_start_matches("minecraft:");
                let excused = WITHOUT_VALUE_FORM.iter().any(|(n, _)| *n == name);
                match all
                    .iter()
                    .find(|(s, d, n, _)| *s == state && *d == dir && *n == name)
                {
                    None if !excused => {
                        wrong.push(format!("{state:?} {dir:?} {name}: no value form"));
                    }
                    Some((.., wire)) if !wire.is_empty() && !excused => {
                        wrong.push(format!("{state:?} {dir:?} {name}: wire fields {wire:?}"));
                    }
                    _ => {}
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} packets:\n{}",
            wrong.len(),
            wrong.join("\n")
        );
    }

    /// A value a plugin gets wrong is an error, never a panic or a body the client rejects.
    #[test]
    fn bad_values_are_errors() {
        let names = &InstalledRegistries;
        let id = cb::BlockUpdate::ID;
        let bad = [
            Compound::new(),
            Compound::new()
                .with("pos", Tag::IntArray(vec![1, 2]))
                .with("state", Tag::Int(1)),
            Compound::new()
                .with("pos", Tag::IntArray(vec![1, 2, 3]))
                .with("state", "minecraft:no_such_block"),
            Compound::new()
                .with("pos", Tag::IntArray(vec![1, 2, 3]))
                .with("state", "minecraft:stone[facing=up]"),
        ];
        for value in bad {
            assert!(
                encode_body(State::Play, Direction::Clientbound, id, &value, names).is_err(),
                "{value:?}"
            );
        }
        assert!(
            encode_body(
                State::Play,
                Direction::Clientbound,
                -5,
                &Compound::new(),
                names
            )
            .is_err()
        );
        assert!(decode_body(State::Play, Direction::Clientbound, &[0xff], names).is_err());
    }
}
