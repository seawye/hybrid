//! Moved out of the parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;

/// `checkTotemDeathProtection` of a dying player that a death protection item in a hand
/// saves: it is used up and the player lives on with one health point.
pub(super) fn use_totem(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    slot: crate::item::EquipmentSlot,
    effects: &[hybrid_item::consumable::ConsumeEffect],
) {
    let env_data = env.data;
    let index = match slot {
        crate::item::EquipmentSlot::OffHand => crate::inventory::OFFHAND,
        _ => player.inventory.selected,
    };
    let used = player.inventory.get(index).with_count(1);
    if let Some(s) = player.inventory.get_mut(index) {
        s.shrink(1);
    }
    player.stats.award(
        crate::stats::Stat::of(crate::stats::StatType::Used, used.item),
        1,
    );
    player
        .advancements
        .trigger(crate::state::advancements::trigger::Event::Item(
            crate::state::advancements::trigger::TriggerKind::USED_TOTEM,
            used.clone(),
        ));
    // `causeUseVibration(ITEM_INTERACT_FINISH)`.
    if hybrid_item::consumable::use_vibrations(&used) {
        let e = entity.as_ref();
        crate::output::game_event(
            env.out,
            crate::game_events::events().item_interact_finish,
            e.pos(),
            Some(e.id()),
        );
    }
    set_health(entity, &mut player.survival, 1.0);
    // `ApplyStatusEffectsConsumeEffect`: one roll of the player's random per entry.
    let rolls: Vec<f32> = effects
        .iter()
        .filter(|e| matches!(e, hybrid_item::consumable::ConsumeEffect::Apply(..)))
        .map(|_| player.survival.random.next_float())
        .collect();
    let mut sounds = Vec::new();
    let mut teleports = Vec::new();
    {
        let mut host = crate::state::context::PlayerHost {
            entity: &mut *entity,
            player: &mut *player,
            env: &mut *env,
            players: &[],
            names: &[],
            attackers: None,
        };
        let mut rolls = rolls.into_iter();
        let mut roll = || rolls.next().unwrap_or(0.0);
        crate::totem::apply_effects(
            env_data,
            effects,
            hybrid_data::entity::ids::PLAYER,
            &mut host,
            &mut roll,
            &mut |s| sounds.push(s.to_owned()),
            &mut |diameter, particles| teleports.push((diameter, particles)),
        );
    }
    // `teleport_randomly` needs the entities: right after the hurt
    // (`chorus::apply_pending_teleports`).
    player.survival.pending_teleports.extend(teleports);
    let at = entity.as_ref().pos();
    for s in sounds {
        crate::totem::play_consume_sound(
            env.seeds,
            env.out,
            at,
            &s,
            hybrid_protocol::packets::play::clientbound::SoundSource::Players,
        );
    }
    let (id, network_id) = (entity.as_ref().id(), entity.as_ref().network_id().0);
    crate::totem::animation(env.out, id, network_id);
}

/// The death protection item in a hand with its effects.
pub(super) type Hand = Option<(
    crate::item::EquipmentSlot,
    Vec<hybrid_item::consumable::ConsumeEffect>,
)>;

/// `checkTotemDeathProtection`: the hand that saves from damage of `kind`, and whether such
/// damage is one a death protection item saves from at all (plugins hear of every such death,
/// refused beforehand without the item).
pub(super) fn protection(
    player: &PlayerData,
    env: &Env<'_>,
    kind: crate::state::damage::DamageKind,
) -> (Hand, bool) {
    if !crate::totem::can_protect(env.types, kind) {
        return (None, false);
    }
    let hand = crate::totem::protecting_hand(
        env.data,
        player.inventory.selected_item(),
        &player.inventory.offhand,
    );
    (hand, true)
}

/// Saves the dying player: with the item in a hand used up or, allowed by a plugin without
/// one (Paper's uncancelled `EntityResurrectEvent`), with one health point and nothing used
/// up. False when nothing saves it.
pub(super) fn save(
    entity: &mut EntityMut<'_>,
    player: &mut PlayerData,
    env: &mut Env<'_>,
    hand: Hand,
    revive: bool,
) -> bool {
    match hand {
        Some((slot, effects)) => use_totem(entity, player, env, slot, &effects),
        None if revive => set_health(entity, &mut player.survival, 1.0),
        None => return false,
    }
    true
}
