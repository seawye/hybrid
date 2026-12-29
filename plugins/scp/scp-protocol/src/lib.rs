//! Shared deterministic binary wire protocol for «SCP: Am I Alive?».
//!
//! All multi-byte numbers and IEEE-754 floats are encoded big-endian; string and list lengths
//! use unsigned LEB128 `VarInt`. Every `decode*` call is strictly bounded and panic-free.

pub mod codec;
pub mod messages;
pub mod types;

pub use codec::{WireError, WireReader, WireWriter};
pub use messages::{
    AssetsMsg, CommsMsg, Direction, EntityMsg, FacilityMsg, HandshakeMsg, Header, HudMsg, ItemsMsg,
    MAX_OVERRIDE_KEY_STR, MAX_OVERRIDE_VAL_STR, MAX_OVERRIDES_LIST, MAX_PACK_ID_STR,
    MAX_REASON_STR, MAX_SPEAKER_STR, MAX_SPEAKERS_LIST, MAX_SUBTITLE_STR, MAX_TITLE_STR,
    MAX_VERSION_STR, RoleMsg, ScpPacket,
};
pub use types::{
    CLIENTBOUND_MAX_BYTES, Faction, HEADER_LEN, MAGIC, RadioChannel, RoleId, RoundPhase,
    SCHEMA_VERSION, SERVERBOUND_MAX_BYTES, ScpItemKind, ScpKind, ScreenEffectKind, WarheadAction,
    WarheadStatus, ZoneId, channels, features,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn handshake_and_role_packets() -> Vec<ScpPacket> {
        vec![
            ScpPacket::Handshake(HandshakeMsg::ServerHello {
                protocol_major: 1,
                protocol_minor: 2,
                min_client_minor: 0,
                server_version: "0.1.0-scp.1".to_owned(),
                required_features: features::ALL_BASELINE,
                optional_features: features::ASSETS,
                asset_manifest_sha256: [0xAB; 32],
                enforce_scp_client: true,
                allow_play_handshake_fallback: false,
            }),
            ScpPacket::Handshake(HandshakeMsg::ClientHello {
                protocol_major: 1,
                protocol_minor: 2,
                client_version: "0.1.0-client".to_owned(),
                supported_features: features::ALL_BASELINE,
                asset_manifest_sha256: [0xCD; 32],
            }),
            ScpPacket::Handshake(HandshakeMsg::ServerAccept {
                negotiated_features: features::ALL_BASELINE,
                session_id: 0x0102_0304_0506_0708,
                server_tick_rate: 20,
            }),
            ScpPacket::Handshake(HandshakeMsg::ProtocolReject {
                code: 4001,
                reason: "Client version too old".to_owned(),
            }),
            ScpPacket::Role(RoleMsg::RoleAssign {
                player_uuid: [0x11; 16],
                role_id: RoleId::MtfCaptain,
                faction: Faction::Mtf,
                max_hp: 120.0,
                stamina_max: 100.0,
                clearance_level: 3,
                respawn_wave_secs: 180,
            }),
            ScpPacket::Role(RoleMsg::RoundState {
                phase: RoundPhase::ActiveRound,
                elapsed_secs: 145,
                remaining_secs: 755,
                warhead_state: WarheadStatus::Armed,
                survivors_by_faction: [3, 2, 5, 1, 4],
            }),
        ]
    }

    fn entity_and_hud_packets() -> Vec<ScpPacket> {
        vec![
            ScpPacket::Entity(EntityMsg::ScpEntitySpawn {
                entity_uuid: [0x22; 16],
                scp_kind: ScpKind::Scp173,
                x: 12.5,
                y: 64.0,
                z: -48.25,
                yaw: 90.0,
                pitch: -12.5,
            }),
            ScpPacket::Entity(EntityMsg::ScpEntityState {
                entity_uuid: [0x33; 16],
                state: 2,
                anim_id: 4,
                rage_pct: 0.75,
                x: 1.0,
                y: 2.0,
                z: 3.0,
                yaw: 180.0,
            }),
            ScpPacket::Entity(EntityMsg::ScpEntityDespawn {
                entity_uuid: [0x44; 16],
            }),
            ScpPacket::Entity(EntityMsg::AcousticBlip {
                x: -10.5,
                y: 65.0,
                z: 24.75,
                intensity: 0.9,
                kind: 2,
            }),
            ScpPacket::Entity(EntityMsg::BlinkReport {
                blinking: true,
                blink_remaining_ms: 320,
            }),
            ScpPacket::Entity(EntityMsg::LookAtReport {
                target_entity: [0x55; 16],
                angle_cos: 0.92,
            }),
            ScpPacket::Hud(HudMsg::HudState {
                hp: 85.5,
                max_hp: 100.0,
                stamina: 44.0,
                stamina_max: 100.0,
                blink_ms: 2100,
                blink_max_ms: 3800,
                clearance_level: 2,
                zone_id: ZoneId::HeavyContainment,
                prompt_code: 3,
                prompt_arg: 1,
            }),
            ScpPacket::Hud(HudMsg::AlertBanner {
                severity: 2,
                duration_ms: 4500,
                title: "ALPHA WARHEAD".to_owned(),
                subtitle: "Detonation in T-90 seconds".to_owned(),
            }),
            ScpPacket::Hud(HudMsg::ScreenEffect {
                kind: ScreenEffectKind::Scp096Panic,
                intensity: 0.85,
                duration_ms: 1500,
            }),
        ]
    }

    fn facility_comms_items_assets_packets() -> Vec<ScpPacket> {
        vec![
            ScpPacket::Facility(FacilityMsg::ZoneSync {
                zone_id: ZoneId::LightContainment,
                blackout: true,
                lockdown: false,
                decontamination_secs: 420,
            }),
            ScpPacket::Facility(FacilityMsg::DoorState {
                x: 10,
                y: 64,
                z: -20,
                open: false,
                locked: true,
                required_clearance: 4,
            }),
            ScpPacket::Facility(FacilityMsg::TeslaState {
                id: 7,
                active: true,
                shocking: true,
            }),
            ScpPacket::Facility(FacilityMsg::ElevatorState {
                id: 2,
                floor: 1,
                moving: true,
            }),
            ScpPacket::Facility(FacilityMsg::WarheadState {
                armed: true,
                detonating: true,
                remaining_secs: 45,
                detonated: false,
            }),
            ScpPacket::Facility(FacilityMsg::DoorInteract {
                x: 10,
                y: 64,
                z: -20,
                keycard_slot: 3,
            }),
            ScpPacket::Facility(FacilityMsg::IntercomAction { active: true }),
            ScpPacket::Facility(FacilityMsg::WarheadSwitch {
                action: WarheadAction::StartDetonation,
            }),
            ScpPacket::Comms(CommsMsg::RadioState {
                enabled: true,
                channel: RadioChannel::Long,
                battery_pct: 78,
                active_speakers: vec!["NineTailedFox-1".to_owned(), "Guard-4".to_owned()],
            }),
            ScpPacket::Comms(CommsMsg::IntercomBroadcast {
                speaker_name: "MTF-Captain".to_owned(),
                remaining_ms: 12000,
            }),
            ScpPacket::Comms(CommsMsg::RadioControl {
                power: true,
                channel: RadioChannel::Ultra,
                ptt_mode: 1,
            }),
            ScpPacket::Items(ItemsMsg::ItemActionResult {
                item_kind: ScpItemKind::Medkit,
                cooldown_ms: 3500,
                charges: 1,
                active_effect: 2,
            }),
            ScpPacket::Items(ItemsMsg::UseScpItem {
                slot: 4,
                item_kind: ScpItemKind::Keycard,
                target_pos: Some([12, 64, -8]),
                target_entity: None,
            }),
            ScpPacket::Items(ItemsMsg::UseScpItem {
                slot: 0,
                item_kind: ScpItemKind::MicroHid,
                target_pos: None,
                target_entity: Some([0x77; 16]),
            }),
            ScpPacket::Assets(AssetsMsg::AssetSync {
                pack_id: "scp-core-assets".to_owned(),
                sha256: [0x99; 32],
                optional: false,
                overrides: vec![
                    ("scp:173".to_owned(), "models/scp173.obj".to_owned()),
                    ("scp:096".to_owned(), "models/scp096.obj".to_owned()),
                ],
            }),
        ]
    }

    fn round_trip_all_packets() -> Vec<ScpPacket> {
        let mut all = handshake_and_role_packets();
        all.extend(entity_and_hud_packets());
        all.extend(facility_comms_items_assets_packets());
        all
    }

    #[test]
    fn round_trip_every_packet_and_reject_truncation() {
        for (idx, packet) in round_trip_all_packets().into_iter().enumerate() {
            let seq = u32::try_from(idx + 1).expect("seq fits u32");
            let encoded = packet.encode(seq).expect("encode succeeds");
            assert_eq!(&encoded[0..2], &MAGIC.to_be_bytes());
            assert_eq!(&encoded[2..4], &SCHEMA_VERSION.to_be_bytes());
            assert_eq!(encoded[4], packet.msg_type());
            assert_eq!(&encoded[5..9], &seq.to_be_bytes());

            let (decoded_seq, decoded) =
                ScpPacket::decode(packet.channel(), &encoded).expect("decode succeeds");
            assert_eq!(decoded_seq, seq);
            assert_eq!(decoded, packet);

            // Every truncated prefix must fail cleanly without panicking.
            for cut in 0..encoded.len() {
                let err = ScpPacket::decode(packet.channel(), &encoded[..cut])
                    .expect_err("truncated buffer must fail");
                assert_eq!(err, WireError::UnexpectedEof);
            }

            // Any trailing byte must fail cleanly.
            let mut with_trailing = encoded.clone();
            with_trailing.push(0x00);
            let err = ScpPacket::decode(packet.channel(), &with_trailing)
                .expect_err("trailing byte must fail");
            assert_eq!(err, WireError::TrailingBytes(1));
        }
    }

    #[test]
    fn rejects_bad_header_bool_enum_and_utf8() {
        let valid = ScpPacket::Facility(FacilityMsg::IntercomAction { active: true })
            .encode(42)
            .expect("encode");

        let mut bad_magic = valid.clone();
        bad_magic[0] = 0x00;
        assert!(matches!(
            ScpPacket::decode(channels::FACILITY, &bad_magic),
            Err(WireError::BadMagic(_))
        ));

        let mut bad_schema = valid.clone();
        bad_schema[3] = 99;
        assert_eq!(
            ScpPacket::decode(channels::FACILITY, &bad_schema),
            Err(WireError::UnsupportedSchema(99))
        );

        let mut bad_type = valid.clone();
        bad_type[4] = 0xFE;
        assert_eq!(
            ScpPacket::decode(channels::FACILITY, &bad_type),
            Err(WireError::UnknownMessageType {
                channel: channels::FACILITY,
                msg_type: 0xFE
            })
        );

        let mut bad_bool = valid;
        bad_bool[9] = 2;
        assert_eq!(
            ScpPacket::decode(channels::FACILITY, &bad_bool),
            Err(WireError::InvalidBool(2))
        );

        assert_eq!(
            ScpPacket::decode("unknown:chan", &[0x53, 0x43, 0, 1, 1, 0, 0, 0, 0]),
            Err(WireError::UnknownChannel("unknown:chan".to_owned()))
        );

        // Invalid UTF-8 in ProtocolReject reason
        let mut w = WireWriter::with_capacity(32);
        w.write_u16(MAGIC);
        w.write_u16(SCHEMA_VERSION);
        w.write_u8(0x04);
        w.write_u32(1);
        w.write_u16(500);
        w.write_var_u32(2);
        w.write_u8(0xFF);
        w.write_u8(0xFE);
        assert_eq!(
            ScpPacket::decode(channels::HANDSHAKE, w.as_slice()),
            Err(WireError::InvalidUtf8)
        );
    }

    #[test]
    fn enforces_string_list_and_serverbound_bounds() {
        let too_long_version = "x".repeat(MAX_VERSION_STR + 1);
        let pkt = ScpPacket::Handshake(HandshakeMsg::ClientHello {
            protocol_major: 1,
            protocol_minor: 0,
            client_version: too_long_version,
            supported_features: features::ROLES,
            asset_manifest_sha256: [0; 32],
        });
        assert!(matches!(
            pkt.encode(1),
            Err(WireError::LengthLimitExceeded {
                field: "client_version",
                ..
            })
        ));

        let too_many_speakers: Vec<String> =
            (0..=MAX_SPEAKERS_LIST).map(|i| format!("P{i}")).collect();
        let pkt = ScpPacket::Comms(CommsMsg::RadioState {
            enabled: true,
            channel: RadioChannel::Short,
            battery_pct: 50,
            active_speakers: too_many_speakers,
        });
        assert!(matches!(
            pkt.encode(1),
            Err(WireError::LengthLimitExceeded {
                field: "active_speakers",
                ..
            })
        ));

        // Craft malformed VarInt (> 5 bytes)
        let mut buf = vec![0x53, 0x43, 0, 1, 0x04, 0, 0, 0, 1, 0, 1];
        buf.extend_from_slice(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x01]);
        assert_eq!(
            ScpPacket::decode(channels::HANDSHAKE, &buf),
            Err(WireError::MalformedVarInt)
        );

        // Serverbound max limit check
        let oversized = vec![0u8; SERVERBOUND_MAX_BYTES + 1];
        assert!(matches!(
            ScpPacket::decode_serverbound(channels::ITEMS, &oversized),
            Err(WireError::PayloadTooLarge { .. })
        ));
    }

    #[test]
    fn wire_golden_bytes_header_and_varint() {
        let pkt = ScpPacket::Entity(EntityMsg::BlinkReport {
            blinking: true,
            blink_remaining_ms: 0x012C, // 300 ms
        });
        let bytes = pkt.encode(0x0000_0007).expect("encode");
        assert_eq!(
            bytes,
            vec![
                0x53, 0x43, 0x00, 0x01, 0x10, 0x00, 0x00, 0x00, 0x07, 0x01, 0x01, 0x2C
            ]
        );
    }

    fn canonical_vectors() -> Vec<(&'static str, ScpPacket)> {
        vec![
            (
                "ServerHello",
                ScpPacket::Handshake(HandshakeMsg::ServerHello {
                    protocol_major: 1,
                    protocol_minor: 0,
                    min_client_minor: 0,
                    server_version: "0.1.0-scp.1".to_owned(),
                    required_features: features::ALL_BASELINE,
                    optional_features: 0,
                    asset_manifest_sha256: [0x11; 32],
                    enforce_scp_client: true,
                    allow_play_handshake_fallback: false,
                }),
            ),
            (
                "ClientHello",
                ScpPacket::Handshake(HandshakeMsg::ClientHello {
                    protocol_major: 1,
                    protocol_minor: 0,
                    client_version: "0.1.0-client".to_owned(),
                    supported_features: features::ALL_BASELINE,
                    asset_manifest_sha256: [0x11; 32],
                }),
            ),
            (
                "ServerAccept",
                ScpPacket::Handshake(HandshakeMsg::ServerAccept {
                    negotiated_features: features::ALL_BASELINE,
                    session_id: 0x0102_0304_0506_0708,
                    server_tick_rate: 20,
                }),
            ),
            (
                "ProtocolReject",
                ScpPacket::Handshake(HandshakeMsg::ProtocolReject {
                    code: 4001,
                    reason: "Incompatible SCP protocol".to_owned(),
                }),
            ),
            (
                "RoleAssign",
                ScpPacket::Role(RoleMsg::RoleAssign {
                    player_uuid: [0xAA; 16],
                    role_id: RoleId::MtfCaptain,
                    faction: Faction::Mtf,
                    max_hp: 130.0,
                    stamina_max: 120.0,
                    clearance_level: 4,
                    respawn_wave_secs: 120,
                }),
            ),
            (
                "HudState",
                ScpPacket::Hud(HudMsg::HudState {
                    hp: 85.5,
                    max_hp: 100.0,
                    stamina: 72.25,
                    stamina_max: 100.0,
                    blink_ms: 2100,
                    blink_max_ms: 3800,
                    clearance_level: 2,
                    zone_id: ZoneId::HeavyContainment,
                    prompt_code: 3,
                    prompt_arg: 1,
                }),
            ),
            (
                "ScpEntityState",
                ScpPacket::Entity(EntityMsg::ScpEntityState {
                    entity_uuid: [0x17; 16],
                    state: 1,
                    anim_id: 2,
                    rage_pct: 0.75,
                    x: 12.5,
                    y: 32.0,
                    z: -48.25,
                    yaw: 90.0,
                }),
            ),
            (
                "DoorInteract",
                ScpPacket::Facility(FacilityMsg::DoorInteract {
                    x: 13,
                    y: 16,
                    z: 6,
                    keycard_slot: 2,
                }),
            ),
            (
                "UseScpItem",
                ScpPacket::Items(ItemsMsg::UseScpItem {
                    slot: 0,
                    item_kind: ScpItemKind::Medkit,
                    target_pos: Some([10, 32, -4]),
                    target_entity: Some([0x22; 16]),
                }),
            ),
            (
                "RadioState",
                ScpPacket::Comms(CommsMsg::RadioState {
                    enabled: true,
                    channel: RadioChannel::Long,
                    battery_pct: 78,
                    active_speakers: vec!["MTF-1".to_owned(), "Guard-2".to_owned()],
                }),
            ),
            (
                "AssetSync",
                ScpPacket::Assets(AssetsMsg::AssetSync {
                    pack_id: "scp-core-assets".to_owned(),
                    sha256: [0x99; 32],
                    optional: false,
                    overrides: vec![("scp:173".to_owned(), "models/scp173.obj".to_owned())],
                }),
            ),
        ]
    }

    fn to_hex(bytes: &[u8]) -> String {
        use std::fmt::Write as _;
        let mut out = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            let _ = write!(out, "{b:02x}");
        }
        out
    }

    #[test]
    fn phase6_canonical_wire_vectors() {
        let vectors = canonical_vectors();
        assert_eq!(vectors.len(), 11);
        for (name, pkt) in vectors {
            let encoded = pkt.encode(1).expect("encode canonical vector");
            let (seq, decoded) = ScpPacket::decode(pkt.channel(), &encoded).expect("decode vector");
            assert_eq!(seq, 1);
            assert_eq!(decoded, pkt);
            let hex = to_hex(&encoded);
            println!(
                "VECTOR {name} channel={} msg_type=0x{:02x} seq=1 len={} hex={hex}",
                pkt.channel(),
                pkt.msg_type(),
                encoded.len()
            );
        }
    }

    #[test]
    fn phase6_codec_throughput_benchmark() {
        use std::hint::black_box;
        use std::time::Instant;

        const ITERATIONS: usize = 5_000;
        let vectors = canonical_vectors();
        let mut encoded_samples = Vec::with_capacity(vectors.len());
        for (name, pkt) in &vectors {
            encoded_samples.push((*name, pkt.channel(), pkt.encode(1).expect("encode")));
        }

        let enc_start = Instant::now();
        let mut total_bytes = 0usize;
        for i in 0..ITERATIONS {
            let seq = u32::try_from(i + 1).expect("seq");
            for (_, pkt) in &vectors {
                let buf = pkt.encode(black_box(seq)).expect("encode");
                total_bytes += black_box(buf.len());
            }
        }
        let enc_elapsed = enc_start.elapsed();

        let dec_start = Instant::now();
        let mut decoded_count = 0usize;
        for _ in 0..ITERATIONS {
            for (_, ch, raw) in &encoded_samples {
                let (_, pkt) = ScpPacket::decode(black_box(ch), black_box(raw)).expect("decode");
                black_box(&pkt);
                decoded_count += 1;
            }
        }
        let dec_elapsed = dec_start.elapsed();

        let total_ops = ITERATIONS * vectors.len();
        assert_eq!(decoded_count, total_ops);
        assert!(total_bytes > 0);
        #[allow(clippy::cast_precision_loss, reason = "benchmark display calculation")]
        let enc_ops_sec = (total_ops as f64) / enc_elapsed.as_secs_f64().max(1e-9);
        #[allow(clippy::cast_precision_loss, reason = "benchmark display calculation")]
        let dec_ops_sec = (total_ops as f64) / dec_elapsed.as_secs_f64().max(1e-9);
        println!(
            "BENCH scp-protocol encode_ops={total_ops} elapsed_ms={:.3} throughput_ops_sec={enc_ops_sec:.0}",
            enc_elapsed.as_secs_f64() * 1000.0
        );
        println!(
            "BENCH scp-protocol decode_ops={total_ops} elapsed_ms={:.3} throughput_ops_sec={dec_ops_sec:.0}",
            dec_elapsed.as_secs_f64() * 1000.0
        );
    }
}
