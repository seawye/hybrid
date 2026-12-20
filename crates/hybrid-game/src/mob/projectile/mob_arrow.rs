//! Moved out of the parent module to keep it within the file size limit.
use hybrid_data::names;
/// The arrow a skeleton type shoots (`AbstractSkeleton.getArrow`): `Arrow.addEffect` puts the
/// effect of strays, bogged and parched into a plain arrow's potion.
pub(crate) fn mob_arrow(
    effect: Option<hybrid_item::effect::EffectInstance>,
) -> crate::item::ItemStack {
    use crate::effect::potion::PotionContents;
    let mut item = crate::item::ItemStack::new(
        hybrid_data::registry::ITEM
            .id(names::item::ARROW)
            .unwrap_or(0),
        1,
    );
    if let Some(e) = effect {
        let contents = PotionContents {
            custom_effects: vec![e],
            ..PotionContents::default()
        };
        item.set_component(
            hybrid_protocol::components::ids::POTION_CONTENTS,
            contents.encode(),
        );
    }
    item
}
