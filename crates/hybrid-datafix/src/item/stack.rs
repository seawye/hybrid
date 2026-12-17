//! Upgrade of one item stack: legacy tag fields become data components.

use super::super::{
    bool_or, double_or, dye_color, empty, get_str, id_of, int_or, list_of, number, tag_eq, text,
};
use super::{
    BUCKETED_MOB_TAGS, Stack, attribute_modifier, block_predicate, block_state_tag, filtered_text,
    firework_explosion, map_decoration, profile,
};
use hybrid_nbt::{Compound, Tag};

impl Stack {
    fn is(&self, id: &str) -> bool {
        self.id == id
    }

    fn set(&mut self, component: &str, value: impl Into<Tag>) {
        self.components.insert(component, value);
    }

    fn set_opt(&mut self, component: &str, value: Option<Tag>) {
        if let Some(value) = value {
            self.components.insert(component, value);
        }
    }

    /// `moveTagToComponent` with a default that is not stored.
    fn move_default(&mut self, key: &str, component: &str, default: &Tag) {
        if let Some(value) = self.tag.remove(key)
            && !tag_eq(&value, default)
        {
            self.set(component, value);
        }
    }

    fn move_to(&mut self, key: &str, component: &str) {
        let value = self.tag.remove(key);
        self.set_opt(component, value);
    }

    /// `moveTagInto`.
    fn move_into(&mut self, key: &str, target: &mut Compound, to: &str) {
        if let Some(value) = self.tag.remove(key) {
            target.insert(to, value);
        }
    }

    /// `fixSubTag`: `fix` the compound `key` (an empty one if missing and `when_missing`), drop
    /// it if it ends up empty.
    fn fix_sub_tag(
        &mut self,
        key: &str,
        when_missing: bool,
        fix: impl FnOnce(&mut Self, &mut Compound),
    ) {
        let value = self.tag.remove(key);
        if value.is_none() && !when_missing {
            return;
        }
        let mut map = match value {
            Some(Tag::Compound(map)) => map,
            Some(other) => {
                self.tag.insert(key, other);
                return;
            }
            None => Compound::new(),
        };
        fix(self, &mut map);
        if !map.is_empty() {
            self.tag.insert(key, map);
        }
    }

    pub(super) fn fix(&mut self) {
        let hide = int_or(self.tag.remove("HideFlags").as_ref(), 0);
        self.move_default("Damage", "minecraft:damage", &Tag::Int(0));
        self.move_default("RepairCost", "minecraft:repair_cost", &Tag::Int(0));
        self.move_to("CustomModelData", "minecraft:custom_model_data");
        if let Some(state) = self.tag.remove("BlockStateTag") {
            self.set("minecraft:block_state", block_state_tag(state));
        }
        self.move_to("EntityTag", "minecraft:entity_data");
        self.fix_sub_tag("BlockEntityTag", true, |stack, data| {
            let id = id_of(data, "id");
            stack.block_entity_tag(data, &id);
            if data.len() == 1 && data.get("id").is_some() {
                data.remove("id");
            }
        });
        self.move_to("BlockEntityTag", "minecraft:block_entity_data");
        if bool_or(self.tag.remove("Unbreakable").as_ref(), false) {
            let mut component = Compound::new();
            if hide & 4 != 0 {
                component.insert("show_in_tooltip", false);
            }
            self.set("minecraft:unbreakable", component);
        }
        self.enchantments("Enchantments", "minecraft:enchantments", hide & 1 != 0);
        if self.is("minecraft:enchanted_book") {
            self.enchantments(
                "StoredEnchantments",
                "minecraft:stored_enchantments",
                hide & 32 != 0,
            );
        }
        self.fix_sub_tag("display", true, |stack, display| {
            stack.display(display, hide);
        });
        self.block_predicates("CanDestroy", "minecraft:can_break", hide & 8 != 0);
        self.block_predicates("CanPlaceOn", "minecraft:can_place_on", hide & 16 != 0);
        self.attribute_modifiers(hide & 2 != 0);
        if let Some(mut trim) = self.tag.remove("Trim") {
            if hide & 128 != 0
                && let Tag::Compound(trim) = &mut trim
            {
                trim.insert("show_in_tooltip", false);
            }
            self.set("minecraft:trim", trim);
        }
        if hide & 32 != 0 {
            self.set("minecraft:hide_additional_tooltip", empty());
        }
        if self.is("minecraft:crossbow") {
            self.tag.remove("Charged");
            self.move_default(
                "ChargedProjectiles",
                "minecraft:charged_projectiles",
                &list_of(Vec::new()),
            );
        }
        if self.is("minecraft:bundle") {
            self.move_default("Items", "minecraft:bundle_contents", &list_of(Vec::new()));
        }
        if self.is("minecraft:filled_map") {
            self.move_to("map", "minecraft:map_id");
            let mut decorations = Compound::new();
            if let Some(Tag::List(list)) = self.tag.remove("Decorations") {
                for decoration in &list.0 {
                    let Tag::Compound(decoration) = decoration else {
                        continue;
                    };
                    let id = get_str(decoration, "id").unwrap_or("").to_owned();
                    if decorations.get(&id).is_some() {
                        continue;
                    }
                    let mut value = Compound::new();
                    value.insert("type", map_decoration(int_or(decoration.get("type"), 0)));
                    value.insert("x", double_or(decoration.get("x"), 0.0));
                    value.insert("z", double_or(decoration.get("z"), 0.0));
                    value.insert("rotation", double_or(decoration.get("rot"), 0.0) as f32);
                    decorations.insert(id, value);
                }
            }
            if !decorations.is_empty() {
                self.set("minecraft:map_decorations", decorations);
            }
        }
        if matches!(
            self.id.as_str(),
            "minecraft:potion"
                | "minecraft:splash_potion"
                | "minecraft:lingering_potion"
                | "minecraft:tipped_arrow"
        ) {
            let mut contents = Compound::new();
            if let Some(Tag::String(potion)) = self.tag.remove("Potion")
                && potion != "minecraft:empty"
            {
                contents.insert("potion", potion);
            }
            self.move_into("CustomPotionColor", &mut contents, "custom_color");
            self.move_into("custom_potion_effects", &mut contents, "custom_effects");
            if !contents.is_empty() {
                self.set("minecraft:potion_contents", contents);
            }
        }
        self.fix_books_and_more();
    }

    /// The part of [`Self::fix`] from the books on: components of single items.
    fn fix_books_and_more(&mut self) {
        if self.is("minecraft:writable_book")
            && let Some(pages) = self.book_pages()
        {
            let mut content = Compound::new();
            content.insert("pages", pages);
            self.set("minecraft:writable_book_content", content);
        }
        if self.is("minecraft:written_book") {
            let pages = self.book_pages();
            let title = match self.tag.remove("title") {
                Some(Tag::String(title)) => title,
                _ => String::new(),
            };
            let filtered = match self.tag.remove("filtered_title") {
                Some(Tag::String(title)) => Some(title),
                _ => None,
            };
            let mut content = Compound::new();
            content.insert("title", filtered_text(title, filtered));
            self.move_into("author", &mut content, "author");
            self.move_into("resolved", &mut content, "resolved");
            self.move_into("generation", &mut content, "generation");
            if let Some(pages) = pages {
                content.insert("pages", pages);
            }
            self.set("minecraft:written_book_content", content);
        }
        if self.is("minecraft:suspicious_stew") {
            self.move_to("effects", "minecraft:suspicious_stew_effects");
        }
        if self.is("minecraft:debug_stick") {
            self.move_to("DebugProperty", "minecraft:debug_stick_state");
        }
        if matches!(
            self.id.as_str(),
            "minecraft:pufferfish_bucket"
                | "minecraft:salmon_bucket"
                | "minecraft:cod_bucket"
                | "minecraft:tropical_fish_bucket"
                | "minecraft:axolotl_bucket"
                | "minecraft:tadpole_bucket"
        ) {
            let mut data = Compound::new();
            for key in BUCKETED_MOB_TAGS {
                self.move_into(key, &mut data, key);
            }
            if !data.is_empty() {
                self.set("minecraft:bucket_entity_data", data);
            }
        }
        if self.is("minecraft:goat_horn") {
            self.move_to("instrument", "minecraft:instrument");
        }
        if self.is("minecraft:knowledge_book") {
            self.move_to("Recipes", "minecraft:recipes");
        }
        if self.is("minecraft:compass") {
            self.lodestone_tracker();
        }
        if self.is("minecraft:firework_rocket") {
            self.fix_sub_tag("Fireworks", false, |stack, fireworks| {
                let explosions = match fireworks.remove("Explosions") {
                    Some(Tag::List(list)) => list.0.into_iter().map(firework_explosion).collect(),
                    _ => Vec::new(),
                };
                // `(byte)` of an int.
                let flight = int_or(fireworks.remove("Flight").as_ref(), 0) as i8;
                let mut component = Compound::new();
                component.insert("explosions", list_of(explosions));
                component.insert("flight_duration", flight);
                stack.set("minecraft:fireworks", component);
            });
        }
        if self.is("minecraft:firework_star") {
            self.fix_sub_tag("Explosion", false, |stack, explosion| {
                stack.set(
                    "minecraft:firework_explosion",
                    firework_explosion(Tag::Compound(explosion.clone())),
                );
                for key in ["Type", "Colors", "FadeColors", "Trail", "Flicker"] {
                    explosion.remove(key);
                }
            });
        }
        if self.is("minecraft:player_head")
            && let Some(owner) = self.tag.remove("SkullOwner")
        {
            self.set("minecraft:profile", profile(&owner));
        }
    }

    /// `fixBlockEntityTag`.
    fn block_entity_tag(&mut self, data: &mut Compound, id: &str) {
        let lock = data.remove("Lock");
        self.set_opt("minecraft:lock", lock);
        if let Some(loot_table) = data.remove("LootTable") {
            let mut loot = Compound::new();
            loot.insert("loot_table", loot_table);
            let seed = data
                .remove("LootTableSeed")
                .as_ref()
                .and_then(Tag::as_i64)
                .unwrap_or(0);
            if seed != 0 {
                loot.insert("seed", seed);
            }
            self.set("minecraft:container_loot", loot);
        } else {
            data.remove("LootTableSeed");
        }
        match id {
            "minecraft:skull" => {
                let sound = data.remove("note_block_sound");
                self.set_opt("minecraft:note_block_sound", sound);
            }
            "minecraft:decorated_pot" => {
                let sherds = data.remove("sherds");
                self.set_opt("minecraft:pot_decorations", sherds);
                if let Some(item) = data.remove("item") {
                    let mut entry = Compound::new();
                    entry.insert("slot", 0);
                    entry.insert("item", item);
                    self.set("minecraft:container", list_of(vec![Tag::Compound(entry)]));
                }
            }
            "minecraft:banner" => {
                let patterns = data.remove("patterns");
                self.set_opt("minecraft:banner_patterns", patterns);
                if let Some(base) = data.remove("Base").as_ref().and_then(number) {
                    self.set("minecraft:base_color", dye_color(base as i32));
                }
            }
            "minecraft:shulker_box"
            | "minecraft:chest"
            | "minecraft:trapped_chest"
            | "minecraft:furnace"
            | "minecraft:ender_chest"
            | "minecraft:dispenser"
            | "minecraft:dropper"
            | "minecraft:brewing_stand"
            | "minecraft:hopper"
            | "minecraft:barrel"
            | "minecraft:smoker"
            | "minecraft:blast_furnace"
            | "minecraft:campfire"
            | "minecraft:chiseled_bookshelf"
            | "minecraft:crafter" => {
                let items: Vec<Tag> = match data.remove("Items") {
                    Some(Tag::List(list)) => list
                        .0
                        .into_iter()
                        .map(|item| {
                            let mut entry = Compound::new();
                            let mut item = match item {
                                Tag::Compound(item) => item,
                                _ => Compound::new(),
                            };
                            // `asByte` & 255.
                            let slot = i32::from(int_or(item.get("Slot"), 0) as i8 as u8);
                            item.remove("Slot");
                            entry.insert("slot", slot);
                            entry.insert("item", item);
                            Tag::Compound(entry)
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                if !items.is_empty() {
                    self.set("minecraft:container", list_of(items));
                }
            }
            "minecraft:beehive" => {
                let bees = data.remove("bees");
                self.set_opt("minecraft:bees", bees);
            }
            _ => {}
        }
    }

    fn enchantments(&mut self, key: &str, component: &str, hide: bool) {
        let raw = self.tag.remove(key);
        let mut levels = Compound::new();
        let mut any = false;
        for entry in raw
            .as_ref()
            .and_then(|t| match t {
                Tag::List(list) => Some(&list.0),
                _ => None,
            })
            .into_iter()
            .flatten()
        {
            let Tag::Compound(entry) = entry else {
                continue;
            };
            let (Some(id), Some(level)) = (get_str(entry, "id"), entry.get("lvl").and_then(number))
            else {
                continue;
            };
            let level = (level as i32).clamp(0, 255);
            if level > 0 {
                levels.insert(id, level);
                any = true;
            }
        }
        if any || hide {
            let mut value = Compound::new();
            value.insert("levels", levels);
            if hide {
                value.insert("show_in_tooltip", false);
            }
            self.set(component, value);
        }
        if raw.is_some() && !any {
            self.set("minecraft:enchantment_glint_override", true);
        }
    }

    fn display(&mut self, display: &mut Compound, hide: i32) {
        if let Some(name) = display.get("Name").filter(|n| text::is_strict_json(n)) {
            self.set("minecraft:custom_name", name.clone());
        }
        if let Some(lore) = display.get("Lore") {
            let lines = match lore {
                Tag::List(list) => list
                    .0
                    .iter()
                    .filter(|l| text::is_strict_json(l))
                    .cloned()
                    .collect(),
                _ => Vec::new(),
            };
            self.set("minecraft:lore", list_of(lines));
        }
        let color = display.get("color").and_then(number);
        let hide_dye = hide & 64 != 0;
        if color.is_some() || hide_dye {
            let mut dyed = Compound::new();
            dyed.insert("rgb", color.map_or(10_511_680, |c| c as i32));
            if hide_dye {
                dyed.insert("show_in_tooltip", false);
            }
            self.set("minecraft:dyed_color", dyed);
        }
        if let Some(key) = get_str(display, "LocName") {
            self.set("minecraft:item_name", text::translatable_json(key));
        }
        if self.is("minecraft:filled_map") {
            let color = display.remove("MapColor");
            self.set_opt("minecraft:map_color", color);
        }
        for key in ["Name", "Lore", "color", "LocName"] {
            display.remove(key);
        }
    }

    fn block_predicates(&mut self, key: &str, component: &str, hide: bool) {
        let Some(old) = self.tag.remove(key) else {
            return;
        };
        let predicates = match old {
            Tag::List(list) => list
                .0
                .into_iter()
                .map(|value| match value {
                    Tag::String(s) => block_predicate(&s),
                    other => other,
                })
                .collect(),
            _ => Vec::new(),
        };
        let mut value = Compound::new();
        value.insert("predicates", list_of(predicates));
        if hide {
            value.insert("show_in_tooltip", false);
        }
        self.set(component, value);
    }

    fn attribute_modifiers(&mut self, hide: bool) {
        let Some(old) = self.tag.remove("AttributeModifiers") else {
            return;
        };
        let modifiers = match old {
            Tag::List(list) => list.0.iter().map(attribute_modifier).collect(),
            _ => Vec::new(),
        };
        let mut value = Compound::new();
        value.insert("modifiers", list_of(modifiers));
        if hide {
            value.insert("show_in_tooltip", false);
        }
        self.set("minecraft:attribute_modifiers", value);
    }

    /// `fixBookPages`.
    fn book_pages(&mut self) -> Option<Tag> {
        let pages: Vec<String> = match self.tag.remove("pages") {
            Some(Tag::List(list)) => list
                .0
                .into_iter()
                .map(|p| match p {
                    Tag::String(s) => s,
                    _ => String::new(),
                })
                .collect(),
            _ => Vec::new(),
        };
        let filtered = match self.tag.remove("filtered_pages") {
            Some(Tag::Compound(map)) => map,
            _ => Compound::new(),
        };
        if pages.is_empty() {
            return None;
        }
        let pages = pages
            .into_iter()
            .enumerate()
            .map(|(i, page)| {
                let filtered = get_str(&filtered, &i.to_string()).map(str::to_owned);
                Tag::Compound(filtered_text(page, filtered))
            })
            .collect();
        Some(list_of(pages))
    }

    fn lodestone_tracker(&mut self) {
        let pos = self.tag.remove("LodestonePos");
        let dimension = self.tag.remove("LodestoneDimension");
        if pos.is_none() && dimension.is_none() {
            return;
        }
        let tracked = bool_or(self.tag.remove("LodestoneTracked").as_ref(), true);
        let mut component = Compound::new();
        if let (Some(pos), Some(dimension)) = (pos, dimension) {
            let mut target = Compound::new();
            target.insert("pos", pos);
            target.insert("dimension", dimension);
            component.insert("target", target);
        }
        if !tracked {
            component.insert("tracked", false);
        }
        self.set("minecraft:lodestone_tracker", component);
    }
}
