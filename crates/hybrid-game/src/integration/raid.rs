use crate::actions::{Game, RaidActions};
use crate::mob_kind::Kind;
use crate::output::Effect;
use crate::state::raid::Raid;
use crate::state::{Entities, MobData};
use hybrid_base::{BlockPos, SectionPos};
use hybrid_world::entity::EntityId;

impl RaidActions for Game {
    #[inline(always)]
    fn can_be_leader(kind: Kind) -> bool {
        crate::raid::can_be_leader(kind)
    }
    #[inline(always)]
    fn can_join_raid(m: &MobData) -> bool {
        crate::raid::can_join_raid(m)
    }
    #[inline(always)]
    fn current_raid<'a>(ents: &'a Entities, m: &MobData) -> Option<&'a Raid> {
        crate::raid::current_raid(ents, m)
    }
    #[inline(always)]
    fn for_each_section_in_cube(center: SectionPos, radius: i32, f: impl FnMut(SectionPos)) {
        crate::raid::for_each_section_in_cube(center, radius, f);
    }
    #[inline(always)]
    fn has_active_raid(ents: &Entities, m: &MobData) -> bool {
        crate::raid::has_active_raid(ents, m)
    }
    #[inline(always)]
    fn join_existing(
        ents: &mut Entities,
        raid_id: i32,
        wave: i32,
        id: EntityId,
        out: &mut Vec<Effect>,
    ) {
        crate::raid::join_existing(ents, raid_id, wave, id, out);
    }
    #[inline(always)]
    fn on_raider_death(
        ents: &mut Entities,
        id: EntityId,
        killer: Option<EntityId>,
        out: &mut Vec<Effect>,
    ) {
        crate::raid::on_raider_death(ents, id, killer, out);
    }
    #[inline(always)]
    fn on_raider_hurt(ents: &mut Entities, id: EntityId, out: &mut Vec<Effect>) {
        crate::raid::on_raider_hurt(ents, id, out);
    }
    #[inline(always)]
    fn rejoin_loaded(ents: &mut Entities, id: EntityId) {
        crate::raid::rejoin_loaded(ents, id);
    }
    #[inline(always)]
    fn section_center(s: SectionPos) -> BlockPos {
        crate::raid::section_center(s)
    }
}
