//! Map data of one map id: colours, decorations, banners, frames and their tracking.

use super::{
    Banner, Carrier, Decoration, Frame, Holder, MAX_SCALE, MapData, TRACKED_DECORATION_LIMIT,
    decoration_type, frame_key, player_types, track_count,
};
use crate::state::Level;
use hybrid_base::BlockPos;
use hybrid_base::jcast;
use hybrid_data::names;
use hybrid_nbt::{Compound, List, Tag};
use hybrid_protocol::packets::play::clientbound::{
    MapDecoration as WireDecoration, MapItemData, MapPatch,
};
use hybrid_protocol::text::Component;

impl MapData {
    fn new(
        dimension: String,
        x_center: i32,
        z_center: i32,
        scale: i8,
        tracking_position: bool,
        unlimited_tracking: bool,
        locked: bool,
    ) -> MapData {
        MapData {
            dimension,
            x_center,
            z_center,
            scale,
            tracking_position,
            unlimited_tracking,
            locked,
            colors: vec![0; 16384],
            banners: Vec::new(),
            frames: Vec::new(),
            decorations: Vec::new(),
            tracked_count: 0,
            holders: Vec::new(),
            dirty: false,
            plugin_drawn: false,
        }
    }

    /// Reads the `data` compound (`MapItemSavedData.CODEC`).
    pub fn load(c: &Compound) -> Option<MapData> {
        let int = |k: &str| match c.get(k) {
            Some(Tag::Int(v)) => Some(*v),
            _ => None,
        };
        let dimension = match c.get("dimension") {
            Some(Tag::String(s)) => s.clone(),
            _ => return None,
        };
        let mut data = MapData::new(
            dimension,
            int("xCenter")?,
            int("zCenter")?,
            match c.get("scale") {
                Some(Tag::Byte(v)) => (*v).clamp(0, MAX_SCALE),
                _ => 0,
            },
            c.get_bool_or("trackingPosition", true),
            c.get_bool_or("unlimitedTracking", false),
            c.get_bool_or("locked", false),
        );
        if let Some(Tag::ByteArray(b)) = c.get("colors")
            && b.len() == 16384
        {
            data.colors.clone_from(b);
        }
        let list = |k: &str| -> Vec<Compound> {
            match c.get(k) {
                Some(Tag::List(l)) => {
                    l.0.iter()
                        .filter_map(|t| match t {
                            Tag::Compound(c) => Some(c.clone()),
                            _ => None,
                        })
                        .collect()
                }
                _ => Vec::new(),
            }
        };
        for banner in list("banners").iter().filter_map(Banner::load) {
            let (id, kind, name) = (banner.id(), banner.decoration(), banner.name.clone());
            let (x, z) = (f64::from(banner.pos.x), f64::from(banner.pos.z));
            data.banners.retain(|b| b.id() != id);
            data.banners.push(banner);
            data.add_decoration(kind, None, &id, x, z, 180.0, name);
        }
        for frame in list("frames").iter().filter_map(Frame::load) {
            let key = frame_key(frame.entity_id);
            let (x, z, rot) = (
                f64::from(frame.pos.x),
                f64::from(frame.pos.z),
                f64::from(frame.rotation),
            );
            data.frames.retain(|f| f.pos != frame.pos);
            data.frames.push(frame);
            data.add_decoration(
                decoration_type(names::map_decoration_type::FRAME),
                None,
                &key,
                x,
                z,
                rot,
                None,
            );
        }
        Some(data)
    }

    /// The `data` compound.
    pub fn save(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("dimension", Tag::String(self.dimension.clone()));
        c.insert("xCenter", Tag::Int(self.x_center));
        c.insert("zCenter", Tag::Int(self.z_center));
        c.insert("scale", Tag::Byte(self.scale));
        c.insert("colors", Tag::ByteArray(self.colors.clone()));
        // `MapItemSavedData.CODEC`: fields at their default are left out.
        if !self.tracking_position {
            c.insert("trackingPosition", Tag::Byte(0));
        }
        if self.unlimited_tracking {
            c.insert("unlimitedTracking", Tag::Byte(1));
        }
        if self.locked {
            c.insert("locked", Tag::Byte(1));
        }
        if !self.banners.is_empty() {
            c.insert(
                "banners",
                Tag::List(List(self.banners.iter().map(Banner::save).collect())),
            );
        }
        if !self.frames.is_empty() {
            c.insert(
                "frames",
                Tag::List(List(self.frames.iter().map(Frame::save).collect())),
            );
        }
        c
    }

    /// `MapItemSavedData.createFresh(originX, originZ, scale, …)`.
    pub fn fresh(
        origin_x: f64,
        origin_z: f64,
        scale: i8,
        tracking_position: bool,
        unlimited_tracking: bool,
        dimension: String,
    ) -> MapData {
        let scale = scale.clamp(0, MAX_SCALE);
        let size = 128i32 << scale;
        let area_x = jcast::d2i(((origin_x + 64.0) / f64::from(size)).floor());
        let area_z = jcast::d2i(((origin_z + 64.0) / f64::from(size)).floor());
        MapData::new(
            dimension,
            area_x * size + size / 2 - 64,
            area_z * size + size / 2 - 64,
            scale,
            tracking_position,
            unlimited_tracking,
            false,
        )
    }

    /// `scaled()`: a fresh map one scale up around the same centre.
    #[must_use]
    pub fn scaled(&self) -> MapData {
        MapData::fresh(
            f64::from(self.x_center),
            f64::from(self.z_center),
            (self.scale + 1).clamp(0, MAX_SCALE),
            self.tracking_position,
            self.unlimited_tracking,
            self.dimension.clone(),
        )
    }

    /// `locked()`: a locked copy with the colours, banners and decorations (no frames).
    #[must_use]
    pub fn locked(&self) -> MapData {
        let mut copy = MapData::new(
            self.dimension.clone(),
            self.x_center,
            self.z_center,
            self.scale,
            self.tracking_position,
            self.unlimited_tracking,
            true,
        );
        copy.banners.clone_from(&self.banners);
        copy.decorations.clone_from(&self.decorations);
        copy.tracked_count = self.tracked_count;
        copy.colors.clone_from(&self.colors);
        copy
    }

    /// The decorations, in order.
    pub fn decorations(&self) -> impl Iterator<Item = &Decoration> {
        self.decorations.iter().map(|(_, d)| d)
    }

    fn set_decorations_dirty(&mut self) {
        for h in &mut self.holders {
            h.dirty_decorations = true;
        }
    }

    /// `removeDecoration`.
    fn remove_decoration(&mut self, key: &str) {
        if let Some(i) = self.decorations.iter().position(|(k, _)| k == key) {
            let (_, d) = self.decorations.remove(i);
            if track_count(d.kind) {
                self.tracked_count -= 1;
            }
        }
        self.set_decorations_dirty();
    }

    /// `calculateRotation`: spinning in the Nether (with a level), else the yaw.
    fn rotation(&self, game_time: Option<i64>, y_rot: f64) -> i8 {
        if self.dimension == names::dimension::THE_NETHER
            && let Some(time) = game_time
        {
            let s = jcast::l2i(time / 10);
            return (s
                .wrapping_mul(s)
                .wrapping_mul(34_187_121)
                .wrapping_add(s.wrapping_mul(121))
                >> 15
                & 15) as i8;
        }
        let adjusted = if y_rot < 0.0 {
            y_rot - 8.0
        } else {
            y_rot + 8.0
        };
        jcast::i2b(jcast::d2i(adjusted * 16.0 / 360.0))
    }

    /// `addDecoration`.
    #[allow(clippy::too_many_arguments, reason = "one parameter per field")]
    fn add_decoration(
        &mut self,
        kind: u16,
        game_time: Option<i64>,
        key: &str,
        x: f64,
        z: f64,
        y_rot: f64,
        name: Option<Component>,
    ) {
        let scaling = jcast::i2f(1i32 << self.scale);
        let xd = jcast::d2f(x - f64::from(self.x_center)) / scaling;
        let yd = jcast::d2f(z - f64::from(self.z_center)) / scaling;
        let Some((kind, px, py, rot)) = self.location(kind, game_time, y_rot, xd, yd) else {
            self.remove_decoration(key);
            return;
        };
        let new = Decoration {
            kind,
            x: px,
            y: py,
            rot: rot & 15,
            name,
        };
        let previous = match self.decorations.iter_mut().find(|(k, _)| k == key) {
            Some((_, d)) if *d == new => return,
            Some((_, d)) => Some(std::mem::replace(d, new.clone())),
            None => {
                self.decorations.push((key.to_owned(), new.clone()));
                None
            }
        };
        if previous.is_some_and(|p| track_count(p.kind)) {
            self.tracked_count -= 1;
        }
        if track_count(new.kind) {
            self.tracked_count += 1;
        }
        self.set_decorations_dirty();
    }

    /// `calculateDecorationLocationAndType`.
    fn location(
        &self,
        kind: u16,
        game_time: Option<i64>,
        y_rot: f64,
        xd: f32,
        yd: f32,
    ) -> Option<(u16, i8, i8, i8)> {
        let cx = clamp_map_coordinate(xd);
        let cy = clamp_map_coordinate(yd);
        let [player, off_map, off_limits] = player_types();
        if kind == player {
            let kind = if is_inside_map(xd, yd) {
                kind
            } else if xd.abs() < 320.0 && yd.abs() < 320.0 {
                off_map
            } else if self.unlimited_tracking {
                off_limits
            } else {
                return None;
            };
            return Some((kind, cx, cy, self.rotation(game_time, y_rot)));
        }
        if !is_inside_map(xd, yd) && !self.unlimited_tracking {
            return None;
        }
        Some((kind, cx, cy, self.rotation(game_time, y_rot)))
    }

    /// `tickCarriedBy(player, stack, null)`: `carrier` is the ticking player's current state;
    /// `statics` are the `map_decorations` of the stack (key, type, x, z, rotation).
    pub fn tick_carried_by(
        &mut self,
        carrier: &Carrier,
        statics: &[(String, u16, f64, f64, f32)],
        game_time: i64,
    ) {
        self.tick_carried_in(carrier, statics, game_time, None);
    }

    /// `isTrackedCountOverLimit(limit)`.
    pub fn is_tracked_count_over_limit(&self, limit: i32) -> bool {
        self.tracked_count > limit
    }

    /// `removedFromFrame(pos, entityId)`.
    pub fn removed_from_frame(&mut self, pos: BlockPos, entity_id: i32) {
        self.remove_decoration(&frame_key(entity_id));
        self.frames.retain(|f| f.pos != pos);
        self.dirty = true;
    }

    /// `tickCarriedBy(player, stack, placedInFrame)`: `frame` is the frame the map is in
    /// (its block position, rotation `direction2D * 90` and network id).
    pub fn tick_carried_in(
        &mut self,
        carrier: &Carrier,
        statics: &[(String, u16, f64, f64, f32)],
        game_time: i64,
        frame: Option<Frame>,
    ) {
        let in_frame = frame.is_some();
        match self
            .holders
            .iter()
            .position(|h| h.carrier.uuid == carrier.uuid)
        {
            Some(i) => {
                let c = &mut self.holders[i].carrier;
                if c.name != carrier.name {
                    c.name.clone_from(&carrier.name);
                }
                if c.dimension != carrier.dimension {
                    c.dimension.clone_from(&carrier.dimension);
                }
                (c.x, c.z, c.y_rot) = (carrier.x, carrier.z, carrier.y_rot);
                (c.has_map, c.invisible) = (carrier.has_map, carrier.invisible);
            }
            None => self.holders.push(Holder::new(carrier.clone())),
        }
        if !carrier.has_map {
            self.remove_decoration(&carrier.name);
        }
        let player = player_types()[0];
        // Java's loop over `carriedBy` with removals skips the entry after a removed one.
        let mut i = 0;
        while i < self.holders.len() {
            let h = &self.holders[i];
            let (uuid, has_map, invisible) =
                (h.carrier.uuid, h.carrier.has_map, h.carrier.invisible);
            let (x, z, y_rot) = (h.carrier.x, h.carrier.z, h.carrier.y_rot);
            let same_dimension = h.carrier.dimension == self.dimension;
            // The name is lent out while the decorations change.
            let name = std::mem::take(&mut self.holders[i].carrier.name);
            let removed = if has_map || in_frame {
                if !in_frame && same_dimension && self.tracking_position {
                    self.add_decoration(
                        player,
                        Some(game_time),
                        &name,
                        x,
                        z,
                        f64::from(y_rot),
                        None,
                    );
                }
                false
            } else {
                self.holders.remove(i);
                self.remove_decoration(&name);
                true
            };
            if uuid != carrier.uuid && invisible {
                self.remove_decoration(&name);
            }
            if !removed && let Some(h) = self.holders.get_mut(i) {
                h.carrier.name = name;
            }
            i += 1;
        }
        if let Some(frame) = frame
            && self.tracking_position
        {
            if let Some(existing) = self.frames.iter().find(|f| f.pos == frame.pos)
                && existing.entity_id != frame.entity_id
            {
                let key = frame_key(existing.entity_id);
                self.remove_decoration(&key);
            }
            self.add_decoration(
                decoration_type(names::map_decoration_type::FRAME),
                Some(game_time),
                &frame_key(frame.entity_id),
                f64::from(frame.pos.x),
                f64::from(frame.pos.z),
                f64::from(frame.rotation),
                None,
            );
            let old = self.frames.iter().position(|f| f.pos == frame.pos);
            let changed = old.is_none_or(|i| self.frames[i] != frame);
            if let Some(i) = old {
                self.frames[i] = frame;
            } else {
                self.frames.push(frame);
            }
            if changed {
                self.dirty = true;
            }
        }
        let missing = statics
            .iter()
            .any(|(k, ..)| !self.decorations.iter().any(|(d, _)| d == k));
        if missing {
            for (key, kind, x, z, rot) in statics {
                if !self.decorations.iter().any(|(d, _)| d == key) {
                    self.add_decoration(*kind, Some(game_time), key, *x, *z, f64::from(*rot), None);
                }
            }
        }
    }

    /// The player no longer carries the map (it left the inventory or the player left).
    pub fn carrier_gone(&mut self, uuid: u128) {
        if let Some(h) = self.holders.iter_mut().find(|h| h.carrier.uuid == uuid) {
            h.carrier.has_map = false;
        }
    }

    pub(super) fn set_color(&mut self, x: i32, y: i32, value: i8) {
        if let Some(c) = usize::try_from(x + y * 128)
            .ok()
            .and_then(|i| self.colors.get_mut(i))
        {
            *c = value;
        }
        self.dirty = true;
        for h in &mut self.holders {
            h.mark_colors_dirty(x, y);
        }
    }

    /// `updateColor`: whether the colour changed.
    pub(super) fn update_color(&mut self, x: i32, y: i32, value: i8) -> bool {
        let old = usize::try_from(x + y * 128)
            .ok()
            .and_then(|i| self.colors.get(i))
            .copied();
        if old == Some(value) {
            false
        } else {
            self.set_color(x, y, value);
            true
        }
    }

    /// `toggleBanner`: adds or removes the marker of the banner at `pos`; `false` when there
    /// is no banner, it is outside the map or there are too many markers.
    pub fn toggle_banner(&mut self, level: &Level, pos: BlockPos) -> bool {
        let x = f64::from(pos.x) + 0.5;
        let z = f64::from(pos.z) + 0.5;
        let scale = f64::from(1i32 << self.scale);
        let xd = (x - f64::from(self.x_center)) / scale;
        let yd = (z - f64::from(self.z_center)) / scale;
        if !(xd >= -63.0 && yd >= -63.0 && xd <= 63.0 && yd <= 63.0) {
            return false;
        }
        let Some(banner) = Banner::from_world(level, pos) else {
            return false;
        };
        let id = banner.id();
        if let Some(i) = self.banners.iter().position(|b| *b == banner) {
            self.banners.remove(i);
            self.remove_decoration(&id);
            self.dirty = true;
            return true;
        }
        if self.tracked_count <= TRACKED_DECORATION_LIMIT {
            let (kind, name) = (banner.decoration(), banner.name.clone());
            self.banners.retain(|b| b.id() != id);
            self.banners.push(banner);
            self.add_decoration(kind, Some(level.game_time()), &id, x, z, 180.0, name);
            self.dirty = true;
            return true;
        }
        false
    }

    /// `checkBanners`: markers in the column whose banner changed or went away are removed.
    pub(super) fn check_banners(&mut self, level: &Level, x: i32, z: i32) {
        if self.banners.is_empty() {
            return;
        }
        let mut i = 0;
        while i < self.banners.len() {
            let expected = self.banners[i].clone();
            if expected.pos.x == x
                && expected.pos.z == z
                && Banner::from_world(level, expected.pos).as_ref() != Some(&expected)
            {
                self.banners.remove(i);
                self.remove_decoration(&expected.id());
                self.dirty = true;
                continue;
            }
            i += 1;
        }
    }

    /// `HoldingPlayer.nextUpdatePacket` of the carrier `uuid`.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "redstone power, levels, map bytes and frequencies are small bounded values (0..=255)"
    )]
    pub fn next_update_packet(&mut self, uuid: u128, id: i32) -> Option<MapItemData> {
        let (scale, locked, drawn) = (self.scale, self.locked, self.plugin_drawn);
        let colors = &self.colors;
        let h = self.holders.iter_mut().find(|h| h.carrier.uuid == uuid)?;
        let patch = if h.dirty_data {
            h.dirty_data = false;
            let width = h.max_x + 1 - h.min_x;
            let height = h.max_y + 1 - h.min_y;
            let mut out = Vec::with_capacity(usize::try_from(width * height).unwrap_or(0));
            for y in 0..height {
                let row = usize::try_from(h.min_x + (h.min_y + y) * 128).unwrap_or(0);
                let width = usize::try_from(width).unwrap_or(0);
                if let Some(src) = colors.get(row..row + width) {
                    out.extend(src.iter().map(|&c| c.cast_unsigned()));
                }
            }
            Some(MapPatch {
                start_x: h.min_x as u8,
                start_y: h.min_y as u8,
                width: width as u8,
                height: height as u8,
                colors: out,
            })
        } else {
            None
        };
        let patch = patch.filter(|_| !drawn);
        let send_decorations = h.dirty_decorations && {
            let t = h.tick;
            h.tick = h.tick.wrapping_add(1);
            t % 5 == 0
        };
        if send_decorations {
            h.dirty_decorations = false;
        }
        if !send_decorations && patch.is_none() {
            return None;
        }
        let decorations = send_decorations.then(|| {
            self.decorations
                .iter()
                .map(|(_, d)| WireDecoration {
                    kind: i32::from(d.kind),
                    x: d.x,
                    y: d.y,
                    rot: d.rot,
                    name: d.name.clone(),
                })
                .collect()
        });
        Some(MapItemData {
            map_id: id,
            scale,
            locked,
            decorations,
            patch,
        })
    }
}

impl MapData {
    /// The UUIDs of the players the map's updates go to (`carriedBy`).
    pub fn holder_uuids(&self) -> impl Iterator<Item = u128> + '_ {
        self.holders.iter().map(|h| h.carrier.uuid)
    }

    /// Every holder gets the whole map and its markers again.
    pub fn resend_all(&mut self) {
        for h in &mut self.holders {
            (h.dirty_data, h.dirty_decorations) = (true, true);
            (h.min_x, h.min_y, h.max_x, h.max_y) = (0, 0, 127, 127);
        }
    }
}

/// `isInsideMap`.
fn is_inside_map(xd: f32, yd: f32) -> bool {
    (-63.0..=63.0).contains(&xd) && (-63.0..=63.0).contains(&yd)
}

/// `clampMapCoordinate`.
pub(super) fn clamp_map_coordinate(d: f32) -> i8 {
    if d <= -63.0 {
        -128
    } else if d >= 63.0 {
        127
    } else {
        // `deltaFromCenter * 2.0F + 0.5`: the addition is in double.
        jcast::i2b(jcast::d2i(f64::from(d * 2.0) + 0.5))
    }
}
