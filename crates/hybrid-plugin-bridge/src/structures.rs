//! `hybrid.structures` for plugins: structure templates by handle, loaded from files,
//! captured from a world (`fillFromWorld`) and placed into one (`placeInWorld`) as structure
//! blocks and `/place template` do, and the server's templates by key.
//!
//! Dupes: placing copies the template's block entity data and entities into the world, never
//! the world's (a block entity there is cleared before the template's data loads, entities get
//! new UUIDs); capturing only reads. Templates never change after they are made.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError};

use hybrid_abi::structures::{
    PlaceSpec, TemplateInfo, capture_flag, forget_flag, mirror, place_flag, rotation, store_flag,
};
use hybrid_abi::{BlockBox, WorldHandle};
use hybrid_base::BlockPos;
use hybrid_game::block::PlaceSettings;
use hybrid_plugin_host::api::{
    Caller, Error, Result, StructuresGlobal, StructuresRead, StructuresWrite,
};
use hybrid_plugin_host::lockcheck::CheckedMutex;
use hybrid_worldgen::template::structure::{Palette, StructureTemplate};
use hybrid_worldgen::template::transform::{Mirror, Rotation};

use super::blocks::HeldStacks;
use super::{LevelView, PluginWorld, ReadWorld, Services};

/// The most templates all plugins hold at once.
const MAX_TEMPLATES: usize = 65_536;

/// The largest area a capture reads, in blocks (a 512 × 384 × 512 box).
const MAX_CAPTURE: i64 = 512 * 384 * 512;

/// The templates plugins hold, by handle, with the plugin that made each.
#[derive(Debug)]
pub struct Templates {
    by_handle: CheckedMutex<HashMap<u64, (String, Arc<StructureTemplate>)>>,
    last: AtomicU64,
}

impl Default for Templates {
    fn default() -> Self {
        Templates {
            by_handle: CheckedMutex::new("structures.templates", HashMap::new()),
            last: AtomicU64::new(0),
        }
    }
}

impl Templates {
    fn add(&self, plugin: &str, template: Arc<StructureTemplate>) -> Result<u64> {
        let mut map = self
            .by_handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if map.len() >= MAX_TEMPLATES {
            return Err(Error::new(
                hybrid_abi::status::LIMIT,
                "too many structure templates",
            ));
        }
        let handle = self.last.fetch_add(1, Ordering::Relaxed) + 1;
        map.insert(handle, (plugin.to_owned(), template));
        Ok(handle)
    }

    fn get(&self, handle: u64) -> Result<Arc<StructureTemplate>> {
        self.by_handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&handle)
            .map(|(_, t)| Arc::clone(t))
            .ok_or_else(|| Error::not_found("no such structure template"))
    }

    fn release(&self, plugin: &str, handle: u64) -> Result<()> {
        let mut map = self
            .by_handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match map.get(&handle) {
            Some((owner, _)) if owner == plugin => {
                map.remove(&handle);
                Ok(())
            }
            _ => Err(Error::not_found("no such structure template of the plugin")),
        }
    }

    /// Frees the templates of a disabled plugin.
    pub fn plugin_disabled(&self, plugin: &str) {
        self.by_handle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|_, (owner, _)| owner != plugin);
    }
}

/// A disabled plugin's templates are freed.
pub(super) fn plugin_disabled(services: &Services, plugin: &str) {
    services.stacks().templates.plugin_disabled(plugin);
}

impl HeldStacks for Services {
    fn stacks(&self) -> &super::items::Stacks {
        &self.stacks
    }
}

fn info_of(template: &StructureTemplate) -> TemplateInfo {
    let size = template.size();
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    TemplateInfo {
        size: hybrid_abi::size_of::<TemplateInfo>(),
        extent: hybrid_abi::BlockPos {
            x: size.x,
            y: size.y,
            z: size.z,
        },
        palettes: count(template.palettes().len()),
        blocks: count(template.palettes().first().map_or(0, Palette::len)),
        entities: count(template.entities().len()),
    }
}

/// A key of the server's templates: `namespace:path` (the namespace defaults to `minecraft`).
fn valid_key(key: &str) -> Result<&str> {
    let ok = !key.is_empty()
        && key.len() <= 256
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./:".contains(c))
        && key.matches(':').count() <= 1;
    if ok {
        Ok(key)
    } else {
        Err(Error::invalid("not a structure key"))
    }
}

impl StructuresGlobal for Services {
    fn load(&self, caller: &Caller<'_>, nbt: &[u8]) -> Result<u64> {
        let template = StructureTemplate::from_file_bytes(nbt)
            .map_err(|e| Error::invalid(format!("no structure file: {e}")))?;
        self.stacks().templates.add(caller.id(), Arc::new(template))
    }

    fn save(&self, _caller: &Caller<'_>, template: u64) -> Result<Vec<u8>> {
        let template = self.stacks().templates.get(template)?;
        template
            .to_gzip()
            .map_err(|e| Error::new(hybrid_abi::status::ERROR, e.to_string()))
    }

    fn find(&self, caller: &Caller<'_>, key: &str) -> Result<u64> {
        let global = self.live()?;
        let template = global
            .parts()
            .world
            .templates
            .get(valid_key(key)?)
            .map_err(|e| Error::new(hybrid_abi::status::ERROR, e.to_string()))?
            .ok_or_else(|| Error::not_found("no structure template of that key"))?;
        self.stacks().templates.add(caller.id(), template)
    }

    fn info(&self, _caller: &Caller<'_>, template: u64) -> Result<TemplateInfo> {
        let template = self.stacks().templates.get(template)?;
        Ok(info_of(&template))
    }

    fn release(&self, caller: &Caller<'_>, template: u64) -> Result<()> {
        self.stacks().templates.release(caller.id(), template)
    }

    fn store(&self, _caller: &Caller<'_>, key: &str, template: u64, flags: u32) -> Result<()> {
        if flags & !store_flag::SAVE != 0 {
            return Err(Error::invalid("unknown store flags"));
        }
        let key = valid_key(key)?;
        let template = self.stacks().templates.get(template)?;
        let global = self.live()?;
        global
            .parts()
            .world
            .templates
            .put(key, StructureTemplate::clone(&template));
        if flags & store_flag::SAVE != 0 {
            let saved = global
                .parts()
                .world
                .templates
                .save(key)
                .map_err(|e| Error::new(hybrid_abi::status::ERROR, e.to_string()))?;
            if !saved {
                return Err(Error::new(
                    hybrid_abi::status::ERROR,
                    "the server has no generated folder for this key",
                ));
            }
        }
        Ok(())
    }

    fn forget(&self, _caller: &Caller<'_>, key: &str, flags: u32) -> Result<()> {
        if flags & !forget_flag::DELETE != 0 {
            return Err(Error::invalid("unknown forget flags"));
        }
        let key = valid_key(key)?;
        let global = self.live()?;
        global.parts().world.templates.remove(key);
        if flags & forget_flag::DELETE != 0 {
            global
                .parts()
                .world
                .templates
                .delete(key)
                .map_err(|e| Error::new(hybrid_abi::status::ERROR, e.to_string()))?;
        }
        Ok(())
    }
}

/// `fillFromWorld` of an area, structure voids left out.
fn capture<W: ReadWorld + HeldStacks + ?Sized>(
    world: &W,
    area: BlockBox,
    flags: u32,
) -> Result<u64> {
    if flags & !capture_flag::ENTITIES != 0 {
        return Err(Error::invalid("unknown capture flags"));
    }
    let (min, max) = (area.min, area.max);
    let extent = |a: i32, b: i32| i64::from(b) - i64::from(a) + 1;
    let (sx, sy, sz) = (
        extent(min.x, max.x),
        extent(min.y, max.y),
        extent(min.z, max.z),
    );
    if sx < 1 || sy < 1 || sz < 1 || sx * sy * sz > MAX_CAPTURE {
        return Err(Error::invalid("the area is empty or too large"));
    }
    let level = world.level()?;
    let size = BlockPos::new(
        i32::try_from(sx).unwrap_or(0),
        i32::try_from(sy).unwrap_or(0),
        i32::try_from(sz).unwrap_or(0),
    );
    let template = level.capture_structure(
        BlockPos::new(min.x, min.y, min.z),
        size,
        flags & capture_flag::ENTITIES != 0,
        &[hybrid_data::block::ids::STRUCTURE_VOID],
    );
    let plugin = hybrid_plugin_host::api::calling_plugin_id().ok_or_else(Error::wrong_phase)?;
    world.stacks().templates.add(&plugin, Arc::new(template))
}

impl StructuresRead for PluginWorld<'_> {
    fn capture(&self, _world: WorldHandle, area: BlockBox, flags: u32) -> Result<u64> {
        capture(self, area, flags)
    }
}

impl StructuresRead for LevelView<'_> {
    fn capture(&self, _world: WorldHandle, area: BlockBox, flags: u32) -> Result<u64> {
        capture(self, area, flags)
    }
}

/// The settings of a plugin's placement, checked against the template.
fn settings(spec: &PlaceSpec, template: &StructureTemplate) -> Result<(BlockPos, PlaceSettings)> {
    if spec.size < hybrid_abi::size_of::<PlaceSpec>() {
        return Err(Error::invalid("the place spec is too small"));
    }
    let rotation = match spec.rotation {
        rotation::NONE => Rotation::None,
        rotation::CLOCKWISE_90 => Rotation::Clockwise90,
        rotation::CLOCKWISE_180 => Rotation::Clockwise180,
        rotation::COUNTERCLOCKWISE_90 => Rotation::Counterclockwise90,
        _ => return Err(Error::invalid("unknown rotation")),
    };
    let mirror = match spec.mirror {
        mirror::NONE => Mirror::None,
        mirror::LEFT_RIGHT => Mirror::LeftRight,
        mirror::FRONT_BACK => Mirror::FrontBack,
        _ => return Err(Error::invalid("unknown mirror")),
    };
    if !(0.0..=1.0).contains(&spec.integrity) {
        return Err(Error::invalid("the integrity is outside 0 to 1"));
    }
    let palette = match spec.palette {
        hybrid_abi::structures::palette::RANDOM => None,
        p => Some(
            usize::try_from(p)
                .ok()
                .filter(|&p| p < template.palettes().len())
                .ok_or_else(|| Error::invalid("no such palette"))?,
        ),
    };
    if spec.flags & !(place_flag::ENTITIES | place_flag::STRICT) != 0 {
        return Err(Error::invalid("unknown place flags"));
    }
    let p = spec.pos;
    if p.x.unsigned_abs() >= 30_000_000 || p.z.unsigned_abs() >= 30_000_000 {
        return Err(Error::invalid("the position is outside the world"));
    }
    Ok((
        BlockPos::new(p.x, p.y, p.z),
        PlaceSettings {
            mirror,
            rotation,
            ignore_entities: spec.flags & place_flag::ENTITIES == 0,
            integrity: spec.integrity,
            seed: spec.seed,
            strict: spec.flags & place_flag::STRICT != 0,
            palette,
        },
    ))
}

impl StructuresWrite for PluginWorld<'_> {
    fn place(&mut self, _world: WorldHandle, template: u64, spec: &PlaceSpec) -> Result<bool> {
        let template = self.stacks().templates.get(template)?;
        let (pos, settings) = settings(spec, &template)?;
        Ok(self
            .0
            .level_mut()
            .place_structure(&template, pos, &settings))
    }
}

impl StructuresWrite for LevelView<'_> {}
