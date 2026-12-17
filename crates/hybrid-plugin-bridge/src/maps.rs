//! `hybrid.maps` for plugins: the server's map data by id, for Bukkit's `MapView`
//! and its renderers.

use hybrid_abi::maps::{MapInfo, map_flag, map_limits};
use hybrid_abi::{Key, Uuid};
use hybrid_plugin_host::api::{Caller, Error, MapsGlobal, Result, keys};

use super::Services;

impl Services {
    /// The server's maps.
    fn maps(&self) -> Result<std::sync::Arc<hybrid_game::map::Maps>> {
        let global = self.frame.upgrade().ok_or_else(Error::wrong_phase)?;
        Ok(std::sync::Arc::clone(&global.parts().world.level.maps))
    }

    /// Runs `f` on map `id`; [`hybrid_abi::status::NOT_FOUND`] without map data.
    fn with_map<R>(
        &self,
        id: i32,
        f: impl FnOnce(&mut hybrid_game::map::MapData) -> R,
    ) -> Result<R> {
        self.maps()?
            .with(id, f)
            .ok_or_else(|| Error::not_found("no map with that id"))
    }
}

/// A scale a plugin passes, checked.
fn scale(scale: u32) -> Result<i8> {
    (scale <= map_limits::MAX_SCALE)
        .then(|| i8::try_from(scale).ok())
        .flatten()
        .ok_or_else(|| Error::invalid("the scale is above 4"))
}

impl MapsGlobal for Services {
    fn info(&self, _caller: &Caller<'_>, id: i32) -> Result<MapInfo> {
        let (flags, scale, center_x, center_z, dimension) = self.with_map(id, |d| {
            let flags = [
                (d.tracking_position, map_flag::TRACKING_POSITION),
                (d.unlimited_tracking, map_flag::UNLIMITED_TRACKING),
                (d.locked, map_flag::LOCKED),
            ]
            .into_iter()
            .filter(|&(on, _)| on)
            .fold(0, |f, (_, flag)| f | flag);
            (flags, d.scale, d.x_center, d.z_center, d.dimension.clone())
        })?;
        Ok(MapInfo {
            size: u32::try_from(size_of::<MapInfo>()).unwrap_or(u32::MAX),
            flags,
            scale: u32::try_from(scale).unwrap_or(0),
            center_x,
            center_z,
            dimension: keys::intern(&dimension)?,
        })
    }

    fn set_info(&self, _caller: &Caller<'_>, id: i32, info: &MapInfo) -> Result<()> {
        if (info.size as usize) < size_of::<MapInfo>() {
            return Err(Error::invalid("the map record is too small"));
        }
        let known = map_flag::TRACKING_POSITION | map_flag::UNLIMITED_TRACKING | map_flag::LOCKED;
        if info.flags & !known != 0 {
            return Err(Error::invalid("unknown map flags"));
        }
        let (scale, dimension) = (
            self::scale(info.scale)?,
            keys::require(info.dimension)?.to_owned(),
        );
        self.with_map(id, |d| {
            d.scale = scale;
            d.x_center = info.center_x;
            d.z_center = info.center_z;
            d.dimension = dimension;
            d.tracking_position = info.flags & map_flag::TRACKING_POSITION != 0;
            d.unlimited_tracking = info.flags & map_flag::UNLIMITED_TRACKING != 0;
            d.locked = info.flags & map_flag::LOCKED != 0;
            d.dirty = true;
            d.resend_all();
        })
    }

    fn create(
        &self,
        _caller: &Caller<'_>,
        dimension: Key,
        x: i32,
        z: i32,
        scale: u32,
        flags: u32,
    ) -> Result<i32> {
        if flags & !(map_flag::TRACKING_POSITION | map_flag::UNLIMITED_TRACKING) != 0 {
            return Err(Error::invalid("unknown map flags"));
        }
        let data = hybrid_game::map::MapData::fresh(
            f64::from(x),
            f64::from(z),
            self::scale(scale)?,
            flags & map_flag::TRACKING_POSITION != 0,
            flags & map_flag::UNLIMITED_TRACKING != 0,
            keys::require(dimension)?.to_owned(),
        );
        let maps = self.maps()?;
        let id = maps.free_id();
        maps.set(id, data);
        Ok(id)
    }

    fn colors(&self, _caller: &Caller<'_>, id: i32, out: &mut [u8]) -> Result<()> {
        let out = out
            .get_mut(..map_limits::COLORS as usize)
            .ok_or_else(|| Error::invalid("the output has room for less than 16384 colours"))?;
        self.with_map(id, |d| {
            for (slot, &c) in out.iter_mut().zip(&d.colors) {
                *slot = c.cast_unsigned();
            }
        })
    }

    fn holders(&self, _caller: &Caller<'_>, id: i32, out: &mut dyn FnMut(&Uuid)) -> Result<()> {
        let holders: Vec<u128> = self.with_map(id, |d| d.holder_uuids().collect())?;
        for uuid in holders {
            out(&Uuid::from_u128(uuid));
        }
        Ok(())
    }

    fn set_plugin_drawn(&self, _caller: &Caller<'_>, id: i32, drawn: bool) -> Result<()> {
        self.with_map(id, |d| {
            if d.plugin_drawn && !drawn {
                d.resend_all();
            }
            d.plugin_drawn = drawn;
        })
    }
}
