//! Moved out of the parent module to keep it within the file size limit.

#[allow(clippy::wildcard_imports, reason = "moved out of the parent module")]
use super::*;
use hybrid_data::names;

/// `DyeItem.interactLivingEntity`: a dye colours an alive, unshorn sheep of another colour.
pub(super) fn dye_sheep(
    ents: &mut Entities,
    env: &mut Env<'_>,
    player: EntityId,
    target: EntityId,
    hand: Hand,
    stack: &ItemStack,
) -> Interaction {
    let Some(color) = crate::block::sign::dye_color(stack)
        .and_then(|c| crate::block::sign::DYE_COLORS.iter().position(|d| *d == c))
        .and_then(|c| u8::try_from(c).ok())
    else {
        return Interaction::Pass;
    };
    let Some(m) = ents.mob(target) else {
        return Interaction::Pass;
    };
    let old = super::super::fam::classic::sheep(m).color;
    if m.kind != Kind::Sheep || !m.is_alive() || *m.sheared || old == color {
        return Interaction::Pass;
    }
    let uuid = |ents: &Entities, id| ents.store.get(id).map_or(0, |e| e.uuid());
    let name = crate::block::sign::DYE_COLORS[usize::from(color)];
    if !env.hooks.sheep_dye_wool(
        crate::hooks::HookWorld::entities(ents),
        uuid(ents, target),
        name,
        uuid(ents, player),
    ) {
        return Interaction::Pass;
    }
    // `level.playSound(player, sheep, ...)`: the player's own client plays it itself.
    crate::survival::play_entity_sound(
        env.seeds,
        env.out,
        ents,
        Some(player),
        target,
        names::sound_event::ITEM_DYE_USE,
        SoundSource::Players,
        1.0,
        1.0,
    );
    if let Some(m) = ents.mob_mut(target) {
        super::super::fam::classic::sheep_mut(m).color = color;
    }
    if let Some(mut e) = ents.store.get_mut(target) {
        e.mark_data_dirty();
    }
    use_item(ents, player, hand);
    Interaction::Success
}
