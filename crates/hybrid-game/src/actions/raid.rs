use crate::mob_kind::Kind;
use crate::output::Effect;
use crate::state::raid::Raid;
use crate::state::{Entities, MobData};
use hybrid_base::{BlockPos, SectionPos};
use hybrid_world::entity::EntityId;

pub(crate) trait RaidActions {
    fn can_be_leader(kind: Kind) -> bool;
    fn can_join_raid(m: &MobData) -> bool;
    fn current_raid<'a>(ents: &'a Entities, m: &MobData) -> Option<&'a Raid>;
    fn for_each_section_in_cube(center: SectionPos, radius: i32, f: impl FnMut(SectionPos));
    fn has_active_raid(ents: &Entities, m: &MobData) -> bool;
    fn join_existing(
        ents: &mut Entities,
        raid_id: i32,
        wave: i32,
        id: EntityId,
        out: &mut Vec<Effect>,
    );
    fn on_raider_death(
        ents: &mut Entities,
        id: EntityId,
        killer: Option<EntityId>,
        out: &mut Vec<Effect>,
    );
    fn on_raider_hurt(ents: &mut Entities, id: EntityId, out: &mut Vec<Effect>);
    fn rejoin_loaded(ents: &mut Entities, id: EntityId);
    fn section_center(s: SectionPos) -> BlockPos;
}
