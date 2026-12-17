use hybrid_base::Vec3;
use hybrid_protocol::Packet as _;
use hybrid_protocol::codec::Reader;
use hybrid_protocol::packets::play::clientbound::{Animate, SwingAnimation};

use crate::mob::fam::SpawnReason;
use crate::mob::{Kind, MobData, Tick};
use crate::survival::Effect;

/// A mob's swing is `swing_animation`: `animate` 0 (`WAKE_UP`) on an axolotl made the
/// 26.3 client fail with a `ClassCastException` and drop the connection (#243).
#[test]
fn mob_swings_send_swing_animation_not_animate() {
    let mut level = crate::level::tests::flat_level();
    let mob = MobData::new(Kind::Axolotl, 1);
    let at = Vec3::new(0.5, -60.0, 0.5);
    let id = crate::mob::spawn::add_mob(&mut level, mob, at, 0.0, SpawnReason::Natural);
    let ids = crate::level::mob_env::with_mob_env(&mut level, |level, ents, env, cx| {
        let mut t = Tick {
            level,
            ents,
            env,
            cx,
            id,
        };
        super::swing_for_attack(&mut t);
        super::swing(&mut t, true);
        t.env
            .out
            .iter()
            .filter_map(|e| match e {
                Effect::Tracking { packet, .. } => Reader::new(packet.body()).varint().ok(),
                _ => None,
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(ids, vec![SwingAnimation::ID, SwingAnimation::ID]);
    assert!(!ids.contains(&Animate::ID));
}
