//! What the generated game-system scenarios share: a client player that sends the packets of
//! a real client ([`Script`]), the scenario around it ([`scenario`]) and the Vanilla data pack
//! the generators read ([`Pack`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hybrid_protocol::Packet;
use hybrid_protocol::packets::play::serverbound::{
    ContainerButtonClick, ContainerClick, ContainerClose, ContainerInput, Hand, HashedStack,
    UseItemOn,
};
use hybrid_protocol::types::BlockPos as WirePos;
use serde_json::{Value, json};

use crate::scenario::to_hex;

/// Name of the client player of the generated scenarios.
pub(super) const PLAYER: &str = "alex";

/// Where blocks the player works with stand: next to the player at (2.5, -60, 2.5).
pub(super) const STATION: [i32; 3] = [4, -60, 2];

/// The actions of a client player, tick by tick.
pub(super) struct Script {
    pub(super) actions: Vec<Value>,
    pub(super) tick: u32,
    sequence: i32,
    /// The container id the server gives the next opened menu (`ServerPlayer.containerCounter`
    /// counts 1..=100).
    next_container: i32,
}

impl Script {
    /// A script whose first action is at tick 1.
    pub(super) fn new() -> Self {
        Script {
            actions: Vec::new(),
            tick: 1,
            sequence: 0,
            next_container: 1,
        }
    }

    /// The next actions come `ticks` later.
    pub(super) fn wait(&mut self, ticks: u32) {
        self.tick += ticks;
    }

    /// A command run as the server.
    pub(super) fn command(&mut self, command: impl Into<String>) {
        self.actions
            .push(json!({"tick": self.tick, "op": "command", "command": command.into()}));
    }

    /// `item replace entity <player> container.<slot> with <item> <count>`.
    pub(super) fn give(&mut self, slot: usize, item: &str, count: u32) {
        self.command(format!(
            "item replace entity {PLAYER} container.{slot} with {item} {count}"
        ));
    }

    pub(super) fn packet<P: Packet + std::fmt::Debug>(&mut self, p: &P, target: Option<&str>) {
        let mut body = Vec::new();
        p.encode(&mut body);
        let mut op = json!({
            "tick": self.tick,
            "op": "packet",
            "entity": PLAYER,
            "packet": P::NAME,
            "data": to_hex(&body),
            "what": format!("{p:?}"),
        });
        if let Some(t) = target {
            op["target"] = json!(t);
        }
        self.actions.push(op);
    }

    /// Uses the top face of the block at `pos` with the main hand: opens its menu. The id the
    /// menu gets.
    pub(super) fn open(&mut self, pos: [i32; 3]) -> i32 {
        self.use_on(pos);
        self.opened()
    }

    /// The id of a menu the last action opened.
    pub(super) fn opened(&mut self) -> i32 {
        let id = self.next_container;
        self.next_container = id % 100 + 1;
        id
    }

    /// The sequence number of the next block action (`use_item_on`, `use_item`, digging).
    pub(super) fn next_sequence(&mut self) -> i32 {
        self.sequence += 1;
        self.sequence
    }

    /// `use_item_on` the top face of the block at `pos`, at its centre.
    pub(super) fn use_on(&mut self, pos: [i32; 3]) {
        let sequence = self.next_sequence();
        let [x, y, z] = pos;
        self.packet(
            &UseItemOn {
                hand: Hand::MainHand,
                pos: WirePos { x, y, z },
                face: 1,
                cursor_x: 0.5,
                cursor_y: 1.0,
                cursor_z: 0.5,
                inside: false,
                world_border_hit: false,
                sequence,
            },
            None,
        );
    }

    /// A container click; the client predicts nothing (the server sends what changed).
    pub(super) fn click(&mut self, container: i32, slot: i16, button: i8, input: ContainerInput) {
        self.packet(
            &ContainerClick {
                container_id: container,
                state_id: 0,
                slot,
                button,
                input,
                changed: Vec::new(),
                carried: HashedStack { item: None },
            },
            None,
        );
    }

    /// Picks up the whole stack of `from`, puts one item into `to` and the rest back.
    pub(super) fn place_one(&mut self, container: i32, from: i16, to: i16) {
        self.click(container, from, 0, ContainerInput::Pickup);
        self.click(container, to, 1, ContainerInput::Pickup);
        self.click(container, from, 0, ContainerInput::Pickup);
    }

    pub(super) fn button(&mut self, container: i32, button: i32) {
        self.packet(
            &ContainerButtonClick {
                container_id: container,
                button_id: button,
            },
            None,
        );
    }

    pub(super) fn close(&mut self, container: i32) {
        self.packet(
            &ContainerClose {
                container_id: container,
            },
            None,
        );
    }
}

/// A scenario of the client player at (2.5, -60, 2.5) in survival mode running `script`, with
/// the players' inventories, advancements, statistics, the region's block entities and the
/// commands' feedback in every frame; `ticks` after the script's last tick.
pub(super) fn scenario(description: &str, script: &Script, ticks: u32) -> Value {
    json!({
        "description": description,
        "tier": "bulk",
        "dimensions": true,
        "player_state": true,
        "progress_state": true,
        "block_entities": true,
        "feedback": true,
        "rules": {"spawn_monsters": "false"},
        "region": [[-16, -61, -16], [31, -57, 31]],
        "ticks": script.tick + ticks,
        "entities": [{"name": PLAYER, "type": "minecraft:player", "client": true,
            "pos": [2.5, -60.0, 2.5], "rot": [0, 30]}],
        "actions": script.actions,
    })
}

/// `minecraft:oak_log` → `oak_log`, `minecraft:chests/village/x` → `chests_village_x`: a
/// scenario name part.
pub(super) fn name_part(id: &str) -> String {
    id.split_once(':')
        .map_or(id, |(_, p)| p)
        .replace(['/', '.'], "_")
}

/// The Vanilla data pack (extracted from the pinned server jar like the scenario worlds do):
/// its JSON files and item tags.
pub(super) struct Pack {
    root: PathBuf,
    item_tags: BTreeMap<String, Vec<String>>,
}

impl Pack {
    /// The pack in `$HYBRID_CACHE` (default `<workspace>/target/vanilla-cache`), fetched on
    /// first use.
    pub(super) fn vanilla() -> Result<Pack, String> {
        let root = crate::game_world::vanilla_pack()?;
        let mut pack = Pack {
            root,
            item_tags: BTreeMap::new(),
        };
        for (id, json) in pack.files("tags/item")? {
            let values = json["values"]
                .as_array()
                .map(|v| {
                    v.iter()
                        .filter_map(|e| e.as_str().or_else(|| e["id"].as_str()))
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            pack.item_tags.insert(id, values);
        }
        Ok(pack)
    }

    /// The JSON files of `data/minecraft/<dir>/` (recursive) by id (`minecraft:<path>`), sorted.
    pub(super) fn files(&self, dir: &str) -> Result<BTreeMap<String, Value>, String> {
        let base = self.root.join("data/minecraft").join(dir);
        let mut out = BTreeMap::new();
        walk(&base, &base, &mut out)?;
        if out.is_empty() {
            return Err(format!("{}: no JSON files", base.display()));
        }
        Ok(out)
    }

    /// The items of an item tag (`#minecraft:logs` or `minecraft:logs`), nested tags expanded,
    /// in tag order.
    pub(super) fn tag_items(&self, tag: &str) -> Vec<String> {
        let mut out = Vec::new();
        self.expand(tag.trim_start_matches('#'), &mut out, 0);
        out
    }

    fn expand(&self, tag: &str, out: &mut Vec<String>, depth: u32) {
        let Some(values) = self.item_tags.get(tag) else {
            return;
        };
        for v in values {
            match v.strip_prefix('#') {
                Some(inner) if depth < 16 => self.expand(inner, out, depth + 1),
                Some(_) => {}
                None if !out.contains(v) => out.push(v.clone()),
                None => {}
            }
        }
    }

    /// The entity types of an entity type tag (`minecraft:can_equip_saddle`), as listed.
    pub(super) fn entity_tag(&self, tag: &str) -> Result<Vec<String>, String> {
        let file = self
            .root
            .join("data/minecraft/tags/entity_type")
            .join(format!("{}.json", tag.trim_start_matches("minecraft:")));
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let json: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        json["values"]
            .as_array()
            .ok_or_else(|| format!("{}: no values", file.display()))?
            .iter()
            .map(|v| {
                v.as_str()
                    .filter(|s| !s.starts_with('#'))
                    .map(str::to_owned)
                    .ok_or_else(|| format!("{}: unexpected value {v}", file.display()))
            })
            .collect()
    }

    /// The first item an ingredient (`minecraft:x`, `#tag` or a list of them) accepts.
    pub(super) fn first_item(&self, ingredient: &Value) -> Option<String> {
        match ingredient {
            Value::String(s) if s.starts_with('#') => self.tag_items(s).into_iter().next(),
            Value::String(s) => Some(s.clone()),
            Value::Array(list) => list.iter().find_map(|i| self.first_item(i)),
            _ => None,
        }
    }
}

fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Value>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            walk(base, &path, out)?;
        } else if path.extension().is_some_and(|e| e == "json") {
            let rel = path
                .strip_prefix(base)
                .map_err(|e| e.to_string())?
                .with_extension("");
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let json =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            let id = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            out.insert(format!("minecraft:{id}"), json);
        }
    }
    Ok(())
}

/// The largest stack of `item` (64 for unknown items).
pub(super) fn max_stack(item: &str) -> u32 {
    hybrid_data::item::ItemId::by_name(item).map_or(64, |i| u32::from(i.info().max_stack_size))
}
