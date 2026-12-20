//! The names of item stacks: `ItemStack.getHoverName`, `getRarity` and `getDisplayName`
//! with the `Item.getName` overrides (potions, tipped arrows, shields, player heads,
//! lodestone compasses), shared by commands, menus and death messages.

use hybrid_data::item::{ItemId, Rarity, ids as items};
use hybrid_data::names;
use hybrid_data::registry::{BLOCK, ITEM, POTION};
use hybrid_protocol::codec::{DecodeLimited as _, Reader};
use hybrid_protocol::components::ids;
use hybrid_protocol::text::{Arg, Color, Component, HoverEvent, NamedColor, OpaqueNbt};

use crate::item::ItemStack;
use crate::item_nbt::effective_component;

/// The 16 dye colours in `DyeColor` order.
pub const DYE_COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// `Item.descriptionId`: `block.minecraft.<path>` for items named after their block,
/// else `item.minecraft.<path>`.
pub fn description_id(item: u16) -> String {
    let info = ItemId(item).info();
    let path = info.name.rsplit(':').next().unwrap_or("");
    let block_named = (info.block != u16::MAX && BLOCK.name(info.block) == Some(info.name))
        && !matches!(
            info.name,
            names::block::RESIN_CLUMP | names::block::NETHER_WART
        )
        || info.name == names::block::AIR;
    if block_named {
        format!("block.minecraft.{path}")
    } else {
        format!("item.minecraft.{path}")
    }
}

/// A text component's wire value; the limit is `NbtAccounter`'s (more than the raw bytes).
fn decode(bytes: &[u8]) -> Option<Component> {
    Component::decode_limited(&mut Reader::new(bytes), 2_097_152).ok()
}

/// `ItemStack.getCustomName`: the `custom_name`, else a written book's non-blank title.
pub fn custom_name(stack: &ItemStack) -> Option<Component> {
    if let Some(name) = stack.component(ids::CUSTOM_NAME).and_then(decode) {
        return Some(name);
    }
    // `WrittenBookContent.title().raw()` (a `Filterable<String>`: the raw text first).
    let content = effective_component(stack, ids::WRITTEN_BOOK_CONTENT)?;
    let title = Reader::new(&content).string(32767).ok()?;
    (!title.trim().is_empty()).then(|| Component::text(title))
}

/// `Item.getName(stack)` with its overrides.
pub fn item_name(stack: &ItemStack) -> Component {
    let item = ItemId(stack.item);
    if matches!(
        item,
        items::POTION | items::SPLASH_POTION | items::LINGERING_POTION | items::TIPPED_ARROW
    ) && let Some(bytes) = effective_component(stack, ids::POTION_CONTENTS)
    {
        // `PotionContents.getName`: the custom name, else the potion's base name.
        let contents = crate::effect::potion::PotionContents::decode(&bytes).unwrap_or_default();
        let suffix = contents.custom_name.unwrap_or_else(|| {
            contents
                .potion
                .and_then(|p| POTION.name(p))
                .map_or_else(|| "empty".to_owned(), potion_base_name)
        });
        return Component::translatable(
            format!("{}.effect.{suffix}", description_id(stack.item)),
            vec![],
        );
    }
    if item == items::SHIELD
        && let Some(bytes) = effective_component(stack, ids::BASE_COLOR)
        && let Ok(color) = Reader::new(&bytes).varint()
        && let Some(color) = usize::try_from(color).ok().and_then(|c| DYE_COLORS.get(c))
    {
        return Component::translatable(format!("item.minecraft.shield.{color}"), vec![]);
    }
    if item == items::PLAYER_HEAD
        && let Some(bytes) = effective_component(stack, ids::PROFILE)
        && let Some(name) = profile_name(&bytes)
    {
        return Component::translatable_args(
            "block.minecraft.player_head.named",
            vec![Arg::String(name)],
        );
    }
    if item == items::COMPASS && effective_component(stack, ids::LODESTONE_TRACKER).is_some() {
        return Component::translatable("item.minecraft.lodestone_compass", vec![]);
    }
    match effective_component(stack, ids::ITEM_NAME) {
        Some(bytes) => decode(&bytes).unwrap_or_else(Component::empty),
        None if removed(stack, ids::ITEM_NAME) => Component::empty(),
        None => Component::translatable(description_id(stack.item), vec![]),
    }
}

/// Whether the stack's patch removes a component (`!type` in an item argument).
fn removed(stack: &ItemStack, type_id: u16) -> bool {
    stack.patch().is_some_and(|p| p.is_removed(type_id))
}

/// `Potion.name`: the registry path without the `long_`/`strong_` variant prefix.
fn potion_base_name(id: &str) -> String {
    let path = id.rsplit(':').next().unwrap_or(id);
    path.strip_prefix("long_")
        .or_else(|| path.strip_prefix("strong_"))
        .unwrap_or(path)
        .to_owned()
}

/// `ResolvableProfile.name()` from its wire form: a complete profile's name, else the
/// partial profile's optional name.
fn profile_name(bytes: &[u8]) -> Option<String> {
    let mut r = Reader::new(bytes);
    let complete = r.take(1).ok()?.first().copied()? != 0;
    if complete {
        r.take(16).ok()?;
    } else if r.take(1).ok()?.first().copied()? == 0 {
        return None;
    }
    r.string(16).ok().map(str::to_owned)
}

/// `ItemStack.getHoverName`: the custom name, else the item's name.
#[inline]
pub fn hover_name(stack: &ItemStack) -> Component {
    custom_name(stack).unwrap_or_else(|| item_name(stack))
}

/// `ItemStack.getRarity`: the `rarity` component, one step rarer when enchanted.
pub fn rarity(stack: &ItemStack) -> Rarity {
    let base = match effective_component(stack, ids::RARITY)
        .and_then(|bytes| Reader::new(&bytes).varint().ok())
    {
        Some(1) => Rarity::Uncommon,
        Some(2) => Rarity::Rare,
        Some(3) => Rarity::Epic,
        Some(_) => Rarity::Common,
        None if removed(stack, ids::RARITY) => Rarity::Common,
        None => ItemId(stack.item).info().rarity,
    };
    if crate::item::enchantments(stack).is_empty() {
        return base;
    }
    match base {
        Rarity::Common | Rarity::Uncommon => Rarity::Rare,
        Rarity::Rare | Rarity::Epic => Rarity::Epic,
    }
}

/// `Rarity.color`.
pub fn rarity_color(rarity: Rarity) -> NamedColor {
    match rarity {
        Rarity::Common => NamedColor::White,
        Rarity::Uncommon => NamedColor::Yellow,
        Rarity::Rare => NamedColor::Aqua,
        Rarity::Epic => NamedColor::LightPurple,
    }
}

/// `ItemStack.getDisplayName`: the hover name (italic when custom) in brackets in the rarity
/// colour, showing the item with its component patch on hover; `components` is that patch as
/// NBT when the caller has it as written, else it comes from the stack.
pub fn display_name(stack: &ItemStack, components: Option<OpaqueNbt>) -> Component {
    let mut name = Component::empty().append(hover_name(stack));
    if stack.component(ids::CUSTOM_NAME).is_some() {
        name = name.italic(true);
    }
    let out = Component::translatable("chat.square_brackets", vec![name]);
    if stack.is_empty() {
        return out;
    }
    out.color(Color::Named(rarity_color(rarity(stack))))
        .hover(HoverEvent::ShowItem {
            id: ITEM.name(stack.item).unwrap_or(names::item::AIR).to_owned(),
            count: stack.count,
            components: components.or_else(|| hover_components(stack)),
        })
}

/// The stack's component patch in its persistent form (`ItemStack.CODEC`'s `components`), as
/// the show-item hover carries it; `None` for an unchanged stack.
fn hover_components(stack: &ItemStack) -> Option<OpaqueNbt> {
    let (patch, _) = crate::item_nbt::patch_to_nbt(stack.patch()?);
    (!patch.is_empty()).then_some(OpaqueNbt(hybrid_nbt::Tag::Compound(patch)))
}
