//! The entity properties of mobs: kept up to date with the Java entity data, equipment and
//! events they come from. Looks that follow from jukeboxes and thunderstorms.

use super::super::{Kind, Session, World};
use super::java_type_name;
use crate::looks;
use crate::packets::{self as bp, id};
use crate::properties::{self, Mob, State};
use hybrid_platform::time::{Duration, Instant};

/// How long a gesture is sent: the client plays its animation to the end anyway and must see
/// the end before the next one (a creaking may sway every 8 ticks).
const GESTURE: Duration = Duration::from_millis(300);

impl Session {
    /// The mob of a Java entity type if this client knows properties of it.
    pub(super) fn property_mob(&self, java_name: &str) -> Option<&'static Mob> {
        properties::mob(java_name).filter(|m| m.known(self.version))
    }

    /// Sends the entity properties of an entity if they changed.
    pub(super) fn update_properties(&mut self, java: i32) {
        let Some(e) = self
            .world
            .as_ref()
            .and_then(|w| w.entities.get(&java))
            .filter(|e| e.kind == Kind::Actor)
        else {
            return;
        };
        let Some(mob) = self.property_mob(java_type_name(e.java_type)) else {
            return;
        };
        let values = mob.values(&State {
            data: e.mob_data,
            equipment: self.equipment.get(&java).map_or(&[], |e| e.as_slice()),
            gesture: e.gesture,
        });
        if values == e.properties {
            return;
        }
        if let Some(e) = self.world.as_mut().and_then(|w| w.entities.get_mut(&java)) {
            e.properties = values;
        }
        let m = bp::Metadata::default().properties(mob, &values);
        let runtime = self.actor(java);
        self.send(id::SET_ACTOR_DATA, &bp::set_actor_data(runtime, &m));
    }

    /// Shows the gesture an entity event starts.
    pub(super) fn show_gesture(&mut self, java: i32) {
        self.gestures.retain(|(_, e)| *e != java);
        if let Some(end) = hybrid_platform::time::now().checked_add(GESTURE) {
            self.gestures.push((end, java));
            self.set_gesture(java, true);
        }
    }

    /// The parrots near a jukebox that starts to play dance.
    pub(super) fn parrots_dance(&mut self, jukebox: [i32; 3]) {
        for java in self.mobs_reading(looks::JUKEBOX) {
            if self.hears(java, jukebox) {
                self.dancers.retain(|(e, _)| *e != java);
                self.dancers.push((java, jukebox));
                self.change_look(java, &[(looks::JUKEBOX, 1)]);
            }
        }
    }

    /// `Parrot.aiStep`: whether a parrot is near a jukebox that plays.
    fn hears(&self, parrot: i32, jukebox: [i32; 3]) -> bool {
        let entities = self.world.as_ref().map(|w| &w.entities);
        self.records.contains_key(&jukebox)
            && entities.and_then(|e| e.get(&parrot)).is_some_and(|e| {
                let to = e.pos.iter().zip(jukebox);
                let d: f64 = to.map(|(p, j)| (f64::from(j) + 0.5 - p).powi(2)).sum();
                d < 3.46 * 3.46
            })
    }

    /// Stops the parrots that left their jukebox or whose song is over.
    pub(crate) fn expire_dances(&mut self) {
        while let Some(i) = self.dancers.iter().position(|(e, j)| !self.hears(*e, *j)) {
            let (parrot, _) = self.dancers.remove(i);
            self.change_look(parrot, &[(looks::JUKEBOX, 0)]);
        }
    }

    /// Sets the rain or thunder level.
    pub(super) fn storm_level(&mut self, set: impl FnOnce(&mut World)) {
        let Some(w) = &mut self.world else {
            return;
        };
        let before = w.thunders();
        set(w);
        let now = w.thunders();
        if now != before {
            for java in self.mobs_reading(looks::THUNDER) {
                self.change_look(java, &[(looks::THUNDER, i32::from(now))]);
            }
        }
    }

    fn set_gesture(&mut self, java: i32, shows: bool) {
        if let Some(e) = self.world.as_mut().and_then(|w| w.entities.get_mut(&java)) {
            e.gesture = shows;
        }
        self.update_properties(java);
    }

    /// Ends the gestures whose time is over.
    pub(crate) fn expire_gestures(&mut self, now: Instant) {
        while let Some(i) = self.gestures.iter().position(|(end, _)| *end <= now) {
            let (_, java) = self.gestures.remove(i);
            self.set_gesture(java, false);
        }
    }
}
