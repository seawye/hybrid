//! Brewing stands (`BrewingStandBlockEntity`): slots 0–2 bottles, 3 the reagent, 4 the fuel.
//! A brew takes 400 ticks and one use of fuel (blaze powder gives 20 uses); the recipes are the
//! data driven `brewing` recipes of 26.3.

#![allow(
    clippy::cast_possible_truncation,
    reason = "Vanilla's numeric casts: `as` truncates, saturates and rounds like Java's primitive conversions"
)]

use crate::hooks::EventKind;
use hybrid_base::BlockPos;
use hybrid_data::block::BlockState;
use hybrid_data::block::property::{HAS_BOTTLE_0, HAS_BOTTLE_1, HAS_BOTTLE_2};
use hybrid_data::names;
use hybrid_nbt::{Compound, Tag};

use crate::hooks::HookWorld;
use crate::inventory_events;
use crate::item::ItemStack;
use crate::state::level::Level;
use crate::state::level::block_entity::BlockEntity;

/// `LevelEvent.SOUND_BREWING_STAND_BREW`.
const BREW_FINISHED: i32 = 1035;
/// Uses of one blaze powder without data packs (`brewing/uses_default`).
const FUEL_USES: i32 = 20;

pub use crate::state::block::brewing::BrewingStand;

/// Paper's saved key of [`BrewingStand::recipe_time`].
pub const RECIPE_TIME_KEY: &str = "Paper.RecipeBrewTime";

/// Vanilla's brewing time in ticks.
pub const BREW_TIME: i32 = 400;

impl Default for BrewingStand {
    fn default() -> Self {
        BrewingStand {
            items: std::array::from_fn(|_| ItemStack::EMPTY),
            brew_time: 0,
            // A new stand's fields start at 0; loading defaults them to 400 and 20.
            total_brew_time: 0,
            fuel: 0,
            total_fuel: 0,
            speed: 1.0,
            ingredient: 0,
            last_bottles: [false; 3],
            custom_name: None,
            lock: None,
            recipe_time: BREW_TIME,
        }
    }
}

/// `PotionIngredient.isPotionInput`: a bottle a brewing stand takes.
pub fn is_potion_input(data: Option<&hybrid_gamedata::GameData>, stack: &ItemStack) -> bool {
    data.is_some_and(|d| {
        d.recipes.brewing.iter().any(|r| r.input.test(stack))
            || d.tags.item(
                stack.item,
                hybrid_data::tags::item::BREWING_POTION_INPUTS,
            )
    })
}

/// `BrewingStandMenu.FuelSlot.mayPlaceItem`: the `brewing_fuel` component (patched, removed or
/// the item's default: blaze powder).
pub fn is_fuel(stack: &ItemStack) -> bool {
    use hybrid_protocol::components::ids::BREWING_FUEL;
    hybrid_item::item_nbt::effective_component(stack, BREWING_FUEL).is_some()
        || default_fuel_unknown(stack)
}

/// Blaze powder where the item defaults cannot be converted (no registries: unit tests).
fn default_fuel_unknown(stack: &ItemStack) -> bool {
    use hybrid_protocol::components::ids::BREWING_FUEL;
    !hybrid_protocol::item::registries_installed()
        && crate::item::item_id(stack) == hybrid_data::item::ids::BLAZE_POWDER
        && !stack.patch().is_some_and(|p| p.is_removed(BREWING_FUEL))
}

/// `getUses` and `getSpeedMultiplier` of a fuel's `brewing_fuel` (the stack's or the item's
/// default): numbers, or `context_int_provider` and `context_float_provider` ids
/// (`brewing/uses_default`: 20, `brewing/speed_default`: 1).
fn fuel_values(level: &mut Level, pos: BlockPos, stack: &ItemStack) -> (i32, f32) {
    use hybrid_protocol::components::ids::BREWING_FUEL;
    let Some(v) = hybrid_item::item_nbt::effective_component(stack, BREWING_FUEL) else {
        return if default_fuel_unknown(stack) {
            (FUEL_USES, 1.0)
        } else {
            (0, 1.0)
        };
    };
    let v: &[u8] = &v;
    let mut r = hybrid_protocol::codec::Reader::new(v);
    let uses = crate::recipe::read_resolvable(&mut r, false);
    let speed = crate::recipe::read_resolvable(&mut r, true);
    let uses = match uses {
        Some(serde_json::Value::String(id)) => match level.game_data() {
            // Without data (unit tests): blaze powder's default.
            None => FUEL_USES,
            Some(d) => match d.compostables.get(&id).cloned() {
                Some(p) => {
                    let state = level.block(pos);
                    let mut random = level.lend_random();
                    let uses = crate::block::composter::provider_at(
                        &p,
                        level,
                        pos,
                        None,
                        state,
                        &mut random,
                    );
                    level.restore_random(random);
                    uses
                }
                // Data without the provider registry (unit tests): Vanilla's default.
                None if id == names::context_int_provider::BREWING_USES_DEFAULT => FUEL_USES,
                None => 0,
            },
        },
        Some(n) => n.as_i64().and_then(|n| i32::try_from(n).ok()).unwrap_or(0),
        None => 0,
    };
    let speed = match (speed, level.game_data()) {
        (Some(s), Some(d)) => d.recipes.resolve_float(&s),
        (Some(s), None) => s.as_f64().map_or(1.0, |s| s as f32),
        (None, _) => 1.0,
    };
    (uses, speed)
}

/// Whether the stack is a reagent of some brewing recipe.
pub fn is_reagent(data: Option<&hybrid_gamedata::GameData>, stack: &ItemStack) -> bool {
    data.is_some_and(|d| d.recipes.is_brewing_reagent(stack))
}

impl BrewingStand {
    /// The menu's data slots.
    pub fn data(&self, index: usize) -> i32 {
        match index {
            0 => self.brew_time,
            1 => self.fuel,
            2 => self.total_brew_time,
            3 => self.total_fuel,
            _ => 0,
        }
    }

    /// `canPlaceItem`.
    pub fn can_place_item(
        &self,
        data: Option<&hybrid_gamedata::GameData>,
        slot: usize,
        stack: &ItemStack,
    ) -> bool {
        match slot {
            4 => is_fuel(stack),
            3 => is_reagent(data, stack),
            _ => {
                is_potion_input(data, stack)
                    && self.items.get(slot).is_some_and(ItemStack::is_empty)
            }
        }
    }

    /// Loads the stored fields.
    pub fn load(&mut self, nbt: &Compound) {
        let int = |k: &str| {
            nbt.get(k)
                .and_then(Tag::as_i64)
                .and_then(|v| i32::try_from(v).ok())
        };
        self.lock = super::lock::load(nbt);
        self.custom_name = super::container::load_name(nbt);
        super::container::load_items(nbt, &mut self.items);
        self.brew_time = int("BrewTime").unwrap_or(0);
        self.total_brew_time = int("total_brew_time").unwrap_or(400);
        if self.brew_time > 0 {
            self.ingredient = self.items[3].item;
        }
        self.fuel = int("Fuel").unwrap_or(0);
        self.total_fuel = int("total_fuel").unwrap_or(FUEL_USES);
        self.speed = match nbt.get("speed_multiplier") {
            Some(Tag::Float(v)) => *v,
            _ => 1.0,
        };
        // Paper's key, kept and saved with the other foreign keys of the block entity.
        self.recipe_time = match nbt.get(RECIPE_TIME_KEY) {
            Some(Tag::Int(t)) if *t > 0 => *t,
            _ => BREW_TIME,
        };
    }

    /// Saves the stored fields.
    pub fn save(&self, out: &mut Compound) {
        super::lock::save(&self.lock, out);
        super::container::save_name(&self.custom_name, out);
        out.insert("BrewTime", Tag::Int(self.brew_time));
        out.insert("total_brew_time", Tag::Int(self.total_brew_time));
        super::container::save_items_always(&self.items, out);
        out.insert("Fuel", Tag::Int(self.fuel));
        out.insert("total_fuel", Tag::Int(self.total_fuel));
        out.insert("speed_multiplier", Tag::Float(self.speed));
    }
}

/// `BREW` before a brewing stand brews: `None` when cancelled, else the three bottle slots
/// as plugins replace them (`None`: unchanged). The results go to plugins as a list of the
/// three slots (`{}` for an empty one), and a replacement list fills them in that order.
#[allow(
    clippy::option_option,
    reason = "None: absent; Some(None): present but empty, like Vanilla's optional of an optional"
)]
fn brew_event(
    data: &hybrid_gamedata::GameData,
    hooks: &dyn crate::hooks::GameHooks,
    pos: BlockPos,
    state: BlockState,
    items: &[ItemStack],
    reagent: &ItemStack,
) -> Option<Option<[ItemStack; 3]>> {
    use hybrid_nbt::{List, Tag};
    let results: [ItemStack; 3] = std::array::from_fn(|slot| {
        let bottle = items.get(slot).cloned().unwrap_or_default();
        data.recipes
            .brewing_for(Some(data), &bottle, reagent)
            .map_or(bottle, |r| r.output.clone())
    });
    let list = results
        .iter()
        .map(|s| {
            Tag::Compound(if s.is_empty() {
                hybrid_nbt::Compound::new()
            } else {
                hybrid_item::item_nbt::stack_to_nbt(s)
            })
        })
        .collect();
    let mut ev = crate::hooks::Event {
        pos,
        state: Some(state),
        item: hybrid_nbt::snbt::to_string(&Tag::List(List(list))),
        ..crate::hooks::Event::new(EventKind::Brew)
    };
    hooks.event(crate::hooks::HookWorld::NONE, &mut ev);
    if ev.cancelled {
        return None;
    }
    let Some(Ok(Tag::List(list))) = ev.item_out.as_deref().map(hybrid_nbt::snbt::parse) else {
        return Some(None);
    };
    // A bottle slot holds one item.
    Some(Some(std::array::from_fn(|slot| match list.0.get(slot) {
        Some(Tag::Compound(c)) => {
            let stack = hybrid_item::item_nbt::stack_from_nbt(c);
            if stack.is_empty() {
                stack
            } else {
                stack.with_count(1)
            }
        }
        _ => ItemStack::EMPTY,
    })))
}

/// `BrewingStandBlockEntity.serverTick`.
pub fn server_tick(level: &mut Level, pos: BlockPos, state: BlockState) {
    let level_data = level.game_data_arc().cloned();
    let Some(data) = level_data.as_deref() else {
        return;
    };
    let recipes = &data.recipes;
    let hooks = level.hooks_for(EventKind::Brew);
    let start_hooks = level.hooks_for(EventKind::BrewingStart);
    // The timers and the fuel uses are no slots: only a tick that changes the stacks
    // (`contents`) counts as a change for the hoppers at the stand.
    let Some(BlockEntity::BrewingStand(stand)) = level.block_entities.get_mut_unchanged(pos) else {
        return;
    };
    let mut changed = false;
    let mut contents = false;
    if stand.fuel <= 0 && is_fuel(&stand.items[4]) {
        let fuel = stand.items[4].clone();
        let (uses, speed) = fuel_values(level, pos, &fuel);
        // Bukkit's `BrewingStandFuelEvent`: a cancelled one ends the tick (Paper returns from
        // `serverTick`); plugins may change the uses and keep the fuel item (no uses keep it
        // too).
        let (uses, consume) = match level.hooks_for(EventKind::BrewingFuel) {
            None => (uses, true),
            Some(hooks) => {
                match inventory_events::brewing_fuel(
                    &*hooks,
                    HookWorld::of(level),
                    pos,
                    &fuel,
                    uses,
                ) {
                    Some((uses, consume)) => (uses, consume && uses > 0),
                    None => return,
                }
            }
        };
        let Some(BlockEntity::BrewingStand(stand)) = level.block_entities.get_mut_unchanged(pos)
        else {
            return;
        };
        stand.fuel = uses;
        stand.total_fuel = uses;
        stand.speed = speed;
        changed = true;
        if consume {
            contents = true;
            stand.items[4].shrink(1);
            // The fuel's crafting remainder replaces a used-up fuel, else it drops.
            let rest = crate::recipe::crafting_remainder(fuel.item).map(|r| ItemStack::new(r, 1));
            if let Some(r) = rest {
                if stand.items[4].is_empty() {
                    stand.items[4] = r;
                } else {
                    super::container::drop_item_stack(level, pos, r);
                }
            }
        }
    }
    let Some(BlockEntity::BrewingStand(stand)) = level.block_entities.get_mut_unchanged(pos) else {
        return;
    };
    let reagent = stand.items[3].clone();
    let brewable = !reagent.is_empty()
        && recipes.is_brewing_reagent(&reagent)
        && stand.items[..3]
            .iter()
            .any(|b| recipes.brewing_for(Some(data), b, &reagent).is_some());
    let mut finished = false;
    let mut remainder = None;
    if stand.brew_time > 0 {
        stand.brew_time -= 1;
        // Bukkit's `BrewEvent`: plugins may cancel the brew or change its results.
        let plugin = match hooks.as_deref() {
            Some(h) if stand.brew_time == 0 && brewable => {
                brew_event(data, h, pos, state, &stand.items, &reagent)
            }
            _ => Some(None),
        };
        if let (0, true, Some(plugin_results)) = (stand.brew_time, brewable, plugin) {
            // `doBrew`.
            for slot in 0..3 {
                if let Some(r) = recipes.brewing_for(Some(data), &stand.items[slot], &reagent) {
                    stand.items[slot] = r.output.clone();
                }
            }
            if let Some(results) = plugin_results {
                stand.items[..3].clone_from_slice(&results);
            }
            let rest = crate::recipe::crafting_remainder(reagent.item);
            stand.items[3].shrink(1);
            if let Some(r) = rest {
                if stand.items[3].is_empty() {
                    stand.items[3] = ItemStack::new(r, 1);
                } else {
                    remainder = Some(ItemStack::new(r, 1));
                }
            }
            finished = true;
            contents = true;
        } else if !brewable || reagent.item != stand.ingredient {
            stand.brew_time = 0;
        }
        changed = true;
    } else if brewable && stand.fuel > 0 {
        let speed = if stand.speed > 0.0 { stand.speed } else { 1.0 };
        stand.fuel -= 1;
        #[allow(
            clippy::cast_precision_loss,
            reason = "Vanilla's float division; brew times stay far below 2^24"
        )]
        let mut time = (stand.recipe_time as f32 / speed).ceil() as i32;
        // Bukkit's `BrewingStartEvent`: plugins may change the brew time.
        if let Some(hooks) = &start_hooks {
            time = inventory_events::cook_start(
                &**hooks,
                HookWorld::NONE,
                EventKind::BrewingStart,
                pos,
                state,
                &reagent,
                "",
                time,
            );
        }
        stand.brew_time = time;
        stand.total_brew_time = time;
        stand.ingredient = reagent.item;
        changed = true;
    }
    let bottles = [0, 1, 2].map(|i| !stand.items[i].is_empty());
    let bottles_changed = bottles != stand.last_bottles;
    stand.last_bottles = bottles;
    if let Some(r) = remainder {
        super::container::drop_item_stack(level, pos, r);
    }
    if finished {
        level.level_event(None, BREW_FINISHED, pos, 0);
    }
    if contents {
        level.block_entities.mark_changed(pos);
    }
    if changed {
        super::container::set_changed(level, pos);
    }
    if bottles_changed {
        let mut new = state;
        for (property, has) in [HAS_BOTTLE_0, HAS_BOTTLE_1, HAS_BOTTLE_2]
            .into_iter()
            .zip(bottles)
        {
            new = new.set(property, has);
        }
        level.set_block(pos, new, crate::update::CLIENTS);
    }
}
