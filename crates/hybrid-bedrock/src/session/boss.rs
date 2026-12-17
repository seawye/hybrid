//! Java boss bars (`boss_event`): Bedrock only shows bars of actors, so each bar is carried by
//! an invisible, tiny actor below the player.

use hybrid_protocol::codec::Reader as JReader;

use super::{Session, f3};
use crate::entity;
use crate::packets::{self as bp, id, meta};

/// Runtime ids of boss bar actors start here (far above Java entity ids).
const BOSS_BASE: i64 = 0x7f00_0000;

impl Session {
    pub(super) fn java_boss(&mut self, r: &mut JReader<'_>) {
        let language = std::sync::Arc::clone(&self.shared.config.language);
        let (Ok(uuid), Ok(op)) = (r.u128(), r.varint()) else {
            return;
        };
        let Some(w) = &mut self.world else {
            return;
        };
        match op {
            0 => {
                let Ok(title) = entity::component(r).map(|c| crate::text::render(&c, &language))
                else {
                    return;
                };
                let (Ok(health), Ok(colour)) = (r.f32(), r.varint()) else {
                    return;
                };
                if w.bosses.len() >= 16 && !w.bosses.contains_key(&uuid) {
                    return;
                }
                w.next_boss = w.next_boss.wrapping_add(1);
                let entity = BOSS_BASE.saturating_add(i64::from(w.next_boss & 0xffff));
                // Java white (6) is Bedrock white (7); 6 is Bedrock's rebecca purple.
                let colour = match colour.clamp(0, 6) {
                    6 => 7,
                    c => u8::try_from(c).unwrap_or(0),
                };
                w.bosses
                    .insert(uuid, (entity, title.clone(), health, colour));
                // An invisible, tiny actor carries the bar (Bedrock shows bars of actors).
                let below = [w.pos[0], w.pos[1] - 10.0, w.pos[2]];
                let m = bp::Metadata::default()
                    .long(meta::FLAGS, 1i64.wrapping_shl(meta::FLAG_INVISIBLE))
                    .float(meta::SCALE, 0.0)
                    .float(meta::WIDTH, 0.0)
                    .float(meta::HEIGHT, 0.0);
                let body = bp::add_actor(
                    self.version,
                    entity,
                    "minecraft:creeper",
                    f3(below),
                    [0.0; 3],
                    0.0,
                    0.0,
                    0.0,
                    &m,
                );
                self.send(id::ADD_ACTOR, &body);
                self.send(
                    id::BOSS_EVENT,
                    &bp::boss_event(entity, 0, &title, health, colour, self.version),
                );
            }
            1 => {
                if let Some((entity, ..)) = w.bosses.remove(&uuid) {
                    self.send(
                        id::BOSS_EVENT,
                        &bp::boss_event(entity, 2, "", 0.0, 0, self.version),
                    );
                    self.send(id::REMOVE_ACTOR, &bp::remove_actor(entity));
                }
            }
            2 | 3 => {
                let Some(b) = w.bosses.get_mut(&uuid) else {
                    return;
                };
                let event = if op == 2 {
                    let Ok(h) = r.f32() else {
                        return;
                    };
                    b.2 = h;
                    4
                } else {
                    let Ok(t) = entity::component(r).map(|c| crate::text::render(&c, &language))
                    else {
                        return;
                    };
                    b.1 = t;
                    5
                };
                let (entity, title, health, colour) = b.clone();
                self.send(
                    id::BOSS_EVENT,
                    &bp::boss_event(entity, event, &title, health, colour, self.version),
                );
            }
            _ => {}
        }
    }
}
