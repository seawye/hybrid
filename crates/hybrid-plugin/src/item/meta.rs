//! [`ItemMeta`]: typed item components, written as Vanilla saves them.

use std::fmt::Write as _;

use crate::color::Color;
use crate::text::Text;
use crate::view::EquipmentSlot;
use crate::{Uuid, abi};

/// Data components to put on a stack, as Paper's `ItemMeta` sets them: build it once, then
/// [`ItemStack::with`](crate::ItemStack::with) or [`ItemStack::apply`](crate::ItemStack::apply).
/// Each setter replaces the component it names; the host checks the values when they are
/// applied (an unknown enchantment or attribute fails there).
///
/// ```no_run
/// # use hybrid_plugin::prelude::*;
/// # fn f() -> Result<()> {
/// let sword = ItemStack::of("minecraft:diamond_sword", 1)?.with(
///     &ItemMeta::new()
///         .name(text!("<gold>Excalibur"))
///         .lore([Text::plain("Pulled from a stone")])
///         .enchant("minecraft:sharpness", 5)
///         .unbreakable(),
/// )?;
/// # Ok(()) }
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemMeta {
    components: Vec<(String, String)>,
    enchantments: Vec<(String, u32)>,
    stored: Vec<(String, u32)>,
    attributes: Vec<AttributeModifier>,
    hidden: Vec<String>,
    hide_tooltip: bool,
}

impl ItemMeta {
    /// No components.
    #[must_use]
    pub fn new() -> ItemMeta {
        ItemMeta::default()
    }

    /// A component as SNBT, by name (`minecraft:max_stack_size`, `"16"`); empty removes it.
    #[must_use]
    pub fn component(mut self, name: &str, snbt: impl Into<String>) -> ItemMeta {
        let name = name.to_owned();
        let snbt = snbt.into();
        match self
            .components
            .iter_mut()
            .find(|(n, _)| same_name(n, &name))
        {
            Some(entry) => entry.1 = snbt,
            None => self.components.push((name, snbt)),
        }
        self
    }

    /// Removes a component (also one the item type has by default).
    #[must_use]
    pub fn remove(self, name: &str) -> ItemMeta {
        self.component(name, "")
    }

    /// The custom name (`custom_name`; Paper's `displayName`).
    #[must_use]
    pub fn name(self, name: impl Into<Text>) -> ItemMeta {
        let snbt = text_snbt(&name.into());
        self.component("custom_name", snbt)
    }

    /// The item name, shown when it has no custom name and not italic (`item_name`).
    #[must_use]
    pub fn item_name(self, name: impl Into<Text>) -> ItemMeta {
        let snbt = text_snbt(&name.into());
        self.component("item_name", snbt)
    }

    /// The lore lines (`lore`, up to 256).
    #[must_use]
    pub fn lore<T: Into<Text>>(self, lines: impl IntoIterator<Item = T>) -> ItemMeta {
        let mut snbt = String::from("[");
        for (i, line) in lines.into_iter().enumerate() {
            if i > 0 {
                snbt.push(',');
            }
            snbt.push_str(&text_snbt(&line.into()));
        }
        snbt.push(']');
        self.component("lore", snbt)
    }

    /// Adds an enchantment (`enchantments`; `minecraft:sharpness`, levels 1–255); a second
    /// one of the same kind replaces the first.
    #[must_use]
    pub fn enchant(mut self, enchantment: &str, level: u32) -> ItemMeta {
        put_level(&mut self.enchantments, enchantment, level);
        self
    }

    /// Adds an enchantment an enchanted book stores (`stored_enchantments`).
    #[must_use]
    pub fn store_enchant(mut self, enchantment: &str, level: u32) -> ItemMeta {
        put_level(&mut self.stored, enchantment, level);
        self
    }

    /// Whether it glints whatever its enchantments (`enchantment_glint_override`).
    #[must_use]
    pub fn glint(self, glint: bool) -> ItemMeta {
        self.component("enchantment_glint_override", bool_snbt(glint))
    }

    /// Its model data (`custom_model_data`).
    #[must_use]
    pub fn model_data(self, data: &CustomModelData) -> ItemMeta {
        self.component("custom_model_data", data.snbt())
    }

    /// One float of model data, as Paper's `setCustomModelData(int)` writes it.
    #[must_use]
    pub fn custom_model_data(self, value: f32) -> ItemMeta {
        self.model_data(&CustomModelData::new().float(value))
    }

    /// Never takes damage (`unbreakable`).
    #[must_use]
    pub fn unbreakable(self) -> ItemMeta {
        self.component("unbreakable", "{}")
    }

    /// Adds an attribute modifier (`attribute_modifiers`); the item's default modifiers no
    /// longer apply once it has any, as in Vanilla.
    #[must_use]
    pub fn attribute(mut self, modifier: AttributeModifier) -> ItemMeta {
        self.attributes.push(modifier);
        self
    }

    /// Its player head profile (`profile`).
    #[must_use]
    pub fn profile(self, profile: &Profile) -> ItemMeta {
        self.component("profile", profile.snbt())
    }

    /// Its potion, colour and effects (`potion_contents`).
    #[must_use]
    pub fn potion(self, potion: &Potion) -> ItemMeta {
        self.component("potion_contents", potion.snbt())
    }

    /// Its dye colour, for leather armour, wolf armour and the like (`dyed_color`).
    #[must_use]
    pub fn color(self, color: Color) -> ItemMeta {
        self.component("dyed_color", color.value().to_string())
    }

    /// Hides its whole tooltip (`tooltip_display`).
    #[must_use]
    pub fn hide_tooltip(mut self) -> ItemMeta {
        self.hide_tooltip = true;
        self
    }

    /// Hides one component's lines in its tooltip (`tooltip_display`; `minecraft:enchantments`,
    /// `minecraft:attribute_modifiers`, ...; Paper's `ItemFlag`s).
    #[must_use]
    pub fn hide(mut self, component: &str) -> ItemMeta {
        let name = component.to_owned();
        if !self.hidden.iter().any(|h| same_name(h, &name)) {
            self.hidden.push(name);
        }
        self
    }

    /// The tooltip style (`tooltip_style`, a resource pack id).
    #[must_use]
    pub fn tooltip_style(self, style: &str) -> ItemMeta {
        self.component("tooltip_style", quote(style))
    }

    /// The model (`item_model`).
    #[must_use]
    pub fn model(self, model: &str) -> ItemMeta {
        self.component("item_model", quote(model))
    }

    /// The rarity, which colours the name.
    #[must_use]
    pub fn rarity(self, rarity: Rarity) -> ItemMeta {
        self.component("rarity", quote(rarity.name()))
    }

    /// The most items of one stack (1–99; `max_stack_size`).
    #[must_use]
    pub fn max_stack_size(self, size: u32) -> ItemMeta {
        self.component("max_stack_size", size.to_string())
    }

    /// The durability (`max_damage`).
    #[must_use]
    pub fn max_damage(self, damage: u32) -> ItemMeta {
        self.component("max_damage", damage.to_string())
    }

    /// The damage taken (`damage`).
    #[must_use]
    pub fn damage(self, damage: u32) -> ItemMeta {
        self.component("damage", damage.to_string())
    }

    /// The anvil repair cost (`repair_cost`).
    #[must_use]
    pub fn repair_cost(self, cost: u32) -> ItemMeta {
        self.component("repair_cost", cost.to_string())
    }

    /// Makes it food (`food`; also needs [`ItemMeta::consumable`] to be eaten).
    #[must_use]
    pub fn food(self, food: &Food) -> ItemMeta {
        self.component("food", food.snbt())
    }

    /// Makes it consumable (`consumable`).
    #[must_use]
    pub fn consumable(self, consumable: &Consumable) -> ItemMeta {
        self.component("consumable", consumable.snbt())
    }

    /// Makes it equippable (`equippable`).
    #[must_use]
    pub fn equippable(self, equippable: &Equippable) -> ItemMeta {
        self.component("equippable", equippable.snbt())
    }

    /// The components as `(name, SNBT)`, in the order they are applied (empty SNBT: removed).
    pub fn components(&self) -> Vec<(String, String)> {
        let mut all = self.components.clone();
        let mut put = |name: &str, snbt: String| match all.iter_mut().find(|(n, _)| n == name) {
            Some(entry) => entry.1 = snbt,
            None => all.push((name.to_owned(), snbt)),
        };
        if !self.enchantments.is_empty() {
            put("minecraft:enchantments", levels_snbt(&self.enchantments));
        }
        if !self.stored.is_empty() {
            put("minecraft:stored_enchantments", levels_snbt(&self.stored));
        }
        if !self.attributes.is_empty() {
            put(
                "minecraft:attribute_modifiers",
                list(self.attributes.iter().map(AttributeModifier::snbt)),
            );
        }
        if self.hide_tooltip || !self.hidden.is_empty() {
            let mut c = Compound::new();
            if self.hide_tooltip {
                c.raw("hide_tooltip", "true");
            }
            if !self.hidden.is_empty() {
                c.raw(
                    "hidden_components",
                    &list(self.hidden.iter().map(|h| quote(h))),
                );
            }
            put("minecraft:tooltip_display", c.end());
        }
        all
    }
}

fn put_level(levels: &mut Vec<(String, u32)>, enchantment: &str, level: u32) {
    let name = enchantment.to_owned();
    match levels.iter_mut().find(|(n, _)| same_name(n, &name)) {
        Some(entry) => entry.1 = level,
        None => levels.push((name, level)),
    }
}

fn levels_snbt(levels: &[(String, u32)]) -> String {
    let mut c = Compound::new();
    for (name, level) in levels {
        c.raw(name, &level.to_string());
    }
    c.end()
}

/// The rarity of an item, which colours its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rarity {
    /// White.
    Common,
    /// Yellow.
    Uncommon,
    /// Aqua.
    Rare,
    /// Light purple.
    Epic,
}

impl Rarity {
    fn name(self) -> &'static str {
        match self {
            Rarity::Common => "common",
            Rarity::Uncommon => "uncommon",
            Rarity::Rare => "rare",
            Rarity::Epic => "epic",
        }
    }
}

/// Values a resource pack's item model reads (`custom_model_data`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomModelData {
    floats: Vec<f32>,
    flags: Vec<bool>,
    strings: Vec<String>,
    colors: Vec<Color>,
}

impl CustomModelData {
    /// No values.
    #[must_use]
    pub fn new() -> CustomModelData {
        CustomModelData::default()
    }

    /// Adds a float.
    #[must_use]
    pub fn float(mut self, value: f32) -> CustomModelData {
        self.floats.push(value);
        self
    }

    /// Adds a flag.
    #[must_use]
    pub fn flag(mut self, value: bool) -> CustomModelData {
        self.flags.push(value);
        self
    }

    /// Adds a string.
    #[must_use]
    pub fn string(mut self, value: impl Into<String>) -> CustomModelData {
        self.strings.push(value.into());
        self
    }

    /// Adds a colour.
    #[must_use]
    pub fn color(mut self, value: Color) -> CustomModelData {
        self.colors.push(value);
        self
    }

    fn snbt(&self) -> String {
        let mut c = Compound::new();
        if !self.floats.is_empty() {
            c.raw("floats", &list(self.floats.iter().map(|f| float(*f))));
        }
        if !self.flags.is_empty() {
            c.raw(
                "flags",
                &list(self.flags.iter().map(|b| bool_snbt(*b).to_owned())),
            );
        }
        if !self.strings.is_empty() {
            c.raw("strings", &list(self.strings.iter().map(|s| quote(s))));
        }
        if !self.colors.is_empty() {
            c.raw(
                "colors",
                &list(self.colors.iter().map(|c| c.value().to_string())),
            );
        }
        c.end()
    }
}

/// How an attribute modifier adds to the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operation {
    /// Adds the amount.
    AddValue,
    /// Adds the amount times the base value.
    AddMultipliedBase,
    /// Multiplies the total by one plus the amount.
    AddMultipliedTotal,
}

/// The equipment slots an attribute modifier applies in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SlotGroup {
    /// Any slot.
    #[default]
    Any,
    /// The main hand.
    MainHand,
    /// The off hand.
    OffHand,
    /// Either hand.
    Hand,
    /// The feet.
    Feet,
    /// The legs.
    Legs,
    /// The chest.
    Chest,
    /// The head.
    Head,
    /// Any armour slot.
    Armor,
    /// An animal's body.
    Body,
    /// A saddle.
    Saddle,
}

impl SlotGroup {
    fn name(self) -> &'static str {
        match self {
            SlotGroup::Any => "any",
            SlotGroup::MainHand => "mainhand",
            SlotGroup::OffHand => "offhand",
            SlotGroup::Hand => "hand",
            SlotGroup::Feet => "feet",
            SlotGroup::Legs => "legs",
            SlotGroup::Chest => "chest",
            SlotGroup::Head => "head",
            SlotGroup::Armor => "armor",
            SlotGroup::Body => "body",
            SlotGroup::Saddle => "saddle",
        }
    }
}

/// An attribute modifier of an item (`attribute_modifiers`).
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeModifier {
    attribute: String,
    id: String,
    amount: f64,
    operation: Operation,
    slot: SlotGroup,
    display: Display,
}

/// The tooltip line of an attribute modifier.
#[derive(Clone, Debug, PartialEq)]
enum Display {
    Default,
    Hidden,
    Override(Text),
}

impl AttributeModifier {
    /// Changes an attribute (`minecraft:attack_damage`) by an amount, under an id of its own
    /// (`myplugin:sword_bonus`), in any slot.
    #[must_use]
    pub fn new(attribute: &str, id: &str, amount: f64, operation: Operation) -> AttributeModifier {
        AttributeModifier {
            attribute: attribute.to_owned(),
            id: id.to_owned(),
            amount,
            operation,
            slot: SlotGroup::Any,
            display: Display::Default,
        }
    }

    /// Applies only in these slots.
    #[must_use]
    pub fn slot(mut self, slot: SlotGroup) -> AttributeModifier {
        self.slot = slot;
        self
    }

    /// Hides its tooltip line.
    #[must_use]
    pub fn hidden(mut self) -> AttributeModifier {
        self.display = Display::Hidden;
        self
    }

    /// Shows this line in the tooltip instead of the usual one.
    #[must_use]
    pub fn display(mut self, line: impl Into<Text>) -> AttributeModifier {
        self.display = Display::Override(line.into());
        self
    }

    fn snbt(&self) -> String {
        let mut c = Compound::new();
        c.raw("type", &quote(&self.attribute));
        c.raw("id", &quote(&self.id));
        c.raw("amount", &double(self.amount));
        let operation = match self.operation {
            Operation::AddValue => "add_value",
            Operation::AddMultipliedBase => "add_multiplied_base",
            Operation::AddMultipliedTotal => "add_multiplied_total",
        };
        c.raw("operation", &quote(operation));
        c.raw("slot", &quote(self.slot.name()));
        match &self.display {
            Display::Default => {}
            Display::Hidden => c.raw("display", "{type:\"hidden\"}"),
            Display::Override(line) => {
                c.raw(
                    "display",
                    &format!("{{type:\"override\",value:{}}}", text_snbt(line)),
                );
            }
        }
        c.end()
    }
}

/// A player profile for a head (`profile`): a name, an id, or a skin texture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    name: Option<String>,
    id: Option<(u64, u64)>,
    properties: Vec<(String, String, Option<String>)>,
}

impl Profile {
    /// The profile of a player name; the server completes it with the skin.
    #[must_use]
    pub fn named(name: impl Into<String>) -> Profile {
        Profile {
            name: Some(name.into()),
            ..Profile::default()
        }
    }

    /// The profile of a player id; the server completes it with the skin.
    #[must_use]
    pub fn id(id: Uuid) -> Profile {
        Profile {
            id: Some((id.hi, id.lo)),
            ..Profile::default()
        }
    }

    /// A profile with only a skin: the Base64 `textures` value (as a skin site gives it).
    #[must_use]
    pub fn textures(value: impl Into<String>) -> Profile {
        Profile::default().property("textures", value, None)
    }

    /// Sets the name.
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Profile {
        self.name = Some(name.into());
        self
    }

    /// Sets the id.
    #[must_use]
    pub fn with_id(mut self, id: Uuid) -> Profile {
        self.id = Some((id.hi, id.lo));
        self
    }

    /// Adds a property (`textures` and its signature, if any).
    #[must_use]
    pub fn property(
        mut self,
        name: impl Into<String>,
        value: impl Into<String>,
        signature: Option<String>,
    ) -> Profile {
        self.properties.push((name.into(), value.into(), signature));
        self
    }

    fn snbt(&self) -> String {
        let mut c = Compound::new();
        if let Some(name) = &self.name {
            c.raw("name", &quote(name));
        }
        if let Some((hi, lo)) = self.id {
            c.raw("id", &uuid(abi::Uuid { hi, lo }));
        }
        if !self.properties.is_empty() {
            let props = self.properties.iter().map(|(name, value, signature)| {
                let mut p = Compound::new();
                p.raw("name", &quote(name));
                p.raw("value", &quote(value));
                if let Some(signature) = signature {
                    p.raw("signature", &quote(signature));
                }
                p.end()
            });
            c.raw("properties", &list(props));
        }
        c.end()
    }
}

/// A status effect on a potion or a consume effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    id: String,
    amplifier: u8,
    duration: i32,
    ambient: bool,
    particles: bool,
    icon: bool,
}

impl Effect {
    /// An effect (`minecraft:speed`) at an amplifier (0 is level I) for some ticks (-1:
    /// forever), with particles and icon.
    #[must_use]
    pub fn new(id: &str, amplifier: u8, duration: i32) -> Effect {
        Effect {
            id: id.to_owned(),
            amplifier,
            duration,
            ambient: false,
            particles: true,
            icon: true,
        }
    }

    /// As from a beacon: fewer, paler particles.
    #[must_use]
    pub fn ambient(mut self, ambient: bool) -> Effect {
        self.ambient = ambient;
        self
    }

    /// Shows particles.
    #[must_use]
    pub fn particles(mut self, particles: bool) -> Effect {
        self.particles = particles;
        self
    }

    /// Shows the icon.
    #[must_use]
    pub fn icon(mut self, icon: bool) -> Effect {
        self.icon = icon;
        self
    }

    fn snbt(&self) -> String {
        format!(
            "{{id:{},amplifier:{}b,duration:{},ambient:{},show_particles:{},show_icon:{}}}",
            quote(&self.id),
            self.amplifier.cast_signed(),
            self.duration,
            bool_snbt(self.ambient),
            bool_snbt(self.particles),
            bool_snbt(self.icon)
        )
    }
}

/// The contents of a potion, tipped arrow or the like (`potion_contents`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Potion {
    kind: Option<String>,
    color: Option<Color>,
    effects: Vec<Effect>,
    name: Option<String>,
}

impl Potion {
    /// A potion type (`minecraft:strong_swiftness`).
    #[must_use]
    pub fn of(potion: &str) -> Potion {
        Potion {
            kind: Some(potion.to_owned()),
            ..Potion::default()
        }
    }

    /// No potion type, only what is added.
    #[must_use]
    pub fn custom() -> Potion {
        Potion::default()
    }

    /// Its colour instead of the effects' mix.
    #[must_use]
    pub fn color(mut self, color: Color) -> Potion {
        self.color = Some(color);
        self
    }

    /// Adds an effect.
    #[must_use]
    pub fn effect(mut self, effect: Effect) -> Potion {
        self.effects.push(effect);
        self
    }

    /// The name suffix of its translation key (`item.minecraft.potion.effect.<name>`).
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Potion {
        self.name = Some(name.into());
        self
    }

    fn snbt(&self) -> String {
        let mut c = Compound::new();
        if let Some(potion) = &self.kind {
            c.raw("potion", &quote(potion));
        }
        if let Some(color) = self.color {
            c.raw("custom_color", &color.value().cast_signed().to_string());
        }
        if !self.effects.is_empty() {
            c.raw(
                "custom_effects",
                &list(self.effects.iter().map(Effect::snbt)),
            );
        }
        if let Some(name) = &self.name {
            c.raw("custom_name", &quote(name));
        }
        c.end()
    }
}

/// What eating it gives (`food`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Food {
    /// Food points.
    pub nutrition: u32,
    /// Saturation points.
    pub saturation: f32,
    /// Whether it can be eaten when full.
    pub can_always_eat: bool,
}

impl Food {
    fn snbt(&self) -> String {
        format!(
            "{{nutrition:{},saturation:{},can_always_eat:{}}}",
            self.nutrition,
            float(self.saturation),
            bool_snbt(self.can_always_eat)
        )
    }
}

/// The animation while an item is used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum UseAnimation {
    /// No animation.
    None,
    /// Eating.
    #[default]
    Eat,
    /// Drinking.
    Drink,
    /// Raising a shield.
    Block,
    /// Drawing a bow.
    Bow,
    /// Raising a trident.
    Trident,
    /// Loading a crossbow.
    Crossbow,
    /// Looking through a spyglass.
    Spyglass,
    /// Blowing a horn.
    TootHorn,
    /// Brushing.
    Brush,
    /// Emptying a bundle.
    Bundle,
    /// Holding a spear.
    Spear,
}

impl UseAnimation {
    fn name(self) -> &'static str {
        match self {
            UseAnimation::None => "none",
            UseAnimation::Eat => "eat",
            UseAnimation::Drink => "drink",
            UseAnimation::Block => "block",
            UseAnimation::Bow => "bow",
            UseAnimation::Trident => "trident",
            UseAnimation::Crossbow => "crossbow",
            UseAnimation::Spyglass => "spyglass",
            UseAnimation::TootHorn => "toot_horn",
            UseAnimation::Brush => "brush",
            UseAnimation::Bundle => "bundle",
            UseAnimation::Spear => "spear",
        }
    }
}

/// What happens when an item is consumed.
#[derive(Clone, Debug, PartialEq)]
pub enum ConsumeEffect {
    /// Gives effects with a chance (0–1).
    ApplyEffects(Vec<Effect>, f32),
    /// Removes effects (`minecraft:poison`, or a tag `#minecraft:...`).
    RemoveEffects(Vec<String>),
    /// Removes every effect, as milk.
    ClearAllEffects,
    /// Teleports within a diameter, as a chorus fruit (16 there).
    TeleportRandomly(f32),
    /// Plays a sound.
    PlaySound(String),
}

impl ConsumeEffect {
    fn snbt(&self) -> String {
        match self {
            ConsumeEffect::ApplyEffects(effects, chance) => format!(
                "{{type:\"minecraft:apply_effects\",effects:{},probability:{}}}",
                list(effects.iter().map(Effect::snbt)),
                float(*chance)
            ),
            ConsumeEffect::RemoveEffects(effects) => format!(
                "{{type:\"minecraft:remove_effects\",effects:{}}}",
                list(effects.iter().map(|e| quote(e)))
            ),
            ConsumeEffect::ClearAllEffects => "{type:\"minecraft:clear_all_effects\"}".to_owned(),
            ConsumeEffect::TeleportRandomly(diameter) => format!(
                "{{type:\"minecraft:teleport_randomly\",diameter:{}}}",
                float(*diameter)
            ),
            ConsumeEffect::PlaySound(sound) => {
                format!("{{type:\"minecraft:play_sound\",sound:{}}}", quote(sound))
            }
        }
    }
}

/// How an item is consumed (`consumable`).
#[derive(Clone, Debug, PartialEq)]
pub struct Consumable {
    seconds: f32,
    animation: UseAnimation,
    sound: Option<String>,
    particles: bool,
    effects: Vec<ConsumeEffect>,
}

impl Default for Consumable {
    fn default() -> Consumable {
        Consumable {
            seconds: 1.6,
            animation: UseAnimation::Eat,
            sound: None,
            particles: true,
            effects: Vec::new(),
        }
    }
}

impl Consumable {
    /// Eaten in 1.6 seconds with the eating sound, as Vanilla's default.
    #[must_use]
    pub fn new() -> Consumable {
        Consumable::default()
    }

    /// The seconds it takes.
    #[must_use]
    pub fn seconds(mut self, seconds: f32) -> Consumable {
        self.seconds = seconds;
        self
    }

    /// The animation.
    #[must_use]
    pub fn animation(mut self, animation: UseAnimation) -> Consumable {
        self.animation = animation;
        self
    }

    /// The sound while it is consumed (`minecraft:entity.generic.drink`).
    #[must_use]
    pub fn sound(mut self, sound: &str) -> Consumable {
        self.sound = Some(sound.to_owned());
        self
    }

    /// Whether item particles show.
    #[must_use]
    pub fn particles(mut self, particles: bool) -> Consumable {
        self.particles = particles;
        self
    }

    /// Adds an effect when it is consumed.
    #[must_use]
    pub fn effect(mut self, effect: ConsumeEffect) -> Consumable {
        self.effects.push(effect);
        self
    }

    fn snbt(&self) -> String {
        let mut c = Compound::new();
        c.raw("consume_seconds", &float(self.seconds));
        c.raw("animation", &quote(self.animation.name()));
        if let Some(sound) = &self.sound {
            c.raw("sound", &quote(sound));
        }
        c.raw("has_consume_particles", bool_snbt(self.particles));
        if !self.effects.is_empty() {
            c.raw(
                "on_consume_effects",
                &list(self.effects.iter().map(ConsumeEffect::snbt)),
            );
        }
        c.end()
    }
}

/// How an item is worn (`equippable`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equippable {
    slot: EquipmentSlot,
    sound: Option<String>,
    asset: Option<String>,
    overlay: Option<String>,
    entities: Vec<String>,
    flags: [(&'static str, bool, bool); 5],
    shearing_sound: Option<String>,
}

impl Equippable {
    /// Worn in a slot, with Vanilla's defaults.
    #[must_use]
    pub fn new(slot: EquipmentSlot) -> Equippable {
        Equippable {
            slot,
            sound: None,
            asset: None,
            overlay: None,
            entities: Vec::new(),
            flags: [
                ("dispensable", true, true),
                ("swappable", true, true),
                ("damage_on_hurt", true, true),
                ("equip_on_interact", false, false),
                ("can_be_sheared", false, false),
            ],
            shearing_sound: None,
        }
    }

    /// The sound when it is put on.
    #[must_use]
    pub fn sound(mut self, sound: &str) -> Equippable {
        self.sound = Some(sound.to_owned());
        self
    }

    /// The equipment model it shows (`minecraft:diamond`).
    #[must_use]
    pub fn asset(mut self, asset: &str) -> Equippable {
        self.asset = Some(asset.to_owned());
        self
    }

    /// The overlay texture on the wearer's screen (`minecraft:misc/pumpkinblur`).
    #[must_use]
    pub fn camera_overlay(mut self, overlay: &str) -> Equippable {
        self.overlay = Some(overlay.to_owned());
        self
    }

    /// Only these entity types (or a tag `#minecraft:...`) can wear it.
    #[must_use]
    pub fn allowed(mut self, entity: &str) -> Equippable {
        self.entities.push(entity.to_owned());
        self
    }

    /// Whether a dispenser puts it on.
    #[must_use]
    pub fn dispensable(self, on: bool) -> Equippable {
        self.flag(0, on)
    }

    /// Whether using it swaps it with what is worn.
    #[must_use]
    pub fn swappable(self, on: bool) -> Equippable {
        self.flag(1, on)
    }

    /// Whether it takes damage when the wearer is hurt.
    #[must_use]
    pub fn damage_on_hurt(self, on: bool) -> Equippable {
        self.flag(2, on)
    }

    /// Whether using it on an entity puts it on that entity.
    #[must_use]
    pub fn equip_on_interact(self, on: bool) -> Equippable {
        self.flag(3, on)
    }

    /// Whether shears take it off.
    #[must_use]
    pub fn can_be_sheared(self, on: bool) -> Equippable {
        self.flag(4, on)
    }

    /// The sound when shears take it off.
    #[must_use]
    pub fn shearing_sound(mut self, sound: &str) -> Equippable {
        self.shearing_sound = Some(sound.to_owned());
        self
    }

    fn flag(mut self, index: usize, on: bool) -> Equippable {
        if let Some(flag) = self.flags.get_mut(index) {
            flag.1 = on;
        }
        self
    }

    fn snbt(&self) -> String {
        let mut c = Compound::new();
        c.raw("slot", &quote(slot_name(self.slot)));
        if let Some(sound) = &self.sound {
            c.raw("equip_sound", &quote(sound));
        }
        if let Some(asset) = &self.asset {
            c.raw("asset_id", &quote(asset));
        }
        if let Some(overlay) = &self.overlay {
            c.raw("camera_overlay", &quote(overlay));
        }
        match self.entities.as_slice() {
            [] => {}
            [one] => c.raw("allowed_entities", &quote(one)),
            many => c.raw("allowed_entities", &list(many.iter().map(|e| quote(e)))),
        }
        for (name, on, default) in self.flags {
            if on != default {
                c.raw(name, bool_snbt(on));
            }
        }
        if let Some(sound) = &self.shearing_sound {
            c.raw("shearing_sound", &quote(sound));
        }
        c.end()
    }
}

fn slot_name(slot: EquipmentSlot) -> &'static str {
    match slot {
        EquipmentSlot::MainHand => "mainhand",
        EquipmentSlot::OffHand => "offhand",
        EquipmentSlot::Head => "head",
        EquipmentSlot::Chest => "chest",
        EquipmentSlot::Legs => "legs",
        EquipmentSlot::Feet => "feet",
        EquipmentSlot::Body => "body",
        EquipmentSlot::Saddle => "saddle",
    }
}

/// Whether two names are the same, one written with and one without the default namespace.
fn same_name(a: &str, b: &str) -> bool {
    let bare = |n: &'static str, name: &str| name.strip_prefix(n).unwrap_or(name).to_owned();
    bare("minecraft:", a) == bare("minecraft:", b)
}

/// A compound under construction.
struct Compound(String);

impl Compound {
    fn new() -> Compound {
        Compound(String::from("{"))
    }

    fn raw(&mut self, key: &str, value: &str) {
        if self.0.len() > 1 {
            self.0.push(',');
        }
        self.0.push_str(&quote(key));
        self.0.push(':');
        self.0.push_str(value);
    }

    fn end(mut self) -> String {
        self.0.push('}');
        self.0
    }
}

fn list(items: impl Iterator<Item = String>) -> String {
    let mut out = String::from("[");
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&item);
    }
    out.push(']');
    out
}

fn bool_snbt(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}

fn float(f: f32) -> String {
    format!("{f:?}f")
}

fn double(d: f64) -> String {
    format!("{d:?}d")
}

fn uuid(id: abi::Uuid) -> String {
    let [a, b] = halves(id.hi);
    let [c, d] = halves(id.lo);
    let words = [a, b, c, d];
    format!("[I;{},{},{},{}]", words[0], words[1], words[2], words[3])
}

fn halves(word: u64) -> [i32; 2] {
    let [a, b, c, d, e, f, g, h] = word.to_be_bytes();
    [
        i32::from_be_bytes([a, b, c, d]),
        i32::from_be_bytes([e, f, g, h]),
    ]
}

/// A quoted SNBT string with the escapes the SNBT reader takes.
pub(crate) fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 || c == '\u{7f}' => {
                let _ = write!(out, "\\x{:02x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A text as SNBT: a JSON component reads as SNBT as it is, plain text is a string.
pub(crate) fn text_snbt(text: &Text) -> String {
    if text.is_json() {
        text.as_str().to_owned()
    } else {
        quote(text.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_take_vanilla_forms() {
        let meta = ItemMeta::new()
            .name("A \"B\"")
            .lore(["x", "y"])
            .enchant("sharpness", 5)
            .enchant("minecraft:sharpness", 4)
            .unbreakable()
            .custom_model_data(7.0)
            .attribute(
                AttributeModifier::new("attack_damage", "p:bonus", 2.5, Operation::AddValue)
                    .slot(SlotGroup::MainHand)
                    .hidden(),
            )
            .profile(
                &Profile::id(Uuid {
                    hi: 1 << 32 | 2,
                    lo: u64::MAX,
                })
                .with_name("Ann"),
            )
            .hide("enchantments")
            .color(Color::rgb(0x12_3456));
        let all = meta.components();
        let get = |n: &str| {
            all.iter()
                .find(|(k, _)| same_name(k, n))
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(get("minecraft:custom_name"), Some(r#""A \"B\"""#));
        assert_eq!(get("minecraft:lore"), Some(r#"["x","y"]"#));
        assert_eq!(get("minecraft:enchantments"), Some(r#"{"sharpness":4}"#));
        assert_eq!(get("minecraft:unbreakable"), Some("{}"));
        assert_eq!(
            get("minecraft:custom_model_data"),
            Some(r#"{"floats":[7.0f]}"#)
        );
        assert_eq!(
            get("minecraft:attribute_modifiers"),
            Some(
                r#"[{"type":"attack_damage","id":"p:bonus","amount":2.5d,"operation":"add_value","slot":"mainhand","display":{type:"hidden"}}]"#
            )
        );
        assert_eq!(
            get("minecraft:profile"),
            Some(r#"{"name":"Ann","id":[I;1,2,-1,-1]}"#)
        );
        assert_eq!(
            get("minecraft:tooltip_display"),
            Some(r#"{"hidden_components":["enchantments"]}"#)
        );
        assert_eq!(get("minecraft:dyed_color"), Some("1193046"));
    }
}
