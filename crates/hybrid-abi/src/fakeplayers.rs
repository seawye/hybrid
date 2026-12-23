//! `hybrid.fakeplayers`: players a plugin places itself, without a client (Paper's
//! `PlayerList.placeNewPlayer` with a plugin's own connection, as bot plugins use it). Such a
//! player joins and leaves like any other (saved data, join and quit events, player list,
//! player count) but has no network connection: what the server sends it is dropped, except
//! that its teleports are accepted at once and the motion of its own entity is kept for the
//! plugin ([`FakePlayers::take_packet`]), and its moves come from the plugin as serverbound
//! packets ([`crate::network`]'s `receive`), checked like a client's. A host may leave this
//! interface out.

use super::prelude::*;

decl! {
    types {}
    consts {
        /// Limits of [`FakePlayers`].
        pub mod fake_player_limits: u32 {
            /// The most packets kept for a placed player until the plugin takes them.
            KEPT_PACKETS = 64,
        }
    }
    structs {
        /// A player to place ([`FakePlayers::place`]).
        pub struct FakePlayerSpec {
            /// Size of this record in bytes.
            pub size: u32,
            /// The player's UUID; no player with it may be online.
            pub id: Uuid,
            /// The player's name (1 to 16 characters).
            pub name: Str,
            /// The profile's properties (skin) as a JSON array of `name`, `value` and
            /// `signature`; empty for none.
            pub properties: Str,
            /// Where a player without saved data stands; one with saved data joins where it
            /// left, as on joining.
            pub at: Location,
            /// The client's view distance in chunks; 0 for the server's.
            pub view_distance: i32,
        }
    }
}

interface! {
    /// Players a plugin places itself.
    pub interface FakePlayers = "hybrid.fakeplayers" (1, 1), export hybrid_fakeplayers {
        /// Places a player in its world at once, without the login checks (whitelist, bans,
        /// player limit), like `placeNewPlayer`: when the call returns it is online and in the
        /// world. [`status::DENIED`] when a player with its id is online,
        /// [`status::NOT_LOADED`] when its spawn chunks cannot be loaded. Every context may
        /// call it; another world's owner hands its world over. An event in the middle of its
        /// world's step cannot have the whole world: there the world places the player at the
        /// next phase boundary of its tick (join event then) and the call answers at once;
        /// writes to the player wait behind it.
        fn place(ctx: Ctx, spec: In<FakePlayerSpec>) [host];
        /// Lets a placed player quit at once (`PlayerList.remove`): quit event, saved data,
        /// out of the player list; from an event in the middle of its world's step at the next
        /// phase boundary of the world's tick, behind the writes queued before. [`status::NOT_FOUND`] for a player this interface did not place or
        /// one no longer online.
        fn remove(ctx: Ctx, player: Uuid) [host];
        /// Since 1.1. Takes the oldest packet body the server sent a placed player that its
        /// client would act on itself: the motion of its own entity (`set_entity_motion` of a
        /// hit, knockback or `setVelocity`, `add_entity_motion` of an explosion), which Paper
        /// hands to the plugin's connection. Writes nothing when none is left; at most
        /// [`fake_player_limits::KEPT_PACKETS`] are kept, the oldest go first.
        /// [`status::NOT_FOUND`] for a player this interface did not place or one no longer
        /// online. Every context may call it.
        fn take_packet(ctx: Ctx, player: Uuid) -> Bytes [host];
    }
}
unit!(FakePlayers);
