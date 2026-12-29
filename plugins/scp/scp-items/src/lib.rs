//! Keycards, medical items, firearms, and anomalous SCP items (`SCP-018/268/207/500`, `Micro-HID`).

use std::collections::BTreeMap;

use hybrid_plugin::{CustomModelData, ItemMeta, ItemStack, Rarity, Text, Uuid};
use scp_protocol::{ItemsMsg, ScpItemKind};
use scp_roles::KeycardTier;

/// Bitmask permissions checked by facility doors, armories, gates, and switches.
pub mod perms {
    pub const CONTAINMENT_1: u16 = 1 << 0;
    pub const CONTAINMENT_2: u16 = 1 << 1;
    pub const CONTAINMENT_3: u16 = 1 << 2;
    pub const ARMORY_1: u16 = 1 << 3;
    pub const ARMORY_2: u16 = 1 << 4;
    pub const INTERCOM: u16 = 1 << 5;
    pub const WARHEAD: u16 = 1 << 6;
    pub const CHECKPOINT: u16 = 1 << 7;
    pub const GATE: u16 = 1 << 8;
}

/// Returns the permission bitmask granted by a keycard tier.
pub const fn keycard_permissions(tier: KeycardTier) -> u16 {
    use perms::*;
    match tier {
        KeycardTier::None => 0,
        KeycardTier::Janitor => CONTAINMENT_1,
        KeycardTier::Scientist => CONTAINMENT_1 | CONTAINMENT_2,
        KeycardTier::ZoneManager => CONTAINMENT_1 | CHECKPOINT,
        KeycardTier::Guard => CONTAINMENT_1 | CHECKPOINT | ARMORY_1,
        KeycardTier::MtfOperative => {
            CONTAINMENT_1 | CONTAINMENT_2 | CHECKPOINT | ARMORY_1 | ARMORY_2 | GATE
        }
        KeycardTier::FacilityManager => {
            CONTAINMENT_1 | CONTAINMENT_2 | CONTAINMENT_3 | CHECKPOINT | INTERCOM | WARHEAD | GATE
        }
        KeycardTier::O5 => {
            CONTAINMENT_1
                | CONTAINMENT_2
                | CONTAINMENT_3
                | ARMORY_1
                | ARMORY_2
                | INTERCOM
                | WARHEAD
                | CHECKPOINT
                | GATE
        }
    }
}

/// Static ballistic specification for firearms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirearmSpec {
    pub kind: ScpItemKind,
    pub name: &'static str,
    pub mag_size: u16,
    pub damage: f32,
    pub fire_cooldown_ms: u16,
    pub reload_ms: u16,
    pub spread_deg: f32,
    pub recoil: f32,
    pub range: f64,
}

pub const fn firearm_spec(kind: ScpItemKind) -> Option<FirearmSpec> {
    match kind {
        ScpItemKind::Com15 => Some(FirearmSpec {
            kind,
            name: "COM-15",
            mag_size: 15,
            damage: 24.0,
            fire_cooldown_ms: 180,
            reload_ms: 1600,
            spread_deg: 1.5,
            recoil: 1.2,
            range: 42.0,
        }),
        ScpItemKind::Fsp9 => Some(FirearmSpec {
            kind,
            name: "FSP-9",
            mag_size: 30,
            damage: 20.0,
            fire_cooldown_ms: 95,
            reload_ms: 2100,
            spread_deg: 2.2,
            recoil: 0.9,
            range: 48.0,
        }),
        ScpItemKind::Crossvec => Some(FirearmSpec {
            kind,
            name: "Crossvec",
            mag_size: 40,
            damage: 23.0,
            fire_cooldown_ms: 85,
            reload_ms: 2400,
            spread_deg: 1.8,
            recoil: 1.0,
            range: 55.0,
        }),
        ScpItemKind::E11Sr => Some(FirearmSpec {
            kind,
            name: "MTF-E11-SR",
            mag_size: 35,
            damage: 28.0,
            fire_cooldown_ms: 105,
            reload_ms: 2500,
            spread_deg: 1.1,
            recoil: 1.15,
            range: 75.0,
        }),
        ScpItemKind::Logicer => Some(FirearmSpec {
            kind,
            name: "Logicer",
            mag_size: 100,
            damage: 30.0,
            fire_cooldown_ms: 115,
            reload_ms: 3600,
            spread_deg: 2.6,
            recoil: 1.6,
            range: 65.0,
        }),
        _ => None,
    }
}

/// Active item-induced buffs/effects per player.
#[derive(Clone, Debug, Default)]
pub struct PlayerItemEffects {
    pub painkillers_ticks: u16,
    pub adrenaline_ticks: u16,
    pub scp268_invisible_ticks: u16,
    pub scp207_stacks: u8,
    pub flashlight_on: bool,
    pub micro_hid_charge: u16,
    pub item_cooldowns_ms: BTreeMap<u8, u16>,
    pub weapon_ammo: BTreeMap<u8, u16>,
    pub weapon_reload_ms: BTreeMap<u8, u16>,
}

impl PlayerItemEffects {
    pub fn new() -> Self {
        Self {
            micro_hid_charge: 100,
            ..Self::default()
        }
    }

    pub fn init_weapon(&mut self, kind: ScpItemKind) {
        if let Some(spec) = firearm_spec(kind) {
            self.weapon_ammo.insert(kind as u8, spec.mag_size);
        }
    }

    /// Ticks cooldowns, HoTs, and `SCP-207` drain (`dt_ms = 50` at 20 TPS).
    /// Returns `(hp_delta, cures_corrosion, is_invisible)`.
    pub fn tick(&mut self, dt_ms: u16) -> (f32, bool, bool) {
        for cd in self.item_cooldowns_ms.values_mut() {
            *cd = cd.saturating_sub(dt_ms);
        }
        for rel in self.weapon_reload_ms.values_mut() {
            *rel = rel.saturating_sub(dt_ms);
        }
        let mut hp_delta = 0.0f32;
        if self.painkillers_ticks > 0 {
            self.painkillers_ticks -= 1;
            hp_delta += 0.25; // 5 HP/s
        }
        if self.adrenaline_ticks > 0 {
            self.adrenaline_ticks -= 1;
        }
        if self.scp268_invisible_ticks > 0 {
            self.scp268_invisible_ticks -= 1;
        }
        if self.scp207_stacks > 0 {
            // 1.2 HP/s drain per SCP-207 bottle
            hp_delta -= 0.06 * f32::from(self.scp207_stacks);
        }
        (hp_delta, false, self.scp268_invisible_ticks > 0)
    }

    /// Returns speed multiplier contributed by active `Adrenaline` and `SCP-207`.
    pub fn speed_multiplier(&self) -> f64 {
        let mut mult = 1.0;
        if self.adrenaline_ticks > 0 {
            mult += 0.15;
        }
        if self.scp207_stacks > 0 {
            mult += 0.18 * f64::from(self.scp207_stacks.min(3));
        }
        mult
    }
}

/// Outcome of using an SCP item on the server.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemUseOutcome {
    pub consumed: bool,
    pub hp_delta: f32,
    pub stamina_delta: f32,
    pub cure_effects: bool,
    pub damage_hit: Option<f32>,
    pub spawn_scp018: bool,
    pub result_msg: ItemsMsg,
}

/// Evaluates an authoritative item activation request.
pub fn use_item(
    effects: &mut PlayerItemEffects,
    kind: ScpItemKind,
    reload_requested: bool,
) -> Result<ItemUseOutcome, &'static str> {
    let key = kind as u8;
    if effects.item_cooldowns_ms.get(&key).copied().unwrap_or(0) > 0 {
        return Err("item is on cooldown");
    }

    if let Some(spec) = firearm_spec(kind) {
        if effects.weapon_reload_ms.get(&key).copied().unwrap_or(0) > 0 {
            return Err("weapon is reloading");
        }
        let ammo = effects.weapon_ammo.entry(key).or_insert(spec.mag_size);
        if reload_requested || *ammo == 0 {
            *ammo = spec.mag_size;
            effects.weapon_reload_ms.insert(key, spec.reload_ms);
            return Ok(ItemUseOutcome {
                consumed: false,
                hp_delta: 0.0,
                stamina_delta: 0.0,
                cure_effects: false,
                damage_hit: None,
                spawn_scp018: false,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: spec.reload_ms,
                    charges: *ammo,
                    active_effect: 1,
                },
            });
        }
        *ammo -= 1;
        effects.item_cooldowns_ms.insert(key, spec.fire_cooldown_ms);
        return Ok(ItemUseOutcome {
            consumed: false,
            hp_delta: 0.0,
            stamina_delta: 0.0,
            cure_effects: false,
            damage_hit: Some(spec.damage),
            spawn_scp018: false,
            result_msg: ItemsMsg::ItemActionResult {
                item_kind: kind,
                cooldown_ms: spec.fire_cooldown_ms,
                charges: *ammo,
                active_effect: 0,
            },
        });
    }

    match kind {
        ScpItemKind::Medkit => {
            effects.item_cooldowns_ms.insert(key, 3500);
            Ok(ItemUseOutcome {
                consumed: true,
                hp_delta: 65.0,
                stamina_delta: 0.0,
                cure_effects: false,
                damage_hit: None,
                spawn_scp018: false,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: 3500,
                    charges: 0,
                    active_effect: 0,
                },
            })
        }
        ScpItemKind::Painkillers => {
            effects.painkillers_ticks = 200; // 10s
            effects.item_cooldowns_ms.insert(key, 1500);
            Ok(ItemUseOutcome {
                consumed: true,
                hp_delta: 0.0,
                stamina_delta: 0.0,
                cure_effects: false,
                damage_hit: None,
                spawn_scp018: false,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: 1500,
                    charges: 0,
                    active_effect: 2,
                },
            })
        }
        ScpItemKind::Adrenaline => {
            effects.adrenaline_ticks = 160; // 8s
            effects.item_cooldowns_ms.insert(key, 2000);
            Ok(ItemUseOutcome {
                consumed: true,
                hp_delta: 15.0,
                stamina_delta: 100.0,
                cure_effects: false,
                damage_hit: None,
                spawn_scp018: false,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: 2000,
                    charges: 0,
                    active_effect: 3,
                },
            })
        }
        ScpItemKind::Scp500 => {
            effects.scp207_stacks = 0;
            effects.item_cooldowns_ms.insert(key, 1000);
            Ok(ItemUseOutcome {
                consumed: true,
                hp_delta: 200.0,
                stamina_delta: 100.0,
                cure_effects: true,
                damage_hit: None,
                spawn_scp018: false,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: 1000,
                    charges: 0,
                    active_effect: 4,
                },
            })
        }
        ScpItemKind::Flashlight => {
            effects.flashlight_on = !effects.flashlight_on;
            effects.item_cooldowns_ms.insert(key, 250);
            Ok(ItemUseOutcome {
                consumed: false,
                hp_delta: 0.0,
                stamina_delta: 0.0,
                cure_effects: false,
                damage_hit: None,
                spawn_scp018: false,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: 250,
                    charges: u16::from(effects.flashlight_on),
                    active_effect: u8::from(effects.flashlight_on),
                },
            })
        }
        ScpItemKind::Scp018 => {
            effects.item_cooldowns_ms.insert(key, 500);
            Ok(ItemUseOutcome {
                consumed: true,
                hp_delta: 0.0,
                stamina_delta: 0.0,
                cure_effects: false,
                damage_hit: None,
                spawn_scp018: true,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: 500,
                    charges: 0,
                    active_effect: 5,
                },
            })
        }
        ScpItemKind::Scp268 => {
            effects.scp268_invisible_ticks = 300; // 15s
            effects.item_cooldowns_ms.insert(key, 30_000);
            Ok(ItemUseOutcome {
                consumed: false,
                hp_delta: 0.0,
                stamina_delta: 0.0,
                cure_effects: false,
                damage_hit: None,
                spawn_scp018: false,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: 30_000,
                    charges: 1,
                    active_effect: 6,
                },
            })
        }
        ScpItemKind::Scp207 => {
            if effects.scp207_stacks >= 3 {
                return Err("max SCP-207 stacks reached");
            }
            effects.scp207_stacks += 1;
            effects.item_cooldowns_ms.insert(key, 1000);
            Ok(ItemUseOutcome {
                consumed: true,
                hp_delta: 0.0,
                stamina_delta: 100.0,
                cure_effects: false,
                damage_hit: None,
                spawn_scp018: false,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: 1000,
                    charges: u16::from(effects.scp207_stacks),
                    active_effect: 7,
                },
            })
        }
        ScpItemKind::MicroHid => {
            if effects.micro_hid_charge == 0 {
                return Err("Micro-HID depleted");
            }
            effects.micro_hid_charge = effects.micro_hid_charge.saturating_sub(25);
            effects.item_cooldowns_ms.insert(key, 500);
            Ok(ItemUseOutcome {
                consumed: false,
                hp_delta: 0.0,
                stamina_delta: 0.0,
                cure_effects: false,
                damage_hit: Some(320.0),
                spawn_scp018: false,
                result_msg: ItemsMsg::ItemActionResult {
                    item_kind: kind,
                    cooldown_ms: 500,
                    charges: effects.micro_hid_charge,
                    active_effect: 8,
                },
            })
        }
        ScpItemKind::Keycard | ScpItemKind::Radio => Ok(ItemUseOutcome {
            consumed: false,
            hp_delta: 0.0,
            stamina_delta: 0.0,
            cure_effects: false,
            damage_hit: None,
            spawn_scp018: false,
            result_msg: ItemsMsg::ItemActionResult {
                item_kind: kind,
                cooldown_ms: 200,
                charges: 1,
                active_effect: 0,
            },
        }),
    }
}

/// Active bouncing `SCP-018` projectile tracked in the facility world.
#[derive(Clone, Debug)]
pub struct Scp018Orb {
    pub id: u64,
    pub owner: Uuid,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub speed: f64,
    pub bounces: u16,
    pub ttl_ticks: u16,
}

impl Scp018Orb {
    pub fn step(&mut self, dt: f64, bounds_half: f64) -> f32 {
        for i in 0..3 {
            self.pos[i] += self.vel[i] * dt;
        }
        if self.pos[0].abs() > bounds_half {
            self.vel[0] = -self.vel[0] * 1.18;
            self.pos[0] = self.pos[0].clamp(-bounds_half, bounds_half);
            self.bounces = self.bounces.saturating_add(1);
        }
        if self.pos[2].abs() > bounds_half {
            self.vel[2] = -self.vel[2] * 1.18;
            self.pos[2] = self.pos[2].clamp(-bounds_half, bounds_half);
            self.bounces = self.bounces.saturating_add(1);
        }
        if self.pos[1] < 1.0 || self.pos[1] > 18.0 {
            self.vel[1] = -self.vel[1] * 1.15;
            self.pos[1] = self.pos[1].clamp(1.0, 18.0);
            self.bounces = self.bounces.saturating_add(1);
        }
        self.ttl_ticks = self.ttl_ticks.saturating_sub(1);
        15.0 + f32::from(self.bounces.min(40)) * 8.0
    }
}

/// Creates a live `hybrid-plugin` [`ItemStack`] with 26.4 `CustomModelData` and PDC metadata.
pub fn build_item_stack(
    kind: ScpItemKind,
    count: u8,
    keycard_tier: KeycardTier,
) -> hybrid_plugin::Result<ItemStack> {
    let (mc_id, display, model_id, rarity) = match kind {
        ScpItemKind::Keycard => (
            "minecraft:paper",
            format!("Keycard ({keycard_tier:?})"),
            100.0 + f32::from(keycard_tier as u8),
            Rarity::Uncommon,
        ),
        ScpItemKind::Medkit => (
            "minecraft:apple",
            "First Aid Kit".to_owned(),
            201.0,
            Rarity::Common,
        ),
        ScpItemKind::Painkillers => (
            "minecraft:sugar",
            "Painkillers".to_owned(),
            202.0,
            Rarity::Common,
        ),
        ScpItemKind::Adrenaline => (
            "minecraft:blaze_powder",
            "Adrenaline Shot".to_owned(),
            203.0,
            Rarity::Uncommon,
        ),
        ScpItemKind::Scp500 => (
            "minecraft:golden_apple",
            "SCP-500".to_owned(),
            204.0,
            Rarity::Epic,
        ),
        ScpItemKind::Flashlight => (
            "minecraft:lantern",
            "Flashlight".to_owned(),
            301.0,
            Rarity::Common,
        ),
        ScpItemKind::Radio => (
            "minecraft:compass",
            "Facility Radio".to_owned(),
            302.0,
            Rarity::Common,
        ),
        ScpItemKind::Com15 => (
            "minecraft:iron_hoe",
            "COM-15".to_owned(),
            401.0,
            Rarity::Common,
        ),
        ScpItemKind::Fsp9 => (
            "minecraft:golden_hoe",
            "FSP-9".to_owned(),
            402.0,
            Rarity::Uncommon,
        ),
        ScpItemKind::Crossvec => (
            "minecraft:diamond_hoe",
            "Crossvec".to_owned(),
            403.0,
            Rarity::Rare,
        ),
        ScpItemKind::E11Sr => (
            "minecraft:netherite_hoe",
            "MTF-E11-SR".to_owned(),
            404.0,
            Rarity::Rare,
        ),
        ScpItemKind::Logicer => (
            "minecraft:crossbow",
            "Chaos Logicer".to_owned(),
            405.0,
            Rarity::Epic,
        ),
        ScpItemKind::Scp018 => (
            "minecraft:slime_ball",
            "SCP-018".to_owned(),
            501.0,
            Rarity::Epic,
        ),
        ScpItemKind::Scp268 => (
            "minecraft:leather_helmet",
            "SCP-268".to_owned(),
            502.0,
            Rarity::Epic,
        ),
        ScpItemKind::Scp207 => (
            "minecraft:potion",
            "SCP-207".to_owned(),
            503.0,
            Rarity::Rare,
        ),
        ScpItemKind::MicroHid => (
            "minecraft:trident",
            "Micro-HID".to_owned(),
            504.0,
            Rarity::Epic,
        ),
    };

    let stack = ItemStack::of(mc_id, u32::from(count.max(1)))?;
    let cmd = CustomModelData::new()
        .float(model_id)
        .string(format!("scp:{kind:?}"));
    let meta = ItemMeta::new()
        .name(Text::plain(&display))
        .rarity(rarity)
        .max_stack_size(1)
        .model_data(&cmd);
    stack.apply(&meta)?;
    stack.set_data(
        "scp:item_kind",
        hybrid_plugin::abi::data_type::BYTE,
        &[kind as u8],
    )?;
    if kind == ScpItemKind::Keycard {
        stack.set_data(
            "scp:keycard_tier",
            hybrid_plugin::abi::data_type::BYTE,
            &[keycard_tier as u8],
        )?;
    }
    Ok(stack)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keycard_permissions_match_hierarchy() {
        let jan = keycard_permissions(KeycardTier::Janitor);
        let sci = keycard_permissions(KeycardTier::Scientist);
        let mtf = keycard_permissions(KeycardTier::MtfOperative);
        let o5 = keycard_permissions(KeycardTier::O5);

        assert_ne!(jan & perms::CONTAINMENT_1, 0);
        assert_eq!(jan & perms::CONTAINMENT_2, 0);
        assert_ne!(sci & perms::CONTAINMENT_2, 0);
        assert_eq!(sci & perms::GATE, 0);
        assert_ne!(mtf & perms::GATE, 0);
        assert_eq!(mtf & perms::WARHEAD, 0);
        assert_ne!(o5 & perms::WARHEAD, 0);
        assert_ne!(o5 & perms::INTERCOM, 0);
    }

    #[test]
    fn firearm_ammo_reload_and_cooldowns() {
        let mut fx = PlayerItemEffects::new();
        fx.init_weapon(ScpItemKind::Com15);
        let out = use_item(&mut fx, ScpItemKind::Com15, false).expect("shot fires");
        assert_eq!(out.damage_hit, Some(24.0));
        assert!(use_item(&mut fx, ScpItemKind::Com15, false).is_err());
        fx.tick(200);
        let rel = use_item(&mut fx, ScpItemKind::Com15, true).expect("reload");
        assert_eq!(rel.damage_hit, None);
        assert!(use_item(&mut fx, ScpItemKind::Com15, false).is_err());
        fx.tick(1600);
        let out2 = use_item(&mut fx, ScpItemKind::Com15, false).expect("fires after reload");
        assert_eq!(out2.damage_hit, Some(24.0));
    }

    #[test]
    fn medical_and_anomalous_items_apply_effects() {
        let mut fx = PlayerItemEffects::new();
        let cola = use_item(&mut fx, ScpItemKind::Scp207, false).expect("scp207");
        assert!(cola.consumed);
        assert!(fx.speed_multiplier() > 1.15);

        let cap = use_item(&mut fx, ScpItemKind::Scp268, false).expect("scp268");
        assert!(!cap.consumed);
        let (hp_delta, _, invisible) = fx.tick(50);
        assert!(invisible);
        assert!(hp_delta < 0.0);

        let panacea = use_item(&mut fx, ScpItemKind::Scp500, false).expect("scp500");
        assert!(panacea.cure_effects);
        assert_eq!(fx.scp207_stacks, 0);
    }
}
