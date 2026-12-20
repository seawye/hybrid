//! Matching and assembling of crafting recipes, with the firework, dye and banner helpers.

use super::{
    Crafting, CraftingInput, Ingredient, TransmuteResult, count_of, item_id, transmute_components,
};
use hybrid_base::jcast;
use hybrid_item::item::{self, ItemStack};
use hybrid_protocol::codec::write_varint;
use hybrid_protocol::components::ids as components;
use serde_json::Value;

impl Crafting {
    /// `matches(input, level)`.
    pub fn matches(&self, input: &CraftingInput) -> bool {
        match self {
            Crafting::Shaped {
                width,
                height,
                cells,
                ingredients,
                symmetrical,
                ..
            } => {
                let count = cells.iter().filter(|c| c.is_some()).count();
                if input.ingredient_count != count
                    || input.width != *width
                    || input.height != *height
                {
                    return false;
                }
                let test = |flip: bool| {
                    for y in 0..*height {
                        for x in 0..*width {
                            let cx = if flip { width - x - 1 } else { x };
                            let expected = cells.get(cx + y * width).copied().flatten();
                            let stack = input.get(x, y);
                            let ok = match expected.and_then(|i| ingredients.get(i)) {
                                Some(ing) => ing.test(stack),
                                None => stack.is_empty(),
                            };
                            if !ok {
                                return false;
                            }
                        }
                    }
                    true
                };
                (!symmetrical && test(true)) || test(false)
            }
            Crafting::Shapeless { ingredients, .. } => {
                if input.ingredient_count != ingredients.len() {
                    return false;
                }
                let stacks: Vec<&ItemStack> = input.non_empty().collect();
                if let ([only], [ing]) = (&stacks[..], &ingredients[..]) {
                    return ing.test(only);
                }
                can_assign(ingredients, &stacks)
            }
            Crafting::Transmute {
                input: target,
                material,
                min,
                max,
                add_material_count,
                result,
            } => matches_transmute(
                input,
                target,
                material,
                *min,
                *max,
                *add_material_count,
                result,
            ),
            Crafting::Imbue {
                source, material, ..
            } => {
                if input.width != 3 || input.height != 3 || input.ingredient_count != 9 {
                    return false;
                }
                (0..3).all(|y| {
                    (0..3).all(|x| {
                        let ing = if x == 1 && y == 1 { source } else { material };
                        ing.test(input.get(x, y))
                    })
                })
            }
            Crafting::DecoratedPot {
                back,
                left,
                right,
                front,
                ..
            } => {
                input.width == 3
                    && input.height == 3
                    && input.ingredient_count == 4
                    && back.test(input.get(1, 0))
                    && left.test(input.get(0, 1))
                    && right.test(input.get(2, 1))
                    && front.test(input.get(1, 2))
            }
            Crafting::RepairItem => repair_pair(input).is_some(),
            Crafting::BookCloning {
                source, material, ..
            } => matches_book_cloning(input, source, material),
            Crafting::Dye { target, dye, .. } => matches_dye(input, target, dye),
            Crafting::BannerDuplicate { banner, .. } => matches_banner_duplicate(input, banner),
            Crafting::ShieldDecoration { banner, target, .. } => {
                matches_shield_decoration(input, banner, target)
            }
            Crafting::MapExtending { map, material, .. } => {
                // `ShapedRecipePattern.of('#' material, 'x' map, "###", "#x#", "###")`.
                input.width == 3
                    && input.height == 3
                    && input.ingredient_count == 9
                    && (0..3).all(|y| {
                        (0..3).all(|x| {
                            let ing = if x == 1 && y == 1 { map } else { material };
                            ing.test(input.get(x, y))
                        })
                    })
                    && filled_map(input).is_some()
            }
            Crafting::FireworkStar {
                shapes,
                trail,
                twinkle,
                fuel,
                dye,
                ..
            } => matches_firework_star(input, shapes, trail, twinkle, fuel, dye),
            Crafting::FireworkStarFade { target, dye, .. } => {
                matches_firework_star_fade(input, target, dye)
            }
            Crafting::FireworkRocket {
                shell, fuel, star, ..
            } => matches_firework_rocket(input, shell, fuel, star),
        }
    }

    /// `assemble(input)`.
    pub fn assemble(&self, data: Option<&crate::GameData>, input: &CraftingInput) -> ItemStack {
        match self {
            Crafting::Shaped { result, .. } | Crafting::Shapeless { result, .. } => result.clone(),
            Crafting::Transmute {
                input: target,
                material,
                add_material_count,
                result,
                ..
            } => {
                let mut materials = 0;
                let mut found = None;
                for stack in input.non_empty() {
                    if target.test(stack) {
                        found = Some(stack);
                        if !add_material_count {
                            break;
                        }
                    } else if material.test(stack) {
                        materials += 1;
                    }
                }
                match found {
                    Some(f) => {
                        transmute(result, f, if *add_material_count { materials } else { 0 })
                    }
                    None => ItemStack::EMPTY,
                }
            }
            Crafting::Imbue { result, .. } => {
                let mut out = result.clone();
                if let Some(potion) = input.get(1, 1).component(components::POTION_CONTENTS) {
                    out.set_component(
                        components::POTION_CONTENTS,
                        potion.to_vec().into_boxed_slice(),
                    );
                }
                out
            }
            Crafting::DecoratedPot { result, .. } => {
                let mut out = result.clone();
                // `PotDecorations`: back, left, right, front as optional item stack templates
                // of one item.
                let mut bytes = Vec::new();
                for (x, y) in [(1, 0), (0, 1), (2, 1), (1, 2)] {
                    input
                        .get(x, y)
                        .with_count(1)
                        .encode_template_optional(&mut bytes);
                }
                out.set_component(components::POT_DECORATIONS, bytes.into_boxed_slice());
                out
            }
            Crafting::RepairItem => assemble_repair_item(data, input),
            Crafting::BookCloning { result, .. } => assemble_book_cloning(input, result),
            Crafting::Dye {
                target,
                dye,
                result,
            } => assemble_dye(input, target, dye, result),
            Crafting::BannerDuplicate { result, .. } => input
                .non_empty()
                .find(|s| (1..=6).contains(&banner_layers(s)))
                .map_or(ItemStack::EMPTY, |s| transmute(result, s, 0)),
            Crafting::ShieldDecoration {
                banner,
                target,
                result,
            } => assemble_shield_decoration(input, banner, target, result),
            Crafting::MapExtending { result, .. } => {
                let Some(source) = filled_map(input) else {
                    return ItemStack::EMPTY;
                };
                let mut out = transmute(result, source, 0);
                hybrid_item::components::set_post_processing(
                    &mut out,
                    hybrid_item::components::PostProcessing::Scale,
                );
                out
            }
            Crafting::FireworkStar {
                shapes,
                trail,
                twinkle,
                dye,
                result,
                ..
            } => {
                let mut shape = 0;
                let mut has_twinkle = false;
                let mut has_trail = false;
                let mut colors = Vec::new();
                for stack in input.non_empty() {
                    if let Some((s, _)) = shapes.iter().find(|(_, i)| i.test(stack)) {
                        shape = *s;
                    } else if twinkle.test(stack) {
                        has_twinkle = true;
                    } else if trail.test(stack) {
                        has_trail = true;
                    } else if dye.test(stack) {
                        colors.push(firework_color(
                            hybrid_item::components::dye_color(stack).unwrap_or(0),
                        ));
                    }
                }
                let mut out = result.clone();
                let mut bytes = Vec::new();
                write_explosion(&mut bytes, shape, &colors, &[], has_trail, has_twinkle);
                out.set_component(components::FIREWORK_EXPLOSION, bytes.into_boxed_slice());
                out
            }
            Crafting::FireworkStarFade {
                target,
                dye,
                result,
            } => assemble_firework_star_fade(input, target, dye, result),
            Crafting::FireworkRocket {
                fuel, star, result, ..
            } => {
                let mut fuels = 0;
                let mut explosions: Vec<&[u8]> = Vec::new();
                for stack in input.non_empty() {
                    if fuel.test(stack) {
                        fuels += 1;
                    } else if star.test(stack)
                        && let Some(e) = stack.component(components::FIREWORK_EXPLOSION)
                    {
                        explosions.push(e);
                    }
                }
                let mut bytes = Vec::new();
                write_varint(&mut bytes, fuels);
                write_varint(&mut bytes, i32::try_from(explosions.len()).unwrap_or(0));
                for e in explosions {
                    bytes.extend_from_slice(e);
                }
                let mut out = result.clone();
                out.set_component(components::FIREWORKS, bytes.into_boxed_slice());
                out
            }
        }
    }
}

/// `matches` of [`Crafting::Transmute`].
fn matches_transmute(
    input: &CraftingInput,
    target: &Ingredient,
    material: &Ingredient,
    min: i32,
    max: i32,
    add_material_count: bool,
    result: &TransmuteResult,
) -> bool {
    let n = i32::try_from(input.ingredient_count).unwrap_or(i32::MAX);
    if n < min + 1 || n > max + 1 {
        return false;
    }
    let mut found: Option<&ItemStack> = None;
    let mut materials = 0;
    for stack in input.non_empty() {
        if target.test(stack) {
            if found.is_some() {
                return false;
            }
            found = Some(stack);
        } else {
            if !material.test(stack) {
                return false;
            }
            materials += 1;
            if materials > max {
                return false;
            }
        }
    }
    let Some(found) = found else {
        return false;
    };
    if materials < min || materials > max {
        return false;
    }
    let size = if add_material_count {
        materials + result.count
    } else {
        result.count
    };
    if size != 1 {
        return true;
    }
    let out = transmute(result, found, 0);
    !out.is_empty() && !out.same_item_same_components(found)
}

/// `matches` of [`Crafting::BookCloning`].
fn matches_book_cloning(input: &CraftingInput, source: &Ingredient, material: &Ingredient) -> bool {
    if input.ingredient_count < 2 {
        return false;
    }
    let mut has_source = false;
    let mut has_material = false;
    for stack in input.non_empty() {
        if source.test(stack) {
            if has_source {
                return false;
            }
            has_source = true;
        } else if material.test(stack) {
            has_material = true;
        } else {
            return false;
        }
    }
    has_source && has_material
}

/// `matches` of [`Crafting::Dye`].
fn matches_dye(input: &CraftingInput, target: &Ingredient, dye: &Ingredient) -> bool {
    if input.ingredient_count < 2 {
        return false;
    }
    let mut has_target = false;
    let mut has_dyes = false;
    for stack in input.non_empty() {
        if target.test(stack) {
            if has_target {
                return false;
            }
            has_target = true;
        } else {
            if !dye.test(stack) || hybrid_item::components::dye_color(stack).is_none() {
                return false;
            }
            has_dyes = true;
        }
    }
    has_dyes && has_target
}

/// `matches` of [`Crafting::BannerDuplicate`].
fn matches_banner_duplicate(input: &CraftingInput, banner: &Ingredient) -> bool {
    if input.ingredient_count != 2 {
        return false;
    }
    let mut color = None;
    let mut has_target = false;
    let mut has_source = false;
    for stack in input.non_empty() {
        let Some(c) = banner_color(stack).filter(|_| banner.test(stack)) else {
            return false;
        };
        if color.is_some_and(|x| x != c) {
            return false;
        }
        color = Some(c);
        let patterns = banner_layers(stack);
        if patterns > 6 {
            return false;
        }
        if patterns > 0 {
            if has_source {
                return false;
            }
            has_source = true;
        } else {
            if has_target {
                return false;
            }
            has_target = true;
        }
    }
    has_source && has_target
}

/// `matches` of [`Crafting::ShieldDecoration`].
fn matches_shield_decoration(
    input: &CraftingInput,
    banner: &Ingredient,
    target: &Ingredient,
) -> bool {
    if input.ingredient_count != 2 {
        return false;
    }
    let mut has_target = false;
    let mut has_banner = false;
    for stack in input.non_empty() {
        if banner.test(stack) && banner_color(stack).is_some() {
            if has_banner {
                return false;
            }
            has_banner = true;
        } else {
            if !target.test(stack) || has_target || banner_layers(stack) != 0 {
                return false;
            }
            has_target = true;
        }
    }
    has_target && has_banner
}

/// `matches` of [`Crafting::FireworkStar`].
fn matches_firework_star(
    input: &CraftingInput,
    shapes: &[(i32, Ingredient)],
    trail: &Ingredient,
    twinkle: &Ingredient,
    fuel: &Ingredient,
    dye: &Ingredient,
) -> bool {
    if input.ingredient_count < 2 {
        return false;
    }
    let (mut has_fuel, mut has_dye, mut has_shape, mut has_trail, mut has_twinkle) =
        (false, false, false, false, false);
    for stack in input.non_empty() {
        if twinkle.test(stack) {
            if has_twinkle {
                return false;
            }
            has_twinkle = true;
        } else if trail.test(stack) {
            if has_trail {
                return false;
            }
            has_trail = true;
        } else if fuel.test(stack) {
            if has_fuel {
                return false;
            }
            has_fuel = true;
        } else if dye.test(stack) && hybrid_item::components::dye_color(stack).is_some() {
            has_dye = true;
        } else {
            if !shapes.iter().any(|(_, i)| i.test(stack)) || has_shape {
                return false;
            }
            has_shape = true;
        }
    }
    has_fuel && has_dye
}

/// `matches` of [`Crafting::FireworkStarFade`].
fn matches_firework_star_fade(
    input: &CraftingInput,
    target: &Ingredient,
    dye: &Ingredient,
) -> bool {
    if input.ingredient_count < 2 {
        return false;
    }
    let mut has_dye = false;
    let mut has_target = false;
    for stack in input.non_empty() {
        if dye.test(stack) && hybrid_item::components::dye_color(stack).is_some() {
            has_dye = true;
        } else {
            if !target.test(stack) || has_target {
                return false;
            }
            has_target = true;
        }
    }
    has_target && has_dye
}

/// `matches` of [`Crafting::FireworkRocket`].
fn matches_firework_rocket(
    input: &CraftingInput,
    shell: &Ingredient,
    fuel: &Ingredient,
    star: &Ingredient,
) -> bool {
    if input.ingredient_count < 2 {
        return false;
    }
    let mut has_shell = false;
    let mut fuels = 0;
    for stack in input.non_empty() {
        if shell.test(stack) {
            if has_shell {
                return false;
            }
            has_shell = true;
        } else if fuel.test(stack) {
            fuels += 1;
            if fuels > 3 {
                return false;
            }
        } else if !star.test(stack) {
            return false;
        }
    }
    has_shell && fuels >= 1
}

/// `assemble` of [`Crafting::RepairItem`].
fn assemble_repair_item(data: Option<&crate::GameData>, input: &CraftingInput) -> ItemStack {
    let Some((first, second)) = repair_pair(input) else {
        return ItemStack::EMPTY;
    };
    let durability = item::max_damage(first).max(item::max_damage(second));
    let remaining1 = item::max_damage(first) - item::damage(first);
    let remaining2 = item::max_damage(second) - item::damage(second);
    let remaining = remaining1 + remaining2 + durability * 5 / 100;
    let mut out = ItemStack::new(first.item, 1);
    if durability != item::max_damage(&out) {
        let mut bytes = Vec::new();
        write_varint(&mut bytes, durability);
        out.set_component(components::MAX_DAMAGE, bytes.into_boxed_slice());
    }
    item::set_damage(&mut out, (durability - remaining).max(0));
    // The curses of both (`#minecraft:curse`) at the higher level.
    if let Some(d) = data {
        use crate::enchant::{crafting_enchantments, set_crafting_enchantments};
        let (a, b) = (crafting_enchantments(first), crafting_enchantments(second));
        let level =
            |l: &[(u32, i32)], id: u32| l.iter().find(|(e, _)| *e == id).map_or(0, |(_, v)| *v);
        let mut list: Vec<(u32, i32)> = Vec::new();
        for &(id, _) in a.iter().chain(&b) {
            if d.enchanting.is_curse(id) && list.iter().all(|(e, _)| *e != id) {
                list.push((id, level(&a, id).max(level(&b, id))));
            }
        }
        set_crafting_enchantments(&mut out, &list);
    }
    out
}

/// `assemble` of [`Crafting::BookCloning`].
fn assemble_book_cloning(input: &CraftingInput, result: &ItemStack) -> ItemStack {
    // The copy count is the number of material books; the content needs the
    // written book component, which is copied as it is.
    let mut copies = 0;
    let mut source = None;
    for stack in input.non_empty() {
        if item::item_id(stack) == hybrid_data::item::ids::WRITTEN_BOOK {
            source = Some(stack);
        } else {
            copies += 1;
        }
    }
    let Some(source) = source else {
        return ItemStack::EMPTY;
    };
    let Some(content) = source.component(components::WRITTEN_BOOK_CONTENT) else {
        return ItemStack::EMPTY;
    };
    let Some(copy) = book_copy(content) else {
        return ItemStack::EMPTY;
    };
    // `TransmuteRecipe.createWithOriginalComponents(result, source, copies - 1)`:
    // the source's other components (name, lore, …) come along.
    let mut out = result.with_count(result.count.saturating_add(copies - 1));
    if let Some(patch) = source.patch() {
        for (t, v) in &patch.added {
            out.set_component(*t, v.clone());
        }
        for t in &patch.removed {
            out.remove_component(*t);
        }
    }
    out.set_component(components::WRITTEN_BOOK_CONTENT, copy.into_boxed_slice());
    out
}

/// `assemble` of [`Crafting::Dye`].
fn assemble_dye(
    input: &CraftingInput,
    target: &Ingredient,
    dye: &Ingredient,
    result: &TransmuteResult,
) -> ItemStack {
    let mut dyes = Vec::new();
    let mut found: Option<&ItemStack> = None;
    for stack in input.non_empty() {
        if target.test(stack) {
            if found.is_some() {
                return ItemStack::EMPTY;
            }
            found = Some(stack);
        } else {
            if !dye.test(stack) {
                return ItemStack::EMPTY;
            }
            dyes.push(hybrid_item::components::dye_color(stack).unwrap_or(0));
        }
    }
    let Some(found) = found.filter(|_| !dyes.is_empty()) else {
        return ItemStack::EMPTY;
    };
    let current = found
        .component(components::DYED_COLOR)
        .and_then(|v| hybrid_protocol::codec::Reader::new(v).i32().ok());
    let rgb = apply_dyes(current, &dyes);
    let mut out = transmute(result, found, 0);
    out.set_component(components::DYED_COLOR, Box::new(rgb.to_be_bytes()));
    out
}

/// `assemble` of [`Crafting::ShieldDecoration`].
fn assemble_shield_decoration(
    input: &CraftingInput,
    banner: &Ingredient,
    target: &Ingredient,
    result: &TransmuteResult,
) -> ItemStack {
    let mut patterns = None;
    let mut base = 0;
    let mut found = &ItemStack::EMPTY;
    for stack in input.non_empty() {
        if let Some(color) = banner_color(stack).filter(|_| banner.test(stack)) {
            patterns = stack.component(components::BANNER_PATTERNS);
            base = color;
        } else if target.test(stack) {
            found = stack;
        }
    }
    let mut out = transmute(result, found, 0);
    match patterns {
        Some(p) => out.set_component(components::BANNER_PATTERNS, p.to_vec().into_boxed_slice()),
        None => out.patch_mut().unset(components::BANNER_PATTERNS),
    }
    let mut color = Vec::with_capacity(1);
    write_varint(&mut color, base);
    out.set_component(components::BASE_COLOR, color.into_boxed_slice());
    out
}

/// `assemble` of [`Crafting::FireworkStarFade`].
fn assemble_firework_star_fade(
    input: &CraftingInput,
    target: &Ingredient,
    dye: &Ingredient,
    result: &ItemStack,
) -> ItemStack {
    let mut colors = Vec::new();
    let mut found = None;
    for stack in &input.items {
        if dye.test(stack) {
            colors.push(firework_color(
                hybrid_item::components::dye_color(stack).unwrap_or(0),
            ));
        } else if target.test(stack) {
            found = Some(stack);
        }
    }
    let Some(found) = found.filter(|_| !colors.is_empty()) else {
        return ItemStack::EMPTY;
    };
    let mut out = found.clone();
    out.item = result.item;
    out.count = result.count;
    let mut bytes = Vec::new();
    match found
        .component(components::FIREWORK_EXPLOSION)
        .and_then(read_explosion)
    {
        Some((shape, old_colors, _, trail, twinkle)) => {
            write_explosion(&mut bytes, shape, &old_colors, &colors, trail, twinkle);
        }
        None => write_explosion(&mut bytes, 0, &[], &colors, false, false),
    }
    out.set_component(components::FIREWORK_EXPLOSION, bytes.into_boxed_slice());
    out
}

/// `FireworkExplosion.Shape` names by id.
pub(super) const FIREWORK_SHAPES: [&str; 5] =
    ["small_ball", "large_ball", "star", "creeper", "burst"];

/// `DyeColor.getTextureDiffuseColor` (without alpha) by id.
const DYE_DIFFUSE: [i32; 16] = [
    16383998, 16351261, 13061821, 3847130, 16701501, 8439583, 15961002, 4673362, 10329495, 1481884,
    8991416, 3949738, 8606770, 6192150, 11546150, 1908001,
];
/// `DyeColor.getFireworkColor` by id.
const DYE_FIREWORK: [i32; 16] = [
    15790320, 15435844, 12801229, 6719955, 14602026, 4312372, 14188952, 4408131, 11250603, 2651799,
    8073150, 2437522, 5320730, 3887386, 11743532, 1973019,
];

/// `CelebrateVillagersSurvivedRaid.getFirework`: a rocket of `flight` with one burst of the
/// dye colour `dye`.
pub fn celebration_rocket(dye: i32, flight: i32) -> ItemStack {
    let mut bytes = Vec::new();
    write_varint(&mut bytes, flight);
    write_varint(&mut bytes, 1);
    write_explosion(&mut bytes, 4, &[firework_color(dye)], &[], false, false);
    let mut out = ItemStack::new(hybrid_data::item::ids::FIREWORK_ROCKET.0, 1);
    out.set_component(components::FIREWORKS, bytes.into_boxed_slice());
    out
}

fn firework_color(dye: i32) -> i32 {
    usize::try_from(dye)
        .ok()
        .and_then(|i| DYE_FIREWORK.get(i))
        .copied()
        .unwrap_or(0)
}

/// `DyedItemColor.applyDyes(current, dyes)`.
pub fn apply_dyes(current: Option<i32>, dyes: &[i32]) -> i32 {
    let (mut red, mut green, mut blue, mut intensity, mut n) = (0i32, 0i32, 0i32, 0i32, 0i32);
    let mut add = |rgb: i32| {
        let (r, g, b) = ((rgb >> 16) & 255, (rgb >> 8) & 255, rgb & 255);
        intensity += r.max(g).max(b);
        red += r;
        green += g;
        blue += b;
        n += 1;
    };
    if let Some(c) = current {
        add(c);
    }
    for &d in dyes {
        add(usize::try_from(d)
            .ok()
            .and_then(|i| DYE_DIFFUSE.get(i))
            .copied()
            .unwrap_or(0));
    }
    let n = n.max(1);
    let (r, g, b) = (red / n, green / n, blue / n);
    let average = jcast::i2f(intensity) / jcast::i2f(n);
    let max = jcast::i2f(r.max(g).max(b));
    let scale = |c: i32| jcast::f2i(jcast::i2f(c) * average / max);
    (scale(r) << 16) | (scale(g) << 8) | scale(b)
}

/// The colour of a banner item (`BannerItem.getColor`), `None` for other items.
fn banner_color(stack: &ItemStack) -> Option<i32> {
    let block = item::item_id(stack).block()?;
    if block.info().kind != hybrid_data::block::BlockKind::BannerBlock {
        return None;
    }
    let name = block
        .name()
        .strip_prefix("minecraft:")?
        .strip_suffix("_banner")?;
    let color = ItemStack::new(
        hybrid_data::registry::ITEM
            .id(&format!("minecraft:{name}_dye"))
            .unwrap_or(0),
        1,
    );
    hybrid_item::components::dye_color(&color)
}

/// Number of `banner_patterns` layers of a stack.
pub(super) fn banner_layers(stack: &ItemStack) -> usize {
    stack
        .component(components::BANNER_PATTERNS)
        .and_then(|v| hybrid_protocol::codec::Reader::new(v).varint().ok())
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0)
}

/// `MapExtendingRecipe.findFilledMap`.
pub(super) fn filled_map(input: &CraftingInput) -> Option<&ItemStack> {
    input
        .items
        .iter()
        .find(|s| s.component(components::MAP_ID).is_some())
}

/// A `FireworkExplosion` value.
fn write_explosion(
    out: &mut Vec<u8>,
    shape: i32,
    colors: &[i32],
    fades: &[i32],
    trail: bool,
    twinkle: bool,
) {
    write_varint(out, shape);
    for list in [colors, fades] {
        write_varint(out, i32::try_from(list.len()).unwrap_or(0));
        for c in list {
            out.extend_from_slice(&c.to_be_bytes());
        }
    }
    out.push(u8::from(trail));
    out.push(u8::from(twinkle));
}

/// Reads a `FireworkExplosion` value.
#[allow(
    clippy::type_complexity,
    reason = "the fields of a firework explosion, used right away by the caller"
)]
fn read_explosion(value: &[u8]) -> Option<(i32, Vec<i32>, Vec<i32>, bool, bool)> {
    let mut r = hybrid_protocol::codec::Reader::new(value);
    let shape = r.varint().ok()?;
    let mut lists = [Vec::new(), Vec::new()];
    for list in &mut lists {
        let n = r.len_prefix("colors", 1024, 4).ok()?;
        for _ in 0..n {
            list.push(r.i32().ok()?);
        }
    }
    let trail = r.u8().ok()? != 0;
    let twinkle = r.u8().ok()? != 0;
    let [colors, fades] = lists;
    Some((shape, colors, fades, trail, twinkle))
}

/// The `result` of a recipe whose result keeps the input's components (`TransmuteResult`).
pub(super) fn transmute_result(json: &Value) -> Result<TransmuteResult, String> {
    let result = json.get("result").ok_or("no result")?;
    Ok(match result {
        Value::String(s) => TransmuteResult {
            item: Some(item_id(s)?),
            count: 1,
            components: None,
        },
        v => TransmuteResult {
            item: v
                .get("id")
                .and_then(Value::as_str)
                .map(item_id)
                .transpose()?,
            count: count_of(v),
            components: transmute_components(v)?,
        },
    })
}

/// `WrittenBookContent.tryCraftCopy`: the content one generation further, `None` past
/// "copy of copy". Layout: title (filterable string), author, generation varint, pages,
/// resolved flag.
fn book_copy(content: &[u8]) -> Option<Vec<u8>> {
    let mut r = hybrid_protocol::codec::Reader::new(content);
    r.string(32).ok()?;
    if r.take(1).ok()?.first().copied()? != 0 {
        r.string(32).ok()?;
    }
    r.string(32767).ok()?;
    let gen_pos = content.len() - r.remaining();
    let generation = r.varint().ok()?;
    let gen_end = content.len() - r.remaining();
    if generation >= 2 {
        return None;
    }
    let mut out = Vec::with_capacity(content.len());
    out.extend_from_slice(content.get(..gen_pos)?);
    write_varint(&mut out, generation + 1);
    out.extend_from_slice(content.get(gen_end..)?);
    Some(out)
}

/// `RepairItemRecipe.getItemsToCombine`: two single stacks of one item with `max_damage` (and
/// `damage`; unbreakable ones too).
fn repair_pair(input: &CraftingInput) -> Option<(&ItemStack, &ItemStack)> {
    if input.ingredient_count != 2 {
        return None;
    }
    let mut it = input.non_empty();
    let first = it.next()?;
    let second = it.next()?;
    let combinable = |s: &ItemStack| s.count == 1 && item::max_damage(s) > 0;
    (first.item == second.item && combinable(first) && combinable(second))
        .then_some((first, second))
}

/// `TransmuteRecipe.createWithOriginalComponents`.
fn transmute(result: &TransmuteResult, input: &ItemStack, extra: i32) -> ItemStack {
    let item = result.item.unwrap_or(input.item);
    let mut out = input.clone();
    out.item = item;
    out.count = result.count.saturating_add(extra);
    // `ItemStackTemplate.apply`: the result's own components over the input's.
    for (t, v) in result.components.iter().flat_map(|c| c.iter()) {
        match v {
            Some(wire) => out.set_component(*t, wire.clone()),
            None => out.remove_component(*t),
        }
    }
    out
}

/// `StackedItemContents.canCraft` for shapeless recipes: every ingredient gets its own stack.
fn can_assign(ingredients: &[Ingredient], stacks: &[&ItemStack]) -> bool {
    fn augment(
        i: usize,
        ingredients: &[Ingredient],
        stacks: &[&ItemStack],
        seen: &mut [bool],
        owner: &mut [Option<usize>],
    ) -> bool {
        for (s, stack) in stacks.iter().enumerate() {
            let Some(ing) = ingredients.get(i) else {
                return false;
            };
            if seen.get(s).copied().unwrap_or(true) || !ing.test(stack) {
                continue;
            }
            if let Some(v) = seen.get_mut(s) {
                *v = true;
            }
            let current = owner.get(s).copied().flatten();
            if current.is_none_or(|o| augment(o, ingredients, stacks, seen, owner)) {
                if let Some(o) = owner.get_mut(s) {
                    *o = Some(i);
                }
                return true;
            }
        }
        false
    }
    // Bipartite matching (at most 9 × 9) with augmenting paths.
    let mut owner: Vec<Option<usize>> = vec![None; stacks.len()];
    for i in 0..ingredients.len() {
        let mut seen = vec![false; stacks.len()];
        if !augment(i, ingredients, stacks, &mut seen, &mut owner) {
            return false;
        }
    }
    true
}
