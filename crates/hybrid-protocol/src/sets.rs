//! Per-state packet sets: one enum per state and direction with a decoder that dispatches on the
//! packet id. A packet of another state is an unknown id here and ends the connection (SEC-05).

use crate::codec::{Decode, Error, Reader, Result};
use crate::packets::{configuration as cfg, handshake, login, play, status};
use crate::{Bucket, Packet};

macro_rules! packet_set {
    ($(#[$m:meta])* $name:ident { $($variant:ident($ty:ty)),* $(,)? } $(unhandled $unhandled:ident)?) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq)]
        pub enum $name {
            $($variant($ty),)*
            $(
                /// A known packet of this state that the server does not handle yet; dropped.
                $unhandled { id: i32 },
            )?
        }

        impl $name {
            /// Decodes `id` + body; the body must be consumed completely.
            pub fn decode(packet: &[u8]) -> Result<Self> {
                let mut r = Reader::new(packet);
                let id = r.varint()?;
                $(
                    if id == <$ty as Packet>::ID {
                        let p = <$ty as Decode>::decode(&mut r)?;
                        r.finish(id)?;
                        return Ok(Self::$variant(p));
                    }
                )*
                $(
                    if Self::is_known(id) {
                        return Ok(Self::$unhandled { id });
                    }
                )?
                Err(Error::UnknownPacket { id })
            }

            /// Rate-limit bucket and cost (SEC-16).
            pub fn cost(&self) -> (Bucket, u16) {
                match self {
                    $(Self::$variant(_) => (<$ty as Packet>::BUCKET, <$ty as Packet>::COST),)*
                    $(Self::$unhandled { .. } => (Bucket::Default, 1),)?
                }
            }

            /// [`Self::cost`] of an encoded packet (`id` + body) without decoding it.
            pub fn cost_of(packet: &[u8]) -> (Bucket, u16) {
                match Reader::new(packet).varint() {
                    $(Ok(id) if id == <$ty as Packet>::ID => (<$ty as Packet>::BUCKET, <$ty as Packet>::COST),)*
                    _ => (Bucket::Default, 1),
                }
            }

            /// Encodes the packet as `id` + body (empty for unhandled packets).
            pub fn encode_body(&self) -> Vec<u8> {
                match self {
                    $(Self::$variant(p) => crate::frame::encode_body(p),)*
                    $(Self::$unhandled { .. } => Vec::new(),)?
                }
            }

            /// Whether `id` decodes to a packet of its own (not to an unhandled one).
            pub fn decodes(id: i32) -> bool {
                false $(|| id == <$ty as Packet>::ID)*
            }

            /// Vanilla name of the packet, for logs.
            pub fn name(&self) -> &'static str {
                match self {
                    $(Self::$variant(_) => <$ty as Packet>::NAME,)*
                    $(Self::$unhandled { .. } => "unhandled",)?
                }
            }
        }
    };
}

packet_set! {
    /// Serverbound handshake packets.
    ServerboundHandshake { Intention(handshake::Intention) }
}

packet_set! {
    /// Serverbound status packets.
    ServerboundStatus { StatusRequest(status::StatusRequest), PingRequest(status::PingRequest) }
}

packet_set! {
    /// Serverbound login packets.
    ServerboundLogin {
        Hello(login::Hello),
        Key(login::Key),
        CustomQueryAnswer(login::CustomQueryAnswer),
        LoginAcknowledged(login::LoginAcknowledged),
        CookieResponse(login::CookieResponse),
        OptionsApplied(login::OptionsApplied),
    }
}

packet_set! {
    /// Serverbound configuration packets.
    ServerboundConfiguration {
        ClientInformation(cfg::serverbound::ClientInformation),
        CookieResponse(cfg::serverbound::CookieResponse),
        CustomPayload(cfg::serverbound::CustomPayload),
        FinishConfiguration(cfg::serverbound::FinishConfiguration),
        KeepAlive(cfg::serverbound::KeepAlive),
        Pong(cfg::serverbound::Pong),
        ResourcePack(cfg::serverbound::ResourcePack),
        SelectKnownPacks(cfg::serverbound::SelectKnownPacks),
        CustomClickAction(cfg::serverbound::CustomClickAction),
        AcceptCodeOfConduct(cfg::serverbound::AcceptCodeOfConduct),
    }
}

impl ServerboundPlay {
    fn is_known(id: i32) -> bool {
        usize::try_from(id).is_ok_and(|i| i < crate::ids::play::serverbound::NAMES.len())
    }
}

packet_set! {
    /// Serverbound play packets (milestone 1 subset; other known ids decode as `Unhandled`).
    ServerboundPlay {
        AcceptTeleportation(play::serverbound::AcceptTeleportation),
        Attack(play::serverbound::Attack),
        Interact(play::serverbound::Interact),
        MoveVehicle(play::serverbound::MoveVehicle),
        PaddleBoat(play::serverbound::PaddleBoat),
        SpectatorAction(play::serverbound::SpectatorAction),
        ContainerClick(Box<play::serverbound::ContainerClick>),
        ContainerClose(play::serverbound::ContainerClose),
        ContainerButtonClick(play::serverbound::ContainerButtonClick),
        ContainerSlotStateChanged(play::serverbound::ContainerSlotStateChanged),
        RenameItem(play::serverbound::RenameItem),
        SelectTrade(play::serverbound::SelectTrade),
        SetBeacon(play::serverbound::SetBeacon),
        SignUpdate(Box<play::serverbound::SignUpdate>),
        PlaceRecipe(play::serverbound::PlaceRecipe),
        RecipeBookSeenRecipe(play::serverbound::RecipeBookSeenRecipe),
        RecipeBookChangeSettings(play::serverbound::RecipeBookChangeSettings),
        PickItemFromBlock(play::serverbound::PickItemFromBlock),
        PlayerAction(play::serverbound::PlayerActionPacket),
        Punch(play::serverbound::Punch),
        SetCarriedItem(play::serverbound::SetCarriedItem),
        SetCreativeModeSlot(play::serverbound::SetCreativeModeSlot),
        UseItem(play::serverbound::UseItem),
        UseItemOn(play::serverbound::UseItemOn),
        Chat(Box<play::serverbound::Chat>),
        ChatAck(play::serverbound::ChatAck),
        ChatCommand(play::serverbound::ChatCommand),
        ChatCommandSigned(Box<play::serverbound::ChatCommandSigned>),
        ChatSessionUpdate(Box<play::serverbound::ChatSessionUpdate>),
        CommandSuggestion(play::serverbound::CommandSuggestion),
        ClientCommand(play::serverbound::ClientCommand),
        ChunkBatchReceived(play::serverbound::ChunkBatchReceived),
        ClientInformation(play::serverbound::ClientInformation),
        ClientTickEnd(play::serverbound::ClientTickEnd),
        ConfigurationAcknowledged(play::serverbound::ConfigurationAcknowledged),
        CookieResponse(Box<play::serverbound::CookieResponse>),
        CustomClickAction(Box<play::serverbound::CustomClickAction>),
        CustomPayload(Box<play::serverbound::CustomPayload>),
        KeepAlive(play::serverbound::KeepAlive),
        MovePlayerPos(play::serverbound::MovePlayerPos),
        MovePlayerPosRot(play::serverbound::MovePlayerPosRot),
        MovePlayerRot(play::serverbound::MovePlayerRot),
        MovePlayerStatusOnly(play::serverbound::MovePlayerStatusOnly),
        PlayerCommand(play::serverbound::PlayerCommand),
        PlayerInput(play::serverbound::PlayerInput),
        PingRequest(play::serverbound::PingRequest),
        PlayerLoaded(play::serverbound::PlayerLoaded),
        Pong(play::serverbound::Pong),
        ResourcePack(play::serverbound::ResourcePack),
        SeenAdvancements(play::serverbound::SeenAdvancementsPacket),
        SetCommandBlock(play::serverbound::SetCommandBlock),
        SetCommandMinecart(play::serverbound::SetCommandMinecart),
        SetStructureBlock(Box<play::serverbound::SetStructureBlock>),
        SetJigsawBlock(Box<play::serverbound::SetJigsawBlock>),
        JigsawGenerate(play::serverbound::JigsawGenerate),
        SetTestBlock(play::serverbound::SetTestBlock),
        TestInstanceBlockAction(Box<play::serverbound::TestInstanceBlockAction>),
        EditBook(Box<play::serverbound::EditBook>),
        SelectBundleItem(play::serverbound::SelectBundleItem),
        PickItemFromEntity(play::serverbound::PickItemFromEntity),
        PlayerAbilities(play::serverbound::PlayerAbilitiesServerbound),
        ChangeDifficulty(play::serverbound::ChangeDifficultyServerbound),
        LockDifficulty(play::serverbound::LockDifficulty),
        ChangeGameMode(play::serverbound::ChangeGameMode),
        SetGameRule(play::serverbound::SetGameRule),
        BlockEntityTagQuery(play::serverbound::BlockEntityTagQuery),
        EntityTagQuery(play::serverbound::EntityTagQuery),
        TeleportToEntity(play::serverbound::TeleportToEntity),
        DebugSubscriptionRequest(play::serverbound::DebugSubscriptionRequest),
    }
    unhandled Unhandled
}

packet_set! {
    /// Clientbound status packets (for the test client).
    ClientboundStatus { StatusResponse(status::StatusResponse), PongResponse(status::PongResponse) }
}

packet_set! {
    /// Clientbound login packets (for the test client).
    ClientboundLogin {
        LoginDisconnect(login::LoginDisconnect),
        KeyRequest(login::KeyRequest),
        LoginFinished(login::LoginFinished),
        SetupCompression(login::SetupCompression),
        ApplyOptions(login::ApplyOptions),
        CustomQuery(login::CustomQuery),
        CookieRequest(login::CookieRequest),
    }
}

packet_set! {
    /// Clientbound configuration packets (for the test client).
    ClientboundConfiguration {
        CookieRequest(cfg::clientbound::CookieRequest),
        CustomPayload(cfg::clientbound::CustomPayload),
        Disconnect(cfg::clientbound::Disconnect),
        FinishConfiguration(cfg::clientbound::FinishConfiguration),
        KeepAlive(cfg::clientbound::KeepAlive),
        Ping(cfg::clientbound::Ping),
        ResetChat(cfg::clientbound::ResetChat),
        RegistryData(cfg::clientbound::RegistryData),
        StoreCookie(cfg::clientbound::StoreCookie),
        Transfer(cfg::clientbound::Transfer),
        UpdateEnabledFeatures(cfg::clientbound::UpdateEnabledFeatures),
        UpdateTags(cfg::clientbound::UpdateTags),
        SelectKnownPacks(cfg::clientbound::SelectKnownPacks),
        CodeOfConduct(cfg::clientbound::CodeOfConduct),
        ResourcePackPush(cfg::clientbound::ResourcePackPush),
        ServerLinks(cfg::clientbound::ServerLinks),
        CustomReportDetails(cfg::clientbound::CustomReportDetails),
        PostEffects(cfg::clientbound::PostEffects),
        ResourcePackPop(cfg::clientbound::ResourcePackPop),
        ClearDialog(cfg::clientbound::ClearDialog),
        ShowDialog(cfg::clientbound::ShowDialog),
    }
}

impl ClientboundPlay {
    fn is_known(id: i32) -> bool {
        usize::try_from(id).is_ok_and(|i| i < crate::ids::play::clientbound::NAMES.len())
    }
}

packet_set! {
    /// Clientbound play packets of milestone 1 (for the test client); others decode as
    /// `Unhandled`.
    ClientboundPlay {
        AddEntity(play::clientbound::AddEntity),
        AwardStats(play::clientbound::AwardStats),
        BlockChangedAck(play::clientbound::BlockChangedAck),
        BlockDestruction(play::clientbound::BlockDestruction),
        BlockUpdate(play::clientbound::BlockUpdate),
        ContainerSetContent(play::clientbound::ContainerSetContent),
        ContainerSetSlot(play::clientbound::ContainerSetSlot),
        LevelEvent(play::clientbound::LevelEvent),
        SectionBlocksUpdate(play::clientbound::SectionBlocksUpdate),
        SetCursorItem(play::clientbound::SetCursorItem),
        SetEquipment(play::clientbound::SetEquipment),
        SetHeldSlot(play::clientbound::SetHeldSlot),
        SetPlayerInventory(play::clientbound::SetPlayerInventory),
        SwingAnimation(play::clientbound::SwingAnimation),
        TakeItemEntity(play::clientbound::TakeItemEntity),
        BundleDelimiter(play::clientbound::BundleDelimiter),
        ChangeDifficulty(play::clientbound::ChangeDifficulty),
        ChunkBatchFinished(play::clientbound::ChunkBatchFinished),
        ChunkBatchStart(play::clientbound::ChunkBatchStart),
        CommandSuggestions(play::clientbound::CommandSuggestions),
        Commands(play::clientbound::Commands),
        DamageEvent(play::clientbound::DamageEvent),
        Disconnect(play::clientbound::Disconnect),
        DisguisedChat(play::clientbound::DisguisedChat),
        EntityEvent(play::clientbound::EntityEvent),
        EntityPositionSync(play::clientbound::EntityPositionSync),
        ForgetLevelChunk(play::clientbound::ForgetLevelChunk),
        GameEvent(play::clientbound::GameEvent),
        HurtAnimation(play::clientbound::HurtAnimation),
        KeepAlive(play::clientbound::KeepAlive),
        LevelChunkWithLight(play::clientbound::LevelChunkWithLight),
        Login(play::clientbound::Login),
        MoveEntityPos(play::clientbound::MoveEntityPos),
        MoveEntityPosRot(play::clientbound::MoveEntityPosRot),
        MoveEntityRot(play::clientbound::MoveEntityRot),
        PlayerAbilities(play::clientbound::PlayerAbilities),
        PlayerChat(play::clientbound::PlayerChat),
        PlayerCombatKill(play::clientbound::PlayerCombatKill),
        PlayerCombatEnter(play::clientbound::PlayerCombatEnter),
        PlayerCombatEnd(play::clientbound::PlayerCombatEnd),
        SoundEntity(play::clientbound::SoundEntity),
        TeleportEntity(play::clientbound::TeleportEntity),
        AddTransientBlock(play::clientbound::AddTransientBlock),
        PlayerLookAt(play::clientbound::PlayerLookAt),
        PlayerInfoRemove(play::clientbound::PlayerInfoRemove),
        PlayerInfoUpdate(play::clientbound::PlayerInfoUpdate),
        PlayerPosition(play::clientbound::PlayerPosition),
        PongResponse(play::clientbound::PongResponse),
        RemoveEntities(play::clientbound::RemoveEntities),
        Respawn(play::clientbound::Respawn),
        RotateHead(play::clientbound::RotateHead),
        SetChunkCacheCenter(play::clientbound::SetChunkCacheCenter),
        SetDefaultSpawnPosition(play::clientbound::SetDefaultSpawnPosition),
        SetEntityData(play::clientbound::SetEntityData),
        SetEntityMotion(play::clientbound::SetEntityMotion),
        SetExperience(play::clientbound::SetExperience),
        SetHealth(play::clientbound::SetHealth),
        SetTime(play::clientbound::SetTime),
        Sound(play::clientbound::Sound),
        UpdateAdvancements(play::clientbound::UpdateAdvancements),
        UpdateMobEffect(play::clientbound::UpdateMobEffect),
        RemoveMobEffect(play::clientbound::RemoveMobEffect),
        SystemChat(play::clientbound::SystemChat),
        TabList(play::clientbound::TabList),
        OpenBook(play::clientbound::OpenBook),
        MapItemData(play::clientbound::MapItemData),
        Cooldown(play::clientbound::Cooldown),
        Waypoint(play::clientbound::Waypoint),
        ServerData(play::clientbound::ServerData),
        ProjectilePower(play::clientbound::ProjectilePower),
        DebugSample(play::clientbound::DebugSample),
        DebugBlockValue(play::clientbound::DebugBlockValue),
        DebugChunkValue(play::clientbound::DebugChunkValue),
        DebugEntityValue(play::clientbound::DebugEntityValue),
        DebugEvent(play::clientbound::DebugEvent),
        CustomChatCompletions(play::clientbound::CustomChatCompletions),
        DeleteChat(play::clientbound::DeleteChat),
        LowDiskSpaceWarning(play::clientbound::LowDiskSpaceWarning),
        MoveMinecartAlongTrack(play::clientbound::MoveMinecartAlongTrack),
        CustomReportDetails(play::clientbound::CustomReportDetails),
        SetChunkCacheRadius(play::clientbound::SetChunkCacheRadius),
        SetSimulationDistance(play::clientbound::SetSimulationDistance),
        StartConfiguration(play::clientbound::StartConfiguration),
        Ping(play::clientbound::Ping),
        StoreCookie(play::clientbound::StoreCookie),
        CookieRequest(play::clientbound::CookieRequest),
        ResourcePackPop(play::clientbound::ResourcePackPop),
    }
    unhandled Unhandled
}

/// Decodes a clientbound play packet that carries item stacks with the server's own decoders
/// (component values with their 26.4 stream codecs) and checks that it is consumed completely.
/// Other packets pass unchecked. A packet that fails would end the client's connection with
/// "Failed to decode packet": debug builds check every such packet before sending it.
pub fn check_item_packet(body: &[u8]) -> Result<()> {
    use play::clientbound as cb;
    fn check<P: Packet>(r: &mut Reader<'_>) -> Result<()> {
        P::decode(r)?;
        r.finish(P::ID)
    }
    let mut r = Reader::new(body);
    let id = r.varint()?;
    match id {
        cb::SetEquipment::ID => check::<cb::SetEquipment>(&mut r),
        cb::ContainerSetContent::ID => check::<cb::ContainerSetContent>(&mut r),
        cb::ContainerSetSlot::ID => check::<cb::ContainerSetSlot>(&mut r),
        cb::SetCursorItem::ID => check::<cb::SetCursorItem>(&mut r),
        cb::SetPlayerInventory::ID => check::<cb::SetPlayerInventory>(&mut r),
        cb::SetEntityData::ID => check::<cb::SetEntityData>(&mut r),
        cb::MerchantOffers::ID => check::<cb::MerchantOffers>(&mut r),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod coverage {
    use super::*;
    use crate::ids;

    /// Serverbound packets (state, Vanilla name) that the server knowingly does not decode:
    /// dropped as `Unhandled` in `play`, ending the connection in the other states.
    const NOT_DECODED: &[(&str, &str)] = &[];

    /// `decodes` of a packet set.
    type Decodes = fn(i32) -> bool;

    /// A new Vanilla version that adds a serverbound packet fails here until the packet is
    /// decoded (and handled) or listed in [`NOT_DECODED`]; otherwise its clients would be
    /// ignored or disconnected without anyone noticing.
    #[test]
    fn every_serverbound_packet_is_decoded_or_listed() {
        let sets: [(&str, &[&str], Decodes); 5] = [
            (
                "handshake",
                &ids::handshake::serverbound::NAMES,
                ServerboundHandshake::decodes,
            ),
            (
                "status",
                &ids::status::serverbound::NAMES,
                ServerboundStatus::decodes,
            ),
            (
                "login",
                &ids::login::serverbound::NAMES,
                ServerboundLogin::decodes,
            ),
            (
                "configuration",
                &ids::configuration::serverbound::NAMES,
                ServerboundConfiguration::decodes,
            ),
            (
                "play",
                &ids::play::serverbound::NAMES,
                ServerboundPlay::decodes,
            ),
        ];
        let mut wrong = Vec::new();
        for (state, names, decodes) in sets {
            for (id, &name) in names.iter().enumerate() {
                let id = i32::try_from(id).expect("packet id");
                let listed = NOT_DECODED.contains(&(state, name));
                if !decodes(id) && !listed {
                    wrong.push(format!(
                        "not decoded and not listed: (\"{state}\", \"{name}\")"
                    ));
                }
                if decodes(id) && listed {
                    wrong.push(format!("decoded but listed: (\"{state}\", \"{name}\")"));
                }
            }
        }
        for (state, name) in NOT_DECODED {
            let known = sets
                .iter()
                .any(|(s, names, _)| s == state && names.contains(name));
            if !known {
                wrong.push(format!(
                    "listed but not in Vanilla: (\"{state}\", \"{name}\")"
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
