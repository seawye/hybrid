//! Advancements of the data packs (`Advancement`, `ServerAdvancementManager`,
//! `AdvancementTree`, `TreeNodePosition`): definitions parsed once, the tree with the positions
//! of the advancement screen, and the network form encoded once at load. A player's progress
//! is [`PlayerAdvancements`].

// SEC-07: data pack files and the progress files are input.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions
)]

pub(crate) mod award;
use hybrid_data::names;
pub use hybrid_gamedata::advancements::predicate;
mod listeners;
mod progress;
pub(crate) mod tracking;
pub(crate) mod trigger;
#[cfg(test)]
mod vanilla_tests;
pub(crate) mod view;

pub use tracking::tick as tracking_tick;
pub use trigger::{Event, Snapshot, TriggerContext, TriggerKind, WithProgress};
pub use view::{
    RemoteAward, RemoteKill, award_remote_kill, fire, killed_by_remote, listens, looked_at,
    resolve_combat, snapshot, snapshot_with, snapshots, take_remote_kills,
};

use std::collections::BTreeMap;

use hybrid_protocol::packets::play::clientbound::{AdvancementDisplay, AdvancementEntry};
use hybrid_protocol::text::{Color, Component, HoverEvent, NamedColor};
use hybrid_protocol::types::Identifier;
pub use progress::{
    AwardEvents, AwardWorld, Completed, DoneFn, DoneGate, Grant, GrantFn, GrantGate,
    PlayerAdvancements, SlotChange, fire_slot_changes,
};
use serde_json::Value;

use hybrid_data::registry::qualify;
use predicate::{Res, object, string};
use trigger::Conditions;

pub use crate::state::advancements::{
    Advancement, Advancements, Criterion, Display, Frame, Rewards,
};

impl Frame {
    /// The serialized name.
    pub fn name(self) -> &'static str {
        match self {
            Frame::Task => "task",
            Frame::Challenge => "challenge",
            Frame::Goal => "goal",
        }
    }

    fn id(self) -> i32 {
        match self {
            Frame::Task => 0,
            Frame::Challenge => 1,
            Frame::Goal => 2,
        }
    }

    /// `getChatColor`.
    pub fn color(self) -> Color {
        Color::Named(match self {
            Frame::Challenge => NamedColor::DarkPurple,
            _ => NamedColor::Green,
        })
    }
}

impl Advancement {
    /// `Advancement.name`: the decorated title, or the id. Built when asked for (messages and
    /// announcements), not kept for each of the advancements.
    pub fn name(&self) -> Component {
        self.display
            .as_ref()
            .map_or_else(|| Component::text(&self.id), |d| decorate_name(d))
    }

    /// A criterion's index by name.
    pub fn criterion(&self, name: &str) -> Option<u16> {
        self.criteria
            .iter()
            .position(|c| c.name == name)
            .and_then(|i| u16::try_from(i).ok())
    }

    /// `isRoot`.
    pub fn is_root(&self) -> bool {
        self.parent_id.is_none()
    }

    /// `ClientboundUpdateAdvancementsPacket.PositionedAdvancement`.
    pub fn entry(&self) -> AdvancementEntry {
        let id = |s: &str| Identifier::new(s).unwrap_or_else(|_| Identifier::vanilla("empty"));
        AdvancementEntry {
            id: id(&self.id),
            parent: self.parent_id.as_deref().map(id),
            display: self.display.as_ref().map(|d| AdvancementDisplay {
                title: d.title.clone(),
                description: d.description.clone(),
                icon_item: i32::from(d.icon.0),
                icon_count: d.icon.1,
                frame: d.frame.id(),
                background: d.background.as_deref().map(id),
                show_toast: d.show_toast,
                hidden: d.hidden,
            }),
            requirements: self
                .requirements
                .iter()
                .map(|list| {
                    list.iter()
                        .filter_map(|&c| self.criteria.get(usize::from(c)))
                        .map(|c| c.name.clone())
                        .collect()
                })
                .collect(),
            sends_telemetry_event: self.sends_telemetry_event,
            x: self.x,
            y: self.y,
        }
    }
}

/// `DisplayInfo.CODEC`.
fn parse_display(v: &Value) -> Res<Display> {
    let o = object(v)?;
    let icon = object(o.get("icon").ok_or("display without icon")?)?;
    let item_name = string(icon.get("id").ok_or("icon without id")?)?;
    let item = hybrid_data::registry::ITEM
        .id(item_name)
        .ok_or_else(|| format!("unknown item {item_name}"))?;
    let count = icon
        .get("count")
        .map_or(Some(1), |c| c.as_i64().and_then(|c| i32::try_from(c).ok()))
        .ok_or("bad icon count")?;
    let component = |key: &str| -> Res<Component> {
        Component::try_from_json(o.get(key).ok_or_else(|| format!("display without {key}"))?)
            .map_err(|e| format!("{key}: {e}"))
    };
    let flag = |key: &str, default: bool| -> Res<bool> {
        o.get(key)
            .map_or(Some(default), Value::as_bool)
            .ok_or_else(|| format!("{key} is not a boolean"))
    };
    let frame = match o.get("frame").map(string).transpose()? {
        None | Some("task") => Frame::Task,
        Some("challenge") => Frame::Challenge,
        Some("goal") => Frame::Goal,
        Some(other) => return Err(format!("unknown frame {other}")),
    };
    Ok(Display {
        title: component("title")?,
        description: component("description")?,
        icon: (item, count),
        background: o
            .get("background")
            .map(string)
            .transpose()?
            .map(|s| qualify(s).into_owned()),
        frame,
        show_toast: flag("show_toast", true)?,
        announce_to_chat: flag("announce_to_chat", true)?,
        hidden: flag("hidden", false)?,
    })
}

/// `AdvancementRewards.CODEC`.
fn parse_rewards(v: Option<&Value>) -> Res<Rewards> {
    let Some(v) = v else {
        return Ok(Rewards::default());
    };
    let o = object(v)?;
    let ids = |key: &str| -> Res<Vec<String>> {
        match o.get(key) {
            None => Ok(Vec::new()),
            Some(Value::String(s)) => Ok(vec![qualify(s).into_owned()]),
            Some(Value::Array(list)) => list
                .iter()
                .map(|e| string(e).map(|s| qualify(s).into_owned()))
                .collect(),
            Some(other) => Err(format!("{key}: not a list {other}")),
        }
    };
    Ok(Rewards {
        experience: o
            .get("experience")
            .map_or(Some(0), |e| e.as_i64().and_then(|e| i32::try_from(e).ok()))
            .ok_or("bad experience")?,
        loot: ids("loot")?,
        recipes: ids("recipes")?,
        function: o
            .get("function")
            .map(string)
            .transpose()?
            .map(|s| qualify(s).into_owned()),
    })
}

/// `Advancement.decorateName`: `[title]` in the frame's colour with the title and the
/// description on hover.
fn decorate_name(d: &Display) -> Component {
    let color = d.frame.color();
    let mut tooltip = d.title.clone();
    if tooltip.style.color.is_none() {
        tooltip.style.color = Some(color);
    }
    let tooltip = tooltip
        .append(Component::text("\n"))
        .append(d.description.clone());
    let title = d.title.clone().hover(HoverEvent::ShowText(tooltip));
    Component::translatable("chat.square_brackets", vec![title]).color(color)
}

/// `Advancement.CODEC` with its validation.
fn parse(id: &str, text: &str) -> Res<Advancement> {
    let root: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let o = object(&root)?;
    let parent_id = o
        .get("parent")
        .map(string)
        .transpose()?
        .map(|s| qualify(s).into_owned());
    let display = o
        .get("display")
        .map(parse_display)
        .transpose()?
        .map(Box::new);
    let criteria_json = object(o.get("criteria").ok_or("missing criteria")?)?;
    if criteria_json.is_empty() {
        return Err("Advancement criteria cannot be empty".into());
    }
    let mut criteria = Vec::with_capacity(criteria_json.len());
    for (name, c) in criteria_json {
        let c = object(c)?;
        let trigger_name = string(c.get("trigger").ok_or("criterion without trigger")?)?;
        let trigger = TriggerKind::by_name(trigger_name)
            .ok_or_else(|| format!("unknown trigger {trigger_name}"))?;
        let conditions = Conditions::parse(trigger, c.get("conditions"))
            .map_err(|e| format!("criterion {name}: {e}"))?;
        criteria.push(Criterion {
            name: name.clone(),
            trigger,
            conditions,
        });
    }
    let index = |name: &str| -> Res<u16> {
        criteria
            .iter()
            .position(|c| c.name == name)
            .and_then(|i| u16::try_from(i).ok())
            .ok_or_else(|| format!("requirements name unknown criterion {name}"))
    };
    let requirements = match o.get("requirements") {
        None => (0..criteria.len())
            .filter_map(|i| u16::try_from(i).ok())
            .map(|i| vec![i])
            .collect(),
        Some(Value::Array(lists)) => {
            let mut out = Vec::with_capacity(lists.len());
            for list in lists {
                let names = list.as_array().ok_or("requirements are not lists")?;
                out.push(
                    names
                        .iter()
                        .map(|n| string(n).and_then(index))
                        .collect::<Res<Vec<u16>>>()?,
                );
            }
            out
        }
        Some(other) => return Err(format!("bad requirements {other}")),
    };
    let referenced: std::collections::BTreeSet<u16> =
        requirements.iter().flatten().copied().collect();
    if referenced.len() != criteria.len() {
        return Err(
            "Advancement completion requirements did not exactly match specified criteria".into(),
        );
    }
    let has_background = display.as_ref().is_some_and(|d| d.background.is_some());
    if parent_id.is_none() && display.is_some() && !has_background {
        return Err("Visible advancement roots must have background".into());
    }
    if parent_id.is_some() && has_background {
        return Err("Only advancement roots can have background".into());
    }
    Ok(Advancement {
        id: id.to_owned(),
        parent: None,
        display,
        rewards: parse_rewards(o.get("rewards"))?,
        criteria,
        requirements,
        sends_telemetry_event: o
            .get("sends_telemetry_event")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        in_tree: false,
        children: Vec::new(),
        parent_id,
        x: 0.0,
        y: 0.0,
    })
}

/// Most parents an advancement has: the layout walks the tree recursively, and a longer chain
/// would exhaust the stack.
const MAX_DEPTH: usize = 1000;

impl Advancements {
    /// Parses the advancement files (id → JSON) in id order, builds the tree and lays out the
    /// tabs. Invalid files are left out and listed in [`Advancements::errors`].
    pub fn load(files: &BTreeMap<String, String>) -> Advancements {
        let mut set = Advancements {
            list: Vec::with_capacity(files.len()),
            ..Advancements::default()
        };
        for (id, text) in files {
            match parse(id, text) {
                Ok(a) => {
                    let index = u32::try_from(set.list.len()).unwrap_or(u32::MAX);
                    set.by_id.insert(id.clone(), index);
                    set.list.push(a);
                }
                Err(e) => set
                    .errors
                    .push(hybrid_gamedata::registry_errors::ElementError::new(
                        names::registry::ADVANCEMENT,
                        id,
                        e,
                    )),
            }
        }
        set.list.shrink_to_fit();
        set.build_tree();
        set.reposition();
        log::debug!("Loaded {} advancements", set.tree_order.len());
        set
    }

    /// The files [`Advancements::load`] could not parse, with the reason.
    pub fn errors(&self) -> &[hybrid_gamedata::registry_errors::ElementError] {
        &self.errors
    }

    /// This set with the advancement `id` parsed from `text` (replacing one of that id), the
    /// tree built and laid out again (`Bukkit.getUnsafe().loadAdvancement`).
    pub fn with_added(&self, id: &str, text: &str) -> Result<Advancements, String> {
        let added = parse(id, text)?;
        let mut list: Vec<Advancement> = self.list.iter().filter(|a| a.id != id).cloned().collect();
        list.push(added);
        Ok(Self::rebuilt(list))
    }

    /// This set without the advancement `id` (its children leave the tree with it); `None`
    /// when there is none of that id.
    pub fn without(&self, id: &str) -> Option<Advancements> {
        self.index(id)?;
        Some(Self::rebuilt(
            self.list.iter().filter(|a| a.id != id).cloned().collect(),
        ))
    }

    /// The set of `list` (any order) as [`Advancements::load`] builds it from parsed files.
    fn rebuilt(mut list: Vec<Advancement>) -> Advancements {
        list.sort_by(|a, b| a.id.cmp(&b.id));
        let mut set = Advancements {
            list: Vec::with_capacity(list.len()),
            ..Advancements::default()
        };
        for mut a in list {
            a.parent = None;
            a.in_tree = false;
            a.children.clear();
            a.x = 0.0;
            a.y = 0.0;
            let index = u32::try_from(set.list.len()).unwrap_or(u32::MAX);
            set.by_id.insert(a.id.clone(), index);
            set.list.push(a);
        }
        set.build_tree();
        set.reposition();
        set
    }

    /// `AdvancementTree.addAll`: passes over the advancements until no more fit. One deeper than
    /// [`MAX_DEPTH`] does not fit either.
    fn build_tree(&mut self) {
        let mut pending: Vec<u32> = (0..self.list.len())
            .filter_map(|i| u32::try_from(i).ok())
            .collect();
        while !pending.is_empty() {
            let before = pending.len();
            let mut left = Vec::new();
            for i in pending {
                let parent = match self.get(i).and_then(|a| a.parent_id.clone()) {
                    None => None,
                    Some(p) => match self.by_id.get(&p).copied() {
                        Some(pi)
                            if self.get(pi).is_some_and(|a| a.in_tree)
                                && self.parents(pi).len() < MAX_DEPTH =>
                        {
                            Some(pi)
                        }
                        _ => {
                            left.push(i);
                            continue;
                        }
                    },
                };
                if let Some(pi) = parent
                    && let Some(p) = self.get_mut(pi)
                {
                    p.children.push(i);
                }
                if let Some(a) = self.get_mut(i) {
                    a.parent = parent;
                    a.in_tree = true;
                }
                self.tree_order.push(i);
            }
            if left.len() == before {
                let ids: Vec<&str> = left
                    .iter()
                    .filter_map(|&i| self.get(i).map(|a| a.id.as_str()))
                    .collect();
                log::error!("Couldn't load advancements: {ids:?}");
                break;
            }
            pending = left;
        }
    }

    /// `repositionNodes`: lays out every visible root's tab.
    fn reposition(&mut self) {
        let roots: Vec<u32> = self
            .tree_order
            .iter()
            .copied()
            .filter(|&i| {
                self.get(i)
                    .is_some_and(|a| a.parent.is_none() && a.display.is_some())
            })
            .collect();
        for root in roots {
            for (i, x, y) in layout::run(self, root) {
                if let Some(a) = self.get_mut(i) {
                    a.x = x;
                    a.y = y;
                }
            }
        }
    }

    /// The number of advancements.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether there are none.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// An advancement.
    pub fn get(&self, index: u32) -> Option<&Advancement> {
        self.list.get(usize::try_from(index).ok()?)
    }

    fn get_mut(&mut self, index: u32) -> Option<&mut Advancement> {
        self.list.get_mut(usize::try_from(index).ok()?)
    }

    /// An advancement's index by id.
    pub fn index(&self, id: &str) -> Option<u32> {
        self.by_id.get(id).copied()
    }

    /// All advancements in id order (`getAllAdvancements`).
    pub fn iter(&self) -> impl Iterator<Item = (u32, &Advancement)> {
        (0u32..).zip(self.list.iter())
    }

    /// The root of an advancement's tree (`AdvancementNode.root`).
    pub fn root(&self, mut index: u32) -> u32 {
        while let Some(parent) = self.get(index).and_then(|a| a.parent) {
            index = parent;
        }
        index
    }

    /// The parents (nearest first), for `/advancement ... until|through`.
    pub fn parents(&self, index: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut at = index;
        while let Some(parent) = self.get(at).and_then(|a| a.parent) {
            out.push(parent);
            at = parent;
        }
        out
    }

    /// All descendants in depth-first order (`AdvancementCommands.addChildren`).
    pub fn descendants(&self, index: u32, out: &mut Vec<u32>) {
        if let Some(a) = self.get(index) {
            for &child in &a.children {
                out.push(child);
                self.descendants(child, out);
            }
        }
    }
}

/// `TreeNodePosition`: the Reingold-Tilford layout of one tab, invisible nodes skipped.
mod layout {
    use super::Advancements;

    struct Node {
        adv: u32,
        parent: Option<usize>,
        previous: Option<usize>,
        child_index: i32,
        children: Vec<usize>,
        ancestor: usize,
        thread: Option<usize>,
        x: i32,
        y: f32,
        modifier: f32,
        change: f32,
        shift: f32,
    }

    struct Tree<'a> {
        set: &'a Advancements,
        nodes: Vec<Node>,
    }

    fn visible(set: &Advancements, adv: u32) -> bool {
        set.get(adv).is_some_and(|a| a.display.is_some())
    }

    impl Tree<'_> {
        fn node(&self, i: usize) -> Option<&Node> {
            self.nodes.get(i)
        }

        fn n(&mut self, i: usize) -> &mut Node {
            #[allow(clippy::indexing_slicing, reason = "indices come from `nodes` itself")]
            &mut self.nodes[i]
        }

        fn y(&self, i: usize) -> f32 {
            self.node(i).map_or(0.0, |n| n.y)
        }

        fn modifier(&self, i: usize) -> f32 {
            self.node(i).map_or(0.0, |n| n.modifier)
        }

        /// The constructor: the node and its visible descendants.
        fn create(
            &mut self,
            adv: u32,
            parent: Option<usize>,
            previous: Option<usize>,
            child_index: i32,
            depth: i32,
        ) -> usize {
            let me = self.nodes.len();
            self.nodes.push(Node {
                adv,
                parent,
                previous,
                child_index,
                children: Vec::new(),
                ancestor: me,
                thread: None,
                x: depth,
                y: -1.0,
                modifier: 0.0,
                change: 0.0,
                shift: 0.0,
            });
            let mut last = None;
            let children = self
                .set
                .get(adv)
                .map(|a| a.children.clone())
                .unwrap_or_default();
            for child in children {
                last = self.add_child(me, child, last);
            }
            me
        }

        /// `addChild`: visible children become nodes, invisible ones pass their children on.
        fn add_child(&mut self, me: usize, adv: u32, previous: Option<usize>) -> Option<usize> {
            if visible(self.set, adv) {
                let index = i32::try_from(self.n(me).children.len())
                    .unwrap_or(i32::MAX)
                    .saturating_add(1);
                let depth = self.n(me).x.saturating_add(1);
                let child = self.create(adv, Some(me), previous, index, depth);
                self.n(me).children.push(child);
                Some(child)
            } else {
                let mut previous = previous;
                let children = self
                    .set
                    .get(adv)
                    .map(|a| a.children.clone())
                    .unwrap_or_default();
                for grandchild in children {
                    previous = self.add_child(me, grandchild, previous);
                }
                previous
            }
        }

        fn first_walk(&mut self, me: usize) {
            let children = self.n(me).children.clone();
            let previous = self.n(me).previous;
            if children.is_empty() {
                let y = previous.map_or(0.0, |p| self.y(p) + 1.0);
                self.n(me).y = y;
                return;
            }
            let mut default_ancestor: Option<usize> = None;
            for &child in &children {
                self.first_walk(child);
                let d = default_ancestor.unwrap_or(child);
                default_ancestor = Some(self.apportion(child, d));
            }
            self.execute_shifts(me);
            let first = children.first().map_or(0.0, |&c| self.y(c));
            let last = children.last().map_or(0.0, |&c| self.y(c));
            let midpoint = (first + last) / 2.0;
            match previous {
                Some(p) => {
                    let y = self.y(p) + 1.0;
                    let n = self.n(me);
                    n.y = y;
                    n.modifier = y - midpoint;
                }
                None => self.n(me).y = midpoint,
            }
        }

        fn second_walk(&mut self, me: usize, mod_sum: f32, depth: i32, mut min: f32) -> f32 {
            let n = self.n(me);
            n.y += mod_sum;
            n.x = depth;
            if n.y < min {
                min = n.y;
            }
            let modifier = n.modifier;
            for child in self.n(me).children.clone() {
                min = self.second_walk(child, mod_sum + modifier, depth.saturating_add(1), min);
            }
            min
        }

        fn third_walk(&mut self, me: usize, offset: f32) {
            self.n(me).y += offset;
            for child in self.n(me).children.clone() {
                self.third_walk(child, offset);
            }
        }

        fn execute_shifts(&mut self, me: usize) {
            let mut shift = 0.0;
            let mut change = 0.0;
            for child in self.n(me).children.clone().into_iter().rev() {
                let c = self.n(child);
                c.y += shift;
                c.modifier += shift;
                change += c.change;
                shift += c.shift + change;
            }
        }

        fn previous_or_thread(&self, me: usize) -> Option<usize> {
            let n = self.node(me)?;
            n.thread.or_else(|| n.children.first().copied())
        }

        fn next_or_thread(&self, me: usize) -> Option<usize> {
            let n = self.node(me)?;
            n.thread.or_else(|| n.children.last().copied())
        }

        fn apportion(&mut self, me: usize, default_ancestor: usize) -> usize {
            let Some(previous) = self.n(me).previous else {
                return default_ancestor;
            };
            let Some(first) = self
                .n(me)
                .parent
                .and_then(|p| self.node(p))
                .and_then(|p| p.children.first().copied())
            else {
                return default_ancestor;
            };
            let (mut vir, mut vor, mut vil, mut vol) = (me, me, previous, first);
            let mut sir = self.modifier(me);
            let mut sor = sir;
            let mut sil = self.modifier(vil);
            let mut sol = self.modifier(vol);
            while let (Some(nil), Some(nir)) =
                (self.next_or_thread(vil), self.previous_or_thread(vir))
            {
                vil = nil;
                vir = nir;
                vol = self.previous_or_thread(vol).unwrap_or(vol);
                vor = self.next_or_thread(vor).unwrap_or(vor);
                self.n(vor).ancestor = me;
                let shift = self.y(vil) + sil - (self.y(vir) + sir) + 1.0;
                if shift > 0.0 {
                    let left = self.ancestor_of(vil, me, default_ancestor);
                    self.move_subtree(left, me, shift);
                    sir += shift;
                    sor += shift;
                }
                sil += self.modifier(vil);
                sir += self.modifier(vir);
                sol += self.modifier(vol);
                sor += self.modifier(vor);
            }
            if let Some(next) = self.next_or_thread(vil)
                && self.next_or_thread(vor).is_none()
            {
                let n = self.n(vor);
                n.thread = Some(next);
                n.modifier += sil - sor;
                return default_ancestor;
            }
            if let Some(prev) = self.previous_or_thread(vir)
                && self.previous_or_thread(vol).is_none()
            {
                let n = self.n(vol);
                n.thread = Some(prev);
                n.modifier += sir - sol;
            }
            me
        }

        /// `getAncestor`.
        fn ancestor_of(&self, me: usize, other: usize, default: usize) -> usize {
            let Some(ancestor) = self.node(me).map(|n| n.ancestor) else {
                return default;
            };
            let siblings = self
                .node(other)
                .and_then(|o| o.parent)
                .and_then(|p| self.node(p))
                .is_some_and(|p| p.children.contains(&ancestor));
            if siblings { ancestor } else { default }
        }

        /// `moveSubtree`.
        #[allow(
            clippy::cast_precision_loss,
            clippy::as_conversions,
            reason = "Java's primitive cast"
        )]
        fn move_subtree(&mut self, left: usize, right: usize, shift: f32) {
            let subtrees = self
                .n(right)
                .child_index
                .saturating_sub(self.n(left).child_index) as f32;
            if subtrees != 0.0 {
                self.n(right).change -= shift / subtrees;
                self.n(left).change += shift / subtrees;
            }
            let r = self.n(right);
            r.shift += shift;
            r.y += shift;
            r.modifier += shift;
        }
    }

    /// `TreeNodePosition.run` for a visible root: (advancement, x, y) of its visible nodes.
    #[allow(
        clippy::cast_precision_loss,
        clippy::as_conversions,
        reason = "Java's primitive cast"
    )]
    pub(super) fn run(set: &Advancements, root: u32) -> Vec<(u32, f32, f32)> {
        let mut tree = Tree {
            set,
            nodes: Vec::new(),
        };
        let top = tree.create(root, None, None, 1, 0);
        tree.first_walk(top);
        let start = tree.y(top);
        let min = tree.second_walk(top, 0.0, 0, start);
        if min < 0.0 {
            tree.third_walk(top, -min);
        }
        tree.nodes
            .iter()
            .map(|n| (n.adv, n.x as f32, n.y))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adv(parent: Option<&str>, background: bool) -> String {
        let parent = parent.map_or(String::new(), |p| format!("\"parent\": \"{p}\","));
        let bg = if background {
            "\"background\": \"minecraft:b\","
        } else {
            ""
        };
        format!(
            "{{{parent} \"criteria\": {{\"a\": {{\"trigger\": \"minecraft:impossible\"}}}},
              \"display\": {{{bg} \"icon\": {{\"id\": \"minecraft:stone\"}},
              \"title\": \"t\", \"description\": \"d\"}}}}"
        )
    }

    /// Every advancement of the Vanilla data pack loads; picking up a crafting table completes
    /// `story/root` through `inventory_changed`.
    #[test]
    fn vanilla_advancements() {
        impl World for Nowhere {
            fn dimension(&self) -> &'static str {
                "minecraft:overworld"
            }
            fn block(&self, _: hybrid_base::BlockPos) -> Option<hybrid_data::block::BlockState> {
                None
            }
            fn biome(&self, _: hybrid_base::BlockPos) -> Option<String> {
                None
            }
            fn in_tag(&self, _: &str, _: &str, _: &str) -> bool {
                false
            }
        }
        struct Nowhere;
        use crate::advancements::trigger::{TriggerContext, TriggerKind};
        use crate::inventory::PlayerInventory;
        use crate::item::ItemStack;
        use hybrid_gamedata::advancements::predicate::{EntityView, World};

        let game_data: Option<&hybrid_gamedata::GameData> = None;
        let cache = std::env::var_os("HYBRID_CACHE").map_or_else(
            || {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../target/vanilla-cache")
            },
            std::path::PathBuf::from,
        );
        let jar = std::env::var_os("HYBRID_SERVER_JAR").map(std::path::PathBuf::from);
        let pack = hybrid_datapack::vanilla::ensure_vanilla_pack(&cache, jar.as_deref())
            .expect("Vanilla data pack (set HYBRID_SERVER_JAR for an offline copy)");
        let dir = pack.join("data/minecraft/advancement");
        let mut paths = BTreeMap::new();
        crate::loot::collect_json(&dir, "minecraft:", &mut paths);
        let files: BTreeMap<String, String> = paths
            .into_iter()
            .map(|(id, path)| (id, hybrid_platform::fs::read_to_string(path).unwrap()))
            .collect();
        let set = std::sync::Arc::new(Advancements::load(&files));
        let missing: Vec<&String> = files.keys().filter(|id| set.index(id).is_none()).collect();
        assert!(missing.is_empty(), "not loaded: {missing:?}");
        assert_eq!(set.tree_order.len(), files.len());
        let root = set.index("minecraft:story/root").unwrap();
        let mine = set.index("minecraft:story/mine_stone").unwrap();
        assert_eq!(set.get(mine).unwrap().parent, Some(root));
        assert_eq!(set.get(root).unwrap().entry().x, 0.0);
        assert_eq!(set.get(mine).unwrap().entry().x, 1.0);

        let mut progress = super::PlayerAdvancements::load(std::sync::Arc::clone(&set), None);
        assert!(progress.listens(TriggerKind::INVENTORY_CHANGED));
        let mut inventory = PlayerInventory::default();
        inventory.items[0] = ItemStack::new(
            hybrid_data::registry::ITEM
                .id("minecraft:crafting_table")
                .unwrap(),
            1,
        );
        progress.check_inventory(&inventory, None);
        let view = EntityView::new("minecraft:player", hybrid_base::Vec3::ZERO);
        let ctx = TriggerContext::new(&Nowhere, &view, &inventory);
        progress.process(game_data, [], &ctx);
        let mut completed = progress.take_completed();
        // The awards stop after each completion for its rewards.
        while progress.has_events() {
            progress.process(game_data, [], &ctx);
            completed.extend(progress.take_completed());
        }
        assert!(progress.is_done(root));
        assert!(completed.contains(&root));
        let packet = progress.flush(true).unwrap();
        assert!(packet.reset);
        assert!(
            packet
                .added
                .iter()
                .any(|e| e.id.as_str() == "minecraft:story/root")
        );
    }

    #[test]
    fn tree_and_layout() {
        let mut files = BTreeMap::new();
        files.insert("minecraft:r".to_owned(), adv(None, true));
        files.insert("minecraft:a".to_owned(), adv(Some("minecraft:r"), false));
        files.insert("minecraft:b".to_owned(), adv(Some("minecraft:r"), false));
        files.insert("minecraft:c".to_owned(), adv(Some("minecraft:a"), false));
        files.insert(
            "minecraft:orphan".to_owned(),
            adv(Some("minecraft:none"), false),
        );
        files.insert("minecraft:bad".to_owned(), adv(None, false));
        let set = Advancements::load(&files);
        assert_eq!(set.len(), 5);
        let r = set.index("minecraft:r").unwrap();
        let a = set.index("minecraft:a").unwrap();
        let b = set.index("minecraft:b").unwrap();
        let c = set.index("minecraft:c").unwrap();
        assert!(
            !set.get(set.index("minecraft:orphan").unwrap())
                .unwrap()
                .in_tree
        );
        assert_eq!(set.root(c), r);
        assert_eq!(set.parents(c), vec![a, r]);
        let pos = |i: u32| {
            let e = set.get(i).unwrap().entry();
            (e.x, e.y)
        };
        assert_eq!(pos(r), (0.0, 0.5));
        assert_eq!(pos(a), (1.0, 0.0));
        assert_eq!(pos(c), (2.0, 0.0));
        assert_eq!(pos(b), (1.0, 1.0));
        let mut out = Vec::new();
        set.descendants(r, &mut out);
        assert_eq!(out, vec![a, c, b]);
    }

    /// A chain longer than [`MAX_DEPTH`] ends there instead of exhausting the stack.
    #[test]
    fn long_parent_chains_are_cut() {
        let files = (0..3000)
            .map(|i| {
                let parent = (i > 0).then(|| format!("minecraft:c{:05}", i - 1));
                (format!("minecraft:c{i:05}"), adv(parent.as_deref(), i == 0))
            })
            .collect();
        let set = Advancements::load(&files);
        let in_tree = |i: usize| {
            let index = set.index(&format!("minecraft:c{i:05}")).unwrap();
            set.get(index).unwrap().in_tree
        };
        assert!(in_tree(MAX_DEPTH));
        assert!(!in_tree(MAX_DEPTH + 1));
        let mut out = Vec::new();
        set.descendants(set.index("minecraft:c00000").unwrap(), &mut out);
        assert_eq!(out.len(), MAX_DEPTH);
    }
}
