//! Entity data, particles and explosions.

use super::{Cx, JSON_TEXT_MAX, V1_21, V1_21_2, V1_21_4, V1_21_5, V1_21_9, skip_profile};
use crate::Result;
use crate::common;
use crate::io;
use crate::legacy::{self, V1_20_2, V1_20_3, V1_20_5};
use hybrid_base::jcast;
use hybrid_protocol::Error;
use hybrid_protocol::codec::{Reader, write_str, write_varint, write_varlong};

impl Cx<'_, '_> {
    /// Entity data items, by the generated per-type layouts of both versions.
    pub(super) fn entity_data(
        &self,
        kind: i32,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        let t = self.t;
        let layout = usize::try_from(kind)
            .ok()
            .and_then(|k| t.entity_data.get(k))
            .copied()
            .unwrap_or(&[]);
        for _ in 0..256 {
            let index = r.u8()?;
            if index == 0xff {
                out.push(0xff);
                return Ok(true);
            }
            let serializer = r.varint()?;
            let new_name = usize::try_from(serializer)
                .ok()
                .and_then(|s| t.new_serializers.get(s))
                .copied()
                .ok_or(Error::Invalid("entity data serializer"))?;
            let target = layout
                .get(usize::from(index))
                .copied()
                .filter(|&m| m != u16::MAX);
            let mut value = Vec::new();
            let old_name = target.and_then(|m| {
                t.old_serializers
                    .get(usize::from(u8::try_from(m & 0xff).unwrap_or(0)))
                    .copied()
            });
            let keep = self.data_value(new_name, old_name.unwrap_or(""), r, &mut value)?;
            if keep && let (Some(m), Some(old_name)) = (target, old_name) {
                let old_serializer = t
                    .old_serializers
                    .iter()
                    .position(|s| *s == old_name)
                    .and_then(|i| i32::try_from(i).ok())
                    .unwrap_or(0);
                out.push(u8::try_from(m >> 8).unwrap_or(0xff));
                write_varint(out, old_serializer);
                out.extend_from_slice(&value);
            }
        }
        Err(Error::Invalid("entity data without end"))
    }

    /// One entity data value of serializer `new` (newer version) for serializer `old` (older
    /// version; empty if it has no such item). `false` leaves the item out.
    fn data_value(
        &self,
        new: &str,
        old: &str,
        r: &mut Reader<'_>,
        out: &mut Vec<u8>,
    ) -> Result<bool> {
        let same = new == old
            || matches!(
                (new, old),
                ("optional_living_entity_reference", "optional_uuid")
            );
        match new {
            "byte" | "boolean" => io::bytes(r, out, 1)?,
            "int"
            | "direction"
            | "pose"
            | "optional_unsigned_int"
            | "sniffer_state"
            | "armadillo_state"
            | "copper_golem_state"
            | "weathering_copper_state"
            | "dye_color" => {
                io::varint(r, out)?;
            }
            "humanoid_arm" => {
                let arm = r.varint()?;
                if old == "byte" {
                    out.push(u8::try_from(arm).unwrap_or(1));
                    return Ok(true);
                }
                write_varint(out, arm);
            }
            "long" => {
                write_varlong(out, r.varlong()?);
            }
            "float" => io::bytes(r, out, 4)?,
            "string" => io::string(r, out)?,
            "component" => self.component(r, out)?,
            "compound_tag" => legacy::nbt(r, out, self.at(V1_20_2))?,
            "optional_component" => {
                if io::boolean(r, out)? {
                    self.component(r, out)?;
                }
            }
            "item_stack" => self.items().stack(r, out)?,
            "rotations" | "vector3" => io::bytes(r, out, 12)?,
            "quaternion" => io::bytes(r, out, 16)?,
            "block_pos" => io::bytes(r, out, 8)?,
            "optional_block_pos" => {
                if io::boolean(r, out)? {
                    io::bytes(r, out, 8)?;
                }
            }
            "optional_uuid" | "optional_living_entity_reference" => {
                if io::boolean(r, out)? {
                    io::bytes(r, out, 16)?;
                }
            }
            "block_state" | "optional_block_state" => {
                write_varint(out, self.block_state(r.varint()?));
            }
            "particle" => return Ok(self.particle(r, out)? && same),
            "particles" => {
                let n = io::len(r, 1024, 1)?;
                let mut list = Vec::new();
                let mut kept = 0usize;
                for _ in 0..n {
                    if self.particle(r, &mut list)? {
                        kept = kept.saturating_add(1);
                    }
                }
                io::write_len(out, kept);
                out.extend_from_slice(&list);
            }
            "villager_data" => {
                let kind = r.varint()?;
                let profession = r.varint()?;
                write_varint(
                    out,
                    self.t.older("minecraft:villager_type", kind).unwrap_or(0),
                );
                write_varint(
                    out,
                    self.t
                        .older("minecraft:villager_profession", profession)
                        .unwrap_or(0),
                );
                io::varint(r, out)?;
            }
            "optional_global_pos" => {
                if io::boolean(r, out)? {
                    io::string(r, out)?;
                    io::bytes(r, out, 8)?;
                }
            }
            "resolvable_profile" => {
                let start = r.rest();
                skip_profile(r)?;
                let len = start.len().saturating_sub(r.remaining());
                out.extend_from_slice(start.get(..len).ok_or(Error::UnexpectedEnd)?);
            }
            variant if variant.ends_with("_variant") => {
                // A synchronised registry entry: `holder` (id + 1, 0 inline) for wolves
                // (1.21–1.21.4) and paintings (1.21 on), else the registry id.
                let registry = hybrid_data::registry::qualify(variant);
                let holder = |p: i32| match variant {
                    "painting_variant" => p >= V1_21,
                    "wolf_variant" => (V1_21..V1_21_5).contains(&p),
                    _ => false,
                };
                let raw = r.varint()?;
                let id = if holder(self.next()) {
                    if raw == 0 {
                        return Err(Error::Invalid("inline variant"));
                    }
                    raw.saturating_sub(1)
                } else {
                    raw
                };
                let Some(old) = self.regs.older(&registry, id) else {
                    return Ok(false);
                };
                write_varint(
                    out,
                    if holder(self.old()) {
                        old.saturating_add(1)
                    } else {
                        old
                    },
                );
            }
            _ => return Err(Error::Invalid("entity data serializer")),
        }
        Ok(same)
    }

    /// `ParticleTypes.STREAM_CODEC`: a type id and its options. `false` if the older version
    /// lacks the type (the options are consumed, nothing is written).
    pub(super) fn particle(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        let id = r.varint()?;
        let name = usize::try_from(id)
            .ok()
            .and_then(|i| self.t.new_particle_types.get(i))
            .copied()
            .ok_or(Error::Invalid("particle type"))?;
        let mut options = Vec::new();
        self.particle_options(name, r, &mut options)?;
        match self.t.older("minecraft:particle_type", id) {
            Some(old) => {
                write_varint(out, old);
                out.extend_from_slice(&options);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn particle_options(&self, name: &str, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        let (new, old) = (self.next(), self.old());
        // Options some particles gained in 1.21.9.
        let gained = |out: &mut Vec<u8>, r: &mut Reader<'_>, size: usize| -> Result<()> {
            if new >= V1_21_9 {
                let v = r.take(size)?;
                if old >= V1_21_9 {
                    out.extend_from_slice(v);
                }
            }
            Ok(())
        };
        match name.trim_start_matches("minecraft:") {
            "block" | "block_marker" | "falling_dust" | "dust_pillar" | "block_crumble" => {
                write_varint(out, self.block_state(r.varint()?));
            }
            "dust" => {
                self.dust_color(r, out)?;
                io::bytes(r, out, 4)?;
            }
            "dust_color_transition" => {
                self.dust_color(r, out)?;
                self.dust_color(r, out)?;
                io::bytes(r, out, 4)?;
            }
            // `entity_effect` got its colour in 1.20.5.
            "entity_effect" if new < V1_20_5 => {}
            "entity_effect" if old < V1_20_5 => r.skip(4)?,
            "entity_effect" | "tinted_leaves" => io::bytes(r, out, 4)?,
            "flash" => gained(out, r, 4)?,
            "effect" | "instant_effect" => gained(out, r, 8)?,
            "dragon_breath" => gained(out, r, 4)?,
            "sculk_charge" => io::bytes(r, out, 4)?,
            "shriek" => {
                io::varint(r, out)?;
            }
            "item" => self.items().particle_item(r, out)?,
            "vibration" => {
                // The position source type: a registry id from 1.20.5 on, its name before.
                let block = if new >= V1_20_5 {
                    let kind = r.varint()?;
                    if old >= V1_20_5 {
                        write_varint(out, kind);
                    } else {
                        write_str(
                            out,
                            if kind == 0 {
                                "minecraft:block"
                            } else {
                                "minecraft:entity"
                            },
                        );
                    }
                    kind == 0
                } else {
                    let kind = r.string(io::MAX_STRING)?;
                    write_str(out, kind);
                    kind == "minecraft:block"
                };
                if block {
                    io::bytes(r, out, 8)?;
                } else {
                    io::varint(r, out)?;
                    io::bytes(r, out, 4)?;
                }
                io::varint(r, out)?;
            }
            "trail" => {
                io::bytes(r, out, 24 + 4)?;
                // 1.21.4 added the duration.
                if new >= V1_21_4 {
                    let d = r.take(4)?;
                    if old >= V1_21_4 {
                        out.extend_from_slice(d);
                    }
                }
            }
            "geyser" | "geyser_plume" => io::bytes(r, out, 4)?,
            "geyser_base" | "geyser_poof" => io::bytes(r, out, 8)?,
            _ => {}
        }
        Ok(())
    }

    /// A dust colour: an RGB int from 1.21.2 on, three floats before.
    fn dust_color(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.at(V1_21_2) {
            let rgb = r.i32()?;
            for shift in [16, 8, 0] {
                let c = f32::from(u8::try_from((rgb >> shift) & 0xff).unwrap_or(0)) / 255.0;
                out.extend_from_slice(&c.to_be_bytes());
            }
            Ok(())
        } else if self.next() >= V1_21_2 {
            io::bytes(r, out, 4)
        } else {
            io::bytes(r, out, 12)
        }
    }

    /// `explode`: one format until 1.21.1 (blocks, knockback, two particles), a smaller one
    /// from 1.21.2 on, extended by radius, block count and particle list in 1.21.9.
    pub(super) fn explode(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        if self.next() < V1_21_2 {
            return self.old_explode(r, out);
        }
        let center = r.take(24)?;
        out.extend_from_slice(center);
        if self.next() >= V1_21_9 {
            let extra = r.take(8)?;
            if self.old() >= V1_21_9 {
                out.extend_from_slice(extra);
            }
        }
        let knockback = if io::boolean(r, &mut Vec::new())? {
            Some(r.take(24)?)
        } else {
            None
        };
        let mut particle = Vec::new();
        if !self.particle(r, &mut particle)? {
            return Ok(false);
        }
        let mut sound = Vec::new();
        common::sound(self.t, r, &mut sound)?;
        if self.old() >= V1_21_2 {
            match knockback {
                Some(k) => {
                    out.push(1);
                    out.extend_from_slice(k);
                }
                None => out.push(0),
            }
            out.extend_from_slice(&particle);
            out.extend_from_slice(&sound);
            out.extend_from_slice(r.take_rest());
            return Ok(true);
        }
        // Until 1.21.1: power, affected blocks, knockback (floats), block interaction, small and
        // large particle, sound. Power 4 (TNT) only selects the particle; blocks come as updates.
        out.extend_from_slice(&4.0f32.to_be_bytes());
        out.push(0);
        let mut k = [0.0f32; 3];
        if let Some(bytes) = knockback {
            let mut kr = Reader::new(bytes);
            for v in &mut k {
                #[allow(clippy::as_conversions, reason = "knockback is small")]
                {
                    *v = jcast::d2f(kr.f64()?);
                }
            }
        }
        for v in k {
            out.extend_from_slice(&v.to_be_bytes());
        }
        write_varint(out, 0);
        out.extend_from_slice(&particle);
        out.extend_from_slice(&particle);
        out.extend_from_slice(&sound);
        Ok(true)
    }

    /// `explode` between two versions before 1.21.2: center, power, blocks and knockback; from
    /// 1.20.3 on block interaction, two particles and the sound (a holder from 1.20.5 on).
    fn old_explode(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        io::bytes(r, out, 24 + 4)?;
        let n = io::len(r, 1 << 16, 3)?;
        io::write_len(out, n);
        io::bytes(r, out, n.saturating_mul(3))?;
        io::bytes(r, out, 12)?;
        if self.next() < V1_20_3 {
            out.extend_from_slice(r.take_rest());
            return Ok(true);
        }
        if self.old() < V1_20_3 {
            return Ok(true);
        }
        io::varint(r, out)?;
        for _ in 0..2 {
            if !self.particle(r, out)? {
                return Ok(false);
            }
        }
        if self.next() < V1_20_5 {
            out.extend_from_slice(r.take_rest());
        } else if self.old() < V1_20_5 {
            legacy::direct_sound(self.t, r, out)?;
        } else {
            common::sound(self.t, r, out)?;
        }
        Ok(true)
    }

    /// `level_particles` below 1.20.5, where the particle type comes first (and its options
    /// last): from 1.20.5 (long distance, position, …, type and options) or between two older
    /// versions.
    pub(super) fn legacy_particles(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<bool> {
        let mut particle = Vec::new();
        if self.next() >= V1_20_5 {
            let head = r.take(1 + 44)?;
            if !self.particle(r, &mut particle)? {
                return Ok(false);
            }
            let mut p = Reader::new(&particle);
            io::varint(&mut p, out)?;
            out.extend_from_slice(head);
            out.extend_from_slice(p.take_rest());
            return Ok(true);
        }
        let id = r.varint()?;
        let head = r.take(1 + 44)?;
        let name = usize::try_from(id)
            .ok()
            .and_then(|i| self.t.new_particle_types.get(i))
            .copied()
            .ok_or(Error::Invalid("particle type"))?;
        let Some(old) = self.t.older("minecraft:particle_type", id) else {
            return Ok(false);
        };
        write_varint(out, old);
        out.extend_from_slice(head);
        self.particle_options(name, r, out)?;
        Ok(true)
    }

    /// A text component: JSON for a client before 1.20.3, older click and hover events for one
    /// before 1.21.5.
    pub(super) fn component(&self, r: &mut Reader<'_>, out: &mut Vec<u8>) -> Result<()> {
        if self.json() {
            return legacy::component(r, out, true);
        }
        if self.next() < V1_20_3 {
            // JSON in both versions (the step to 1.20.3 converted it).
            let text = r.string(JSON_TEXT_MAX)?;
            write_str(out, text);
            return Ok(());
        }
        io::component(r, out, self.at(V1_21_5))
    }
}
