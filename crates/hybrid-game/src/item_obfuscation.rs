//! Item obfuscation (`anticheat.obfuscation.items`): the items other players see on a player and
//! dropped on the ground carry only what changes their look. Off by default; then stacks go out
//! unchanged like in Vanilla, at no cost.

use hybrid_data::names;
use std::borrow::Cow;
use std::sync::OnceLock;

use hybrid_protocol::item::{ComponentPatch, ItemStack};

/// Components that change how an item looks on a player or on the ground: kept by
/// `hide-item-meta`.
const VISUAL: [&str; 11] = [
    names::data_component_type::DYED_COLOR,
    names::data_component_type::TRIM,
    names::data_component_type::BANNER_PATTERNS,
    names::data_component_type::BASE_COLOR,
    names::data_component_type::PROFILE,
    names::data_component_type::ITEM_MODEL,
    names::data_component_type::CUSTOM_MODEL_DATA,
    names::data_component_type::EQUIPPABLE,
    names::data_component_type::ENCHANTMENT_GLINT_OVERRIDE,
    names::data_component_type::CHARGED_PROJECTILES,
    names::data_component_type::POT_DECORATIONS,
];

/// The component type ids the obfuscation needs, resolved from the registry once.
struct Ids {
    visual: Vec<u16>,
    damage: Option<u16>,
    enchantments: Option<u16>,
    glint: Option<u16>,
}

fn ids() -> &'static Ids {
    static IDS: OnceLock<Ids> = OnceLock::new();
    IDS.get_or_init(|| {
        let id = |name: &str| hybrid_data::registry::DATA_COMPONENT_TYPE.id(name);
        let mut visual: Vec<u16> = VISUAL.iter().filter_map(|n| id(n)).collect();
        visual.sort_unstable();
        Ids {
            visual,
            damage: id(names::data_component_type::DAMAGE),
            enchantments: id(names::data_component_type::ENCHANTMENTS),
            glint: id(names::data_component_type::ENCHANTMENT_GLINT_OVERRIDE),
        }
    })
}

/// What a world hides of the items other players see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemObfuscation {
    /// `hide-durability`: no damage.
    pub hide_durability: bool,
    /// `hide-item-meta`: only the visual components, an enchantment glint for enchantments.
    pub hide_item_meta: bool,
}

impl From<&hybrid_config::ItemObfuscationRules> for ItemObfuscation {
    fn from(rules: &hybrid_config::ItemObfuscationRules) -> Self {
        Self {
            hide_durability: rules.hide_durability,
            hide_item_meta: rules.hide_item_meta,
        }
    }
}

impl ItemObfuscation {
    /// Whether nothing is hidden (Vanilla).
    pub fn is_off(&self) -> bool {
        !self.hide_durability && !self.hide_item_meta
    }

    /// `stack` as other players see it.
    pub fn apply<'a>(&self, stack: &'a ItemStack) -> Cow<'a, ItemStack> {
        let Some(patch) = stack
            .patch()
            .filter(|_| self.hide_durability || self.hide_item_meta)
        else {
            return Cow::Borrowed(stack);
        };
        let ids = ids();
        let mut out = ComponentPatch::default();
        if self.hide_item_meta {
            for (t, v) in &patch.added {
                if ids.visual.binary_search(t).is_ok() {
                    out.added.push((*t, v.clone()));
                }
            }
            out.removed = patch
                .removed
                .iter()
                .copied()
                .filter(|t| ids.visual.binary_search(t).is_ok())
                .collect();
            // A non-empty enchantment list (its count first) shows as a glint.
            let enchanted = ids
                .enchantments
                .and_then(|e| patch.get(e))
                .is_some_and(|v| v.first().is_some_and(|&n| n != 0));
            if let Some(glint) = ids.glint.filter(|g| enchanted && out.get(*g).is_none()) {
                out.set(glint, Box::new([1]));
            }
        } else {
            out = patch.clone();
        }
        if self.hide_durability
            && let Some(damage) = ids.damage
        {
            out.unset(damage);
        }
        Cow::Owned(ItemStack {
            item: stack.item,
            count: stack.count,
            patch: (!out.is_empty()).then(|| Box::new(out)),
        })
    }
}
