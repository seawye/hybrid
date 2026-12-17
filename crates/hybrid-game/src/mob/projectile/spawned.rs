//! `Projectile.applyOnProjectileSpawned`: the enchantment effects of an arrow's ammo and
//! weapon once it is in the world.

use hybrid_world::entity::EntityId;

use crate::mob::MobContext;
use crate::state::Entities;
use crate::state::Level;
use crate::state::context::Env;

/// `Projectile.applyOnProjectileSpawned(level, ammo)` of an arrow beyond Flame's unconditional
/// `ignite`: the ammo's enchantments, then the weapon's if it is another item; queued for
/// [`run_projectile_spawned`].
pub(super) fn queue_projectile_spawned(
    data: Option<&hybrid_gamedata::GameData>,
    ents: &mut Entities,
    arrow: EntityId,
    ammo: &crate::item::ItemStack,
    weapon: Option<&crate::item::ItemStack>,
) {
    let Some(d) = data else {
        return;
    };
    if d.enchants.has_general_projectile_spawned(ammo) {
        ents.projectile_spawned.push((arrow, ammo.clone()));
    }
    if let Some(w) = weapon
        && w.item != ammo.item
        && d.enchants.has_general_projectile_spawned(w)
    {
        ents.projectile_spawned.push((arrow, w.clone()));
    }
}

/// `EnchantmentHelper.onProjectileSpawned` of the queued projectiles: the `projectile_spawned`
/// effects whose requirements hold for the projectile (`entityContext`: `this` and its
/// position), applied to it with its living owner as the item's owner.
pub fn run_projectile_spawned(
    level: &Level,
    ents: &mut Entities,
    env: &mut Env<'_>,
    cx: &mut MobContext,
) {
    if ents.projectile_spawned.is_empty() {
        return;
    }
    let combat = crate::mob::attack::combat_data(env.data);
    for (projectile, stack) in std::mem::take(&mut ents.projectile_spawned) {
        let Some(pos) = ents.store.get(projectile).map(|e| e.pos()) else {
            continue;
        };
        let block = hybrid_base::BlockPos::containing(pos.x, pos.y, pos.z);
        let mut this = crate::mob::attack::facts(env.data, ents, projectile);
        if let Some(f) = this.as_mut() {
            f.can_see_sky = crate::mob::can_see_sky(level, block);
        }
        let effects = {
            let ecx = hybrid_gamedata::enchant::EnchantContext {
                types: env.types,
                tags: combat,
                this,
                attacker: None,
                direct_attacker: None,
                attacking_player: None,
                source: None,
                raining: level.is_raining(),
                thundering: level.is_thundering(),
                location: Some((level.block(block), crate::mob::can_see_sky(level, block))),
                enchantment_active: None,
                block_state: None,
            };
            combat
                .enchants
                .projectile_spawned_effects(env.data, &stack, &ecx, env.random)
        };
        // `EnchantedItemInUse(weapon, null, owner)`: a living owner.
        let owner = ents
            .arrow(projectile)
            .and_then(|a| a.owner)
            .filter(|&o| ents.mob(o).is_some() || ents.player(o).is_some());
        for (effect, ench_level) in effects {
            let Some(at) = ents.store.get(projectile).map(|e| e.pos()) else {
                break;
            };
            crate::mob::attack::run_entity_effect_at(
                level, ents, env, cx, &effect, ench_level, projectile, at, owner, None,
            );
        }
    }
}
