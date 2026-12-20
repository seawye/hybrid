//! Generated from the ABI's definition of the block actions by `tests/generated.rs`: do not edit.

#![allow(clippy::doc_markdown, reason = "the documentation is the definition's")]

use hybrid_abi::blocks::block_action;

crate::props::action_constructors! {
    impl BlockAction;
    /// A jukebox with a disc starts its song from the beginning
    /// (`JukeboxSongPlayer.play`). Writes whether it started (false without a disc or
    /// while it plays).
    jukebox_start = block_action::JUKEBOX_START;
    /// A jukebox drops its disc as `popOutTheItem` and stops. Writes whether it had
    /// one.
    jukebox_eject = block_action::JUKEBOX_EJECT;
    /// A decorated pot wobbles (`wobble`: the block event, no sound): `arg` 0
    /// positive (a hit it took), 1 negative (it is full). Writes true.
    pot_wobble = block_action::POT_WOBBLE;
    /// A sculk catalyst blooms as after a death near it: `charges` at `at` go to its
    /// sculk spreader (`SculkSpreader.addCursors`) and it sends the bloom block event.
    /// Writes true.
    catalyst_bloom = block_action::CATALYST_BLOOM;
    /// A sculk shrieker tries to shriek as on a vibration of the player `target` (nil:
    /// none; `tryShriek`, the warning level included). Writes true.
    shrieker_shriek = block_action::SHRIEKER_SHRIEK;
    /// A creaking heart spawns its creaking as at night (`spawnProtector`). Writes the
    /// creaking's UUID, none when none could spawn.
    creaking_heart_spawn = block_action::CREAKING_HEART_SPAWN;
    /// A creaking heart spreads resin once (`spreadResin`, the block events included).
    /// Writes where the resin went as a `value_tag::VEC3` block position, none when
    /// nowhere.
    creaking_heart_spread = block_action::CREAKING_HEART_SPREAD;
    /// Since 1.12. Break as player `target` now. Writes whether removal succeeded.
    /// Requires exclusive access to both the player and the loaded block.
    break_as_player = block_action::BREAK_AS_PLAYER;
}
