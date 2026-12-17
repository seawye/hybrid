//! `hybrid.bedrock`: players who joined through the server's Bedrock frontend: their
//! identity and forms. The interface is there even without the frontend; its functions then
//! answer [`status::NOT_FOUND`] for every player.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Limits of forms.
        pub mod form_limits: u32 {
            /// The longest form JSON `send_form` takes, in bytes.
            MAX_FORM_JSON = 1 << 18,
        }
    }
    structs {
        /// What the Bedrock frontend knows about a player (`player`).
        pub struct BedrockPlayer {
            /// Size of this record in bytes.
            pub size: u32,
            /// The Xbox user id; empty when not authenticated.
            pub xuid: Str,
            /// The gamertag.
            pub username: Str,
            /// The name the player has on the Java side.
            pub java_name: Str,
            /// The game version, e.g. `1.26.60`.
            pub version: Str,
            /// The language, e.g. `en_US`.
            pub language: Str,
            /// The device model.
            pub device_model: Str,
            /// The client's `DeviceOS` number.
            pub device_os: i32,
            /// The client's `UIProfile` number.
            pub ui_profile: i32,
            /// The client's `CurrentInputMode` number.
            pub input_mode: i32,
        }
    }
}

interface! {
    /// Bedrock players and forms.
    pub interface Bedrock = "hybrid.bedrock" (1, 0), export hybrid_bedrock {
        /// What the frontend knows about a player who joined through it (one element);
        /// [`status::NOT_FOUND`] for a Java player or one not online. From any thread.
        fn player(plugin: PluginId, player: Uuid) -> Each<BedrockPlayer> [global];
        /// Sends a form (its JSON as the Bedrock form protocol defines it, with `type` `form`,
        /// `modal` or `custom_form`, at most [`form_limits::MAX_FORM_JSON`] bytes) and writes
        /// its id; the answer comes as the event `BEDROCK_FORM_RESPONSE`.
        /// [`status::NOT_FOUND`] for a Java player, [`status::INVALID_ARGUMENT`] for invalid
        /// JSON, [`status::LIMIT`] when the player has too many open forms. From any thread.
        fn send_form(plugin: PluginId, player: Uuid, json: Str) -> u32 [global];
    }
}

unit!(Bedrock);
