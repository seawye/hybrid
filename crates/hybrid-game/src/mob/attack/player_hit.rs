//! What a player's hurt reads of the entities behind its damage source, taken before the player
//! is lent out of the entities.

use hybrid_world::entity::EntityId;

use super::{armor_effectiveness, facts};
use crate::entity_data::EQUIPMENT_SLOTS;
use crate::item::{EquipmentSlot, ItemStack};
use crate::mob::missile::MissileKind;
use crate::state::damage::{Attackers, DamageSource};
use crate::state::{Entities, Level};
use crate::survival::PlayerHurt;
use crate::survival::player::{Env, HitFacts, LendSpares, lend_player};

/// The facts of a hurt player's attack ([`HitFacts`]).
pub struct PlayerHit<'t> {
    armor: Option<Box<dyn Fn(f32) -> f32 + 't>>,
    attackers: Option<Box<Attackers>>,
}

impl std::fmt::Debug for PlayerHit<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerHit").finish_non_exhaustive()
    }
}

impl<'t> PlayerHit<'t> {
    pub fn of(ents: &Entities, env: &Env<'t>, target: EntityId, source: &DamageSource) -> Self {
        PlayerHit {
            armor: armor_effectiveness(
                env.seeds, env.data, env.level, ents, env.types, target, source,
            ),
            attackers: attackers(env.data, ents, target, source),
        }
    }

    pub fn facts(&self) -> HitFacts<'_> {
        HitFacts {
            armor: self.armor.as_deref(),
            attackers: self.attackers.as_deref(),
        }
    }
}

/// The entities behind `source` for the protection and immunity enchantments of the player
/// `target`; `None` when it wears none that asks for them.
pub fn attackers(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &Entities,
    target: EntityId,
    source: &DamageSource,
) -> Option<Box<Attackers>> {
    let enchants = &data?.enchants;
    if !enchants.defence_reads_attacker || (source.cause.is_none() && source.direct.is_none()) {
        return None;
    }
    let inventory = &ents.player(target)?.inventory;
    let asks = |s: &EquipmentSlot| {
        let mut worn = enchants.of(inventory.equipment(*s));
        worn.any(|(e, _)| e.defence_reads_attacker)
    };
    if !EQUIPMENT_SLOTS.iter().any(asks) {
        return None;
    }
    let of = |id: Option<EntityId>| id.and_then(|id| facts(data, ents, id));
    Some(Box::new(Attackers {
        cause: of(source.cause),
        direct: of(source.direct),
    }))
}

/// `DamageSource.getWeaponItem`: the weapon of the direct entity, the one an arrow was shot
/// from or the trident itself.
pub(super) fn weapon_item<'e>(ents: &'e Entities, source: &DamageSource) -> Option<&'e ItemStack> {
    let direct = source.direct?;
    if let Some(p) = ents.player(direct) {
        let spin = p.survival.spin_attack.as_ref();
        return Some(spin.map_or_else(|| p.inventory.selected_item(), |s| &s.item));
    }
    if let Some(m) = ents.mob(direct) {
        return Some(m.equipment.get(EquipmentSlot::MainHand));
    }
    if let Some(a) = ents.arrow(direct) {
        return (*a.weapon).as_ref();
    }
    let missile = ents.missile(direct)?;
    (missile.kind == MissileKind::Trident).then_some(&missile.item)
}

/// [`PlayerHurt::step`] of the player `target` with what it reads of its attacker; `None` when
/// the player is gone.
pub fn step_player_hurt(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    spares: &mut Option<LendSpares>,
    target: EntityId,
    hurt: &mut PlayerHurt,
) -> Option<Option<bool>> {
    let hit = PlayerHit::of(ents, env, target, hurt.source());
    lend_player(Some(level), ents, env, spares, target, |e, p, env| {
        hurt.step(e, p, env, hit.facts())
    })
}
