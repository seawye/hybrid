//! A plugin owns the finalized mob until insertion. Remove the handle before any spawn hook.

use std::collections::HashMap;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicU64, Ordering};

use hybrid_abi::entities::{AttributeValue, prop};
use hybrid_abi::{ItemStack, Key, Uuid, WorldHandle, status};
use hybrid_data::registry::qualify;
use hybrid_game::effect::{self, attribute::Attribute, attribute_map};
use hybrid_game::item::EquipmentSlot;
use hybrid_game::mob::{self, PreparedMob};
use hybrid_nbt::{Compound, List, Tag};
use hybrid_plugin_host::api::{Caller, EntitiesGlobal, Error, Result, calling_plugin_id, keys};
use hybrid_plugin_host::lockcheck::CheckedMutex;

use super::blocks::HeldStacks;
use super::player_props::{env, position, server_source};
use super::{PluginWorld, Services};

#[derive(Debug)]
struct Draft {
    owner: String,
    world: WorldHandle,
    mob: PreparedMob,
    saved: bool,
    touched: Vec<Attribute>,
}

impl Draft {
    fn attribute(&self, a: Attribute) -> Result<AttributeValue> {
        let m = &self.mob.data;
        let kind = m.kind.type_id();
        if !attribute_map::has_attribute(kind, a) {
            return Err(Error::invalid("the mob does not have that attribute"));
        }
        let base = effect::mob_attribute_base(m, a)
            .or_else(|| m.effects.modifiers.base(a))
            .unwrap_or_else(|| a.base_of(kind));
        Ok(AttributeValue {
            base,
            value: m.effects.modifiers.value(a, base),
        })
    }

    fn max_health(&self) -> Result<f64> {
        Ok(self.attribute(Attribute::MAX_HEALTH)?.value)
    }

    fn fields(&self, out: &mut Compound) -> Result<()> {
        out.insert("Health", self.mob.data.health);
        if self.mob.data.persistent_invisible {
            out.insert("Bukkit.invisible", true);
        }
        out.insert("PersistenceRequired", self.mob.data.persistent);
        // `IsBaby` of the kinds that save it: `finalizeSpawn` may have made a baby, which a
        // plugin's spawn consumer reads (`isBaby`) and may undo.
        let kind = self.mob.data.kind;
        if mob::is_zombie(kind) || matches!(kind, mob::Kind::Piglin | mob::Kind::Zoglin) {
            out.insert("IsBaby", self.mob.data.baby);
        }
        if !self.saved {
            out.insert("Bukkit.persist", false);
        }
        if !self.touched.is_empty() {
            let mut list = Vec::with_capacity(self.touched.len());
            for &a in &self.touched {
                let mut entry = Compound::new();
                entry.insert("id", a.name());
                entry.insert("base", self.attribute(a)?.base);
                list.push(Tag::Compound(entry));
            }
            out.insert("attributes", List(list));
        }
        Ok(())
    }
}

#[derive(Debug)]
pub(super) struct Drafts {
    next: AtomicU64,
    entries: CheckedMutex<HashMap<u64, Box<Draft>>>,
}

impl Default for Drafts {
    fn default() -> Self {
        Self {
            next: AtomicU64::new(1),
            entries: CheckedMutex::new("entities.drafts", HashMap::new()),
        }
    }
}

impl Drafts {
    fn lock(
        &self,
    ) -> hybrid_plugin_host::lockcheck::CheckedMutexGuard<'_, HashMap<u64, Box<Draft>>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with<T>(
        &self,
        owner: &str,
        handle: u64,
        f: impl FnOnce(&mut Draft) -> Result<T>,
    ) -> Result<T> {
        let mut entries = self.lock();
        let draft = entries
            .get_mut(&handle)
            .filter(|d| d.owner == owner)
            .ok_or_else(|| Error::not_found("no such prepared mob"))?;
        f(draft)
    }

    fn take(&self, owner: &str, handle: u64) -> Result<Box<Draft>> {
        let mut entries = self.lock();
        if entries.get(&handle).is_some_and(|d| d.owner == owner) {
            return entries
                .remove(&handle)
                .ok_or_else(|| Error::code(status::NOT_FOUND));
        }
        Err(Error::not_found("no such prepared mob"))
    }

    pub(super) fn plugin_disabled(&self, owner: &str) {
        self.lock().retain(|_, d| d.owner != owner);
    }
}

pub(super) fn prepare(
    w: &mut PluginWorld<'_>,
    world: WorldHandle,
    name: &str,
    pos: [f64; 3],
) -> Result<u64> {
    let owner = calling_plugin_id().ok_or_else(Error::wrong_phase)?;
    let kind = mob::Kind::by_name(&qualify(name))
        .filter(|k| k.family() != mob::Family::Decor)
        .ok_or_else(|| Error::invalid("not a mob"))?;
    let pos = position(pos).map_err(Error::code)?;
    let parts = w.1.parts();
    let table = parts
        .systems
        .game
        .mob_spawns
        .get()
        .map(std::sync::Arc::as_ref);
    let difficulty = w.0.level().values.difficulty();
    let mob = mob::prepare_mob(w.0.level_mut(), table, kind, pos, difficulty, true, None);
    let drafts = &w.stacks().drafts;
    let mut entries = drafts.lock();
    if entries.len() >= 4096 {
        return Err(Error::code(status::LIMIT));
    }
    let handle = drafts.next.fetch_add(1, Ordering::Relaxed);
    entries.insert(
        handle,
        Box::new(Draft {
            owner,
            world,
            mob,
            saved: true,
            touched: Vec::new(),
        }),
    );
    Ok(handle)
}

pub(super) fn spawn(
    w: &mut PluginWorld<'_>,
    world: WorldHandle,
    handle: u64,
    kind: &str,
    pos: [f64; 3],
    mut nbt: Compound,
) -> Result<Uuid> {
    let owner = calling_plugin_id().ok_or_else(Error::wrong_phase)?;
    let draft = w.stacks().drafts.take(&owner, handle)?;
    if draft.world.index != world.index
        || draft.world.generation != world.generation
        || draft.mob.data.kind.type_id().name() != qualify(kind)
        || nbt.get_uuid("UUID").is_none()
        || [
            "Passengers",
            "equipment",
            "attributes",
            "Health",
            "Bukkit.invisible",
            "Bukkit.persist",
            "PersistenceRequired",
        ]
        .iter()
        .any(|k| nbt.get(k).is_some())
    {
        return Err(Error::invalid("invalid prepared mob spawn data"));
    }
    draft.fields(&mut nbt)?;
    let pos = position(pos).map_err(Error::code)?;
    let source = server_source(w, pos);
    let parts = w.1.parts();
    hybrid_command_exec::spawn_prepared(&mut env(w, &parts), &source, draft.mob, pos, &nbt)
        .map(|target| Uuid::from_u128(target.uuid))
        .map_err(|_| Error::invalid("could not spawn prepared mob"))
}

fn slot(index: u32) -> Result<EquipmentSlot> {
    u8::try_from(index)
        .ok()
        .and_then(EquipmentSlot::from_ordinal)
        .ok_or_else(|| Error::invalid("invalid equipment slot"))
}

fn attribute(key: Key) -> Result<Attribute> {
    super::entity_props::attribute_named(keys::require(key)?).map_err(Error::code)
}

impl EntitiesGlobal for Services {
    fn discard_prepared(&self, caller: &Caller<'_>, draft: u64) -> Result<()> {
        self.stacks.drafts.take(caller.id(), draft).map(drop)
    }

    fn prepared_property(&self, caller: &Caller<'_>, draft: u64, prop: u32) -> Result<f64> {
        self.stacks.drafts.with(caller.id(), draft, |d| match prop {
            prop::HEALTH => Ok(f64::from(d.mob.data.health)),
            prop::MAX_HEALTH => d.max_health(),
            prop::INVISIBLE => Ok(f64::from(d.mob.data.persistent_invisible)),
            prop::SAVED => Ok(f64::from(d.saved)),
            prop::PERSISTENT => Ok(f64::from(d.mob.data.persistent)),
            _ => Err(Error::invalid("unknown prepared mob property")),
        })
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "mob health is stored as a float"
    )]
    fn set_prepared_property(
        &self,
        caller: &Caller<'_>,
        draft: u64,
        prop: u32,
        value: f64,
    ) -> Result<()> {
        self.stacks.drafts.with(caller.id(), draft, |d| {
            match prop {
                prop::HEALTH if (0.0..=d.max_health()?).contains(&value) => {
                    d.mob.data.health = value as f32;
                }
                prop::INVISIBLE if matches!(value, 0.0 | 1.0) => {
                    d.mob.data.persistent_invisible = value != 0.0;
                }
                prop::SAVED if matches!(value, 0.0 | 1.0) => d.saved = value != 0.0,
                prop::PERSISTENT if matches!(value, 0.0 | 1.0) => {
                    d.mob.data.persistent = value != 0.0;
                }
                _ => return Err(Error::invalid("invalid prepared mob property")),
            }
            Ok(())
        })
    }

    fn prepared_attribute(
        &self,
        caller: &Caller<'_>,
        draft: u64,
        key: Key,
    ) -> Result<AttributeValue> {
        let a = attribute(key)?;
        self.stacks
            .drafts
            .with(caller.id(), draft, |d| d.attribute(a))
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "mob health is stored as a float"
    )]
    fn set_prepared_base(
        &self,
        caller: &Caller<'_>,
        draft: u64,
        key: Key,
        base: f64,
    ) -> Result<()> {
        let a = attribute(key)?;
        self.stacks.drafts.with(caller.id(), draft, |d| {
            d.attribute(a)?;
            let m = &mut d.mob.data;
            let base = a.sanitize(base);
            if !effect::set_mob_attribute_base(m, a, base) {
                m.effects.modifiers.set_base(a, base);
            }
            if !d.touched.contains(&a) {
                d.touched.push(a);
            }
            if a == Attribute::MAX_HEALTH {
                d.mob.data.health = d.mob.data.health.min(d.max_health()? as f32);
            }
            Ok(())
        })
    }

    fn prepared_slot(&self, caller: &Caller<'_>, draft: u64, index: u32) -> Result<ItemStack> {
        let slot = slot(index)?;
        let stack = self.stacks.drafts.with(caller.id(), draft, |d| {
            Ok(d.mob.data.equipment.get(slot).clone())
        })?;
        self.stacks.insert(stack)
    }

    fn set_prepared_slot(
        &self,
        caller: &Caller<'_>,
        draft: u64,
        index: u32,
        stack: ItemStack,
    ) -> Result<()> {
        let slot = slot(index)?;
        let stack = self.stacks.get(stack)?;
        self.stacks.drafts.with(caller.id(), draft, |d| {
            let _ = hybrid_game::equip::mob_set_slot(&mut d.mob.data, slot, stack);
            Ok(())
        })
    }

    fn prepared_data(&self, caller: &Caller<'_>, draft: u64) -> Result<String> {
        let mut out = Compound::new();
        self.stacks.drafts.with(caller.id(), draft, |d| {
            d.fields(&mut out)?;
            mob::save_equipment(&d.mob.data.equipment, &mut out);
            Ok(())
        })?;
        Ok(hybrid_nbt::snbt::to_string(&Tag::Compound(out)))
    }
}
