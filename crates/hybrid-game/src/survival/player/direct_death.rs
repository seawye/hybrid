//! A plugin's `setHealth(0)` of a player: `die(generic)` without a hurt, and the sounds a
//! player makes for the others.

use hybrid_base::Vec3;

use super::{Env, HurtStage, HurtTail, PlayerHurt};
use crate::output::play_sound;
use crate::state::damage::DamageSource;
use hybrid_protocol::packets::play::clientbound::SoundSource;

impl PlayerHurt {
    /// The player `uuid` dies of `source` at once (`ServerPlayer.die`): no damage, no death
    /// protection and no death sound; the plugins see its death and drops events.
    pub fn die(uuid: u128, source: DamageSource) -> Self {
        PlayerHurt {
            uuid,
            source,
            attackers: (None, None),
            names: crate::survival::combat::SourceNames::default(),
            stage: HurtStage::Totem {
                tail: HurtTail {
                    damage: 0.0,
                    blocked_amount: 0.0,
                },
                took_full: false,
                hand: None,
                revive: false,
            },
            direct: true,
            reductions: crate::hooks::DamageReductions::default(),
        }
    }
}

/// `Player.playSound`: heard by everyone near except the player itself (its client plays it).
/// A player's voice pitch is constant (`Player.getVoicePitch`): no draws.
pub(super) fn player_sound(
    env: &mut Env<'_>,
    except: hybrid_world::entity::EntityId,
    pos: Vec3,
    sound: &str,
) {
    let seed = crate::output::sound_seed(env.seeds);
    play_sound(
        env.out,
        Some(except),
        pos,
        sound,
        SoundSource::Players,
        1.0,
        1.0,
        seed,
    );
}
