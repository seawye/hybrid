//! A player's advancements (`PlayerAdvancements`, `AdvancementProgress`,
//! `AdvancementVisibilityEvaluator`): criterion progress, the trigger listeners of the
//! unfinished criteria indexed by trigger type, visibility and the `update_advancements` deltas.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::sync::Arc;

use hybrid_base::hash::FxHashMap;
use hybrid_protocol::packets::play::clientbound::{
    AdvancementProgress, SelectAdvancementsTab, UpdateAdvancements,
};
use hybrid_protocol::types::Identifier;

use super::Advancements;
use super::trigger::{Event, TRIGGERS, TriggerContext, TriggerKind};
use crate::inventory::PlayerInventory;
use crate::item::ItemStack;
use crate::state::advancements::progress::Listeners;

/// `VISIBILITY_DEPTH`: how many ancestors decide the visibility of an unfinished advancement.
const VISIBILITY_DEPTH: usize = 2;
/// Main inventory, armour and off hand.
const SLOTS: usize = 41;

/// Epoch milliseconds now (`Instant.now()`).
fn now_millis() -> i64 {
    hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// `AdvancementVisibilityEvaluator.VisibilityRule`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rule {
    Show,
    Hide,
    NoChange,
}

/// What `/advancement` changed for one player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    /// `GRANT`.
    Grant,
    /// `REVOKE`.
    Revoke,
}

use crate::state::advancements::progress::Paused;
pub use crate::state::advancements::progress::{
    Completed, DoneFn, DoneGate, GrantFn, GrantGate, PlayerAdvancements,
};

impl std::fmt::Debug for GrantGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GrantGate")
    }
}

impl std::fmt::Debug for DoneGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DoneGate")
    }
}

impl PlayerAdvancements {
    /// `load`: the progress file (if any), then the listeners of everything unfinished.
    pub fn load(set: Arc<Advancements>, json: Option<&str>) -> PlayerAdvancements {
        let mut me = Self::load_unshared(set, json);
        let fresh = me
            .set
            .fresh_listeners
            .get_or_init(|| Self::load_unshared(Arc::clone(&me.set), None).listeners);
        // Thousands of criteria per player: the triggers nothing changed for are shared.
        for (mine, fresh) in me.listeners.iter_mut().zip(fresh) {
            let own = Arc::try_unwrap(std::mem::take(&mut mine.shared))
                .unwrap_or_else(|shared| (*shared).clone());
            *mine = Listeners::rebased(own, &fresh.shared);
        }
        me
    }

    /// [`load`](Self::load) with listeners of the player's own.
    fn load_unshared(set: Arc<Advancements>, json: Option<&str>) -> PlayerAdvancements {
        let mut me = PlayerAdvancements {
            visible: vec![false; set.len()],
            set,
            progress: FxHashMap::default(),
            changed: BTreeSet::new(),
            roots_to_update: BTreeSet::new(),
            first_packet: true,
            selected_tab: None,
            listeners: (0..TRIGGERS.len()).map(|_| Listeners::default()).collect(),
            listener_peak: vec![0; TRIGGERS.len()],
            events: Vec::new(),
            completed: Vec::new(),
            seen_inventory: Vec::new(),
            combat: Vec::new(),
            explosion_cause: None,
            grant_gate: None,
            done_gate: None,
            paused: Vec::new(),
        };
        if let Some(json) = json {
            me.apply_json(json);
        }
        let set = Arc::clone(&me.set);
        for (index, _) in set.iter() {
            me.register_listeners(index);
        }
        me
    }

    /// `applyFrom`: in the order of the first progress date, unknown advancements left out.
    fn apply_json(&mut self, json: &str) {
        let root: serde_json::Value = match serde_json::from_str(json) {
            Ok(v) => v,
            Err(e) => {
                log::error!("Couldn't parse player advancements: {e}");
                return;
            }
        };
        let Some(entries) = root.as_object() else {
            return;
        };
        let mut loaded = Vec::new();
        for (id, value) in entries {
            if id == "DataVersion" {
                continue;
            }
            let Some(index) = self.set.index(id) else {
                log::warn!(
                    "Ignored advancement '{id}' in progress file - it doesn't exist anymore?"
                );
                continue;
            };
            let Some(a) = self.set.get(index) else {
                continue;
            };
            let mut times = vec![None; a.criteria.len()].into_boxed_slice();
            let criteria = value.get("criteria").and_then(serde_json::Value::as_object);
            for (name, date) in criteria.into_iter().flatten() {
                let at = date
                    .as_str()
                    .and_then(hybrid_base::date::parse_date)
                    .and_then(|s| i64::try_from(s).ok())
                    .map(|s| s.saturating_mul(1000));
                if let (Some(c), Some(at)) = (a.criterion(name), at)
                    && let Some(slot) = times.get_mut(usize::from(c))
                {
                    *slot = Some(at);
                }
            }
            let first = times.iter().flatten().min().copied();
            loaded.push((first.is_none(), first, index, times));
        }
        loaded.sort_by_key(|(none, first, _, _)| (*none, *first));
        for (_, _, index, times) in loaded {
            self.progress.insert(index, times);
            self.changed.insert(index);
            self.mark_for_visibility_update(index);
        }
    }

    /// The progress file (`save`): advancements with progress in the order of their first
    /// progress, then `DataVersion`.
    pub fn to_json(&self) -> String {
        let mut entries: Vec<(i64, u32, &[Option<i64>])> = self
            .progress
            .iter()
            .filter_map(|(&i, times)| Some((times.iter().flatten().min().copied()?, i, &**times)))
            .collect();
        entries.sort_unstable_by_key(|(first, i, _)| (*first, *i));
        let mut out = String::from("{\n");
        for (_, index, times) in entries {
            let Some(a) = self.set.get(index) else {
                continue;
            };
            let _ = write!(out, "  \"{}\": {{\n    \"criteria\": {{", a.id);
            let mut first = true;
            for (c, time) in a.criteria.iter().zip(times) {
                let Some(ms) = time else {
                    continue;
                };
                out.push_str(if first { "\n" } else { ",\n" });
                first = false;
                let secs = u64::try_from(ms.div_euclid(1000)).unwrap_or(0);
                let _ = write!(
                    out,
                    "      {}: \"{}\"",
                    serde_json::Value::String(c.name.clone()),
                    hybrid_base::date::format_date(secs)
                );
            }
            let _ = write!(
                out,
                "\n    }},\n    \"done\": {}\n  }},\n",
                self.is_done(index)
            );
        }
        let _ = write!(
            out,
            "  \"DataVersion\": {}\n}}",
            hybrid_data::version::DATA_VERSION
        );
        out
    }

    /// The advancements.
    pub fn advancements(&self) -> &Arc<Advancements> {
        &self.set
    }

    /// When a criterion was obtained (epoch milliseconds); `None` while it is not.
    pub fn criterion_time(&self, index: u32, criterion: u16) -> Option<i64> {
        self.progress
            .get(&index)
            .and_then(|t| t.get(usize::from(criterion)).copied().flatten())
    }

    /// Whether a criterion is done.
    pub fn criterion_done(&self, index: u32, criterion: u16) -> bool {
        self.criterion_time(index, criterion).is_some()
    }

    /// `AdvancementProgress.isDone`: every requirement list has a done criterion.
    pub fn is_done(&self, index: u32) -> bool {
        let Some(a) = self.set.get(index) else {
            return false;
        };
        !a.requirements.is_empty()
            && a.requirements
                .iter()
                .all(|list| list.iter().any(|&c| self.criterion_done(index, c)))
    }

    /// `hasProgress`.
    pub fn has_progress(&self, index: u32) -> bool {
        self.progress
            .get(&index)
            .is_some_and(|t| t.iter().any(Option::is_some))
    }

    fn set_time(&mut self, index: u32, criterion: u16, time: Option<i64>) -> bool {
        let Some(a) = self.set.get(index) else {
            return false;
        };
        let len = a.criteria.len();
        let times = self
            .progress
            .entry(index)
            .or_insert_with(|| vec![None; len].into_boxed_slice());
        match times.get_mut(usize::from(criterion)) {
            Some(slot) if slot.is_some() != time.is_some() => {
                *slot = time;
                true
            }
            _ => false,
        }
    }

    /// `award`: grants a criterion; returns whether it changed. A completed advancement is
    /// queued for its rewards and announcement ([`take_completed`](Self::take_completed)).
    pub fn award(&mut self, index: u32, criterion: u16) -> bool {
        let was_done = self.is_done(index);
        let mut result = self.set_time(index, criterion, Some(now_millis()));
        if result
            && let Some(gate) = &self.grant_gate
            && let Some(a) = self.set.get(index)
            && let Some(c) = a.criteria.get(usize::from(criterion))
            && !(gate.0)(&a.id, &c.name)
        {
            // Paper's `revokeProgress` of a cancelled grant.
            self.set_time(index, criterion, None);
            result = false;
        }
        if result {
            self.unregister_listeners(index);
            self.changed.insert(index);
            if !was_done && self.is_done(index) {
                // `award`: the advancement is done right after its criterion.
                let announced = self
                    .done_gate
                    .as_ref()
                    .zip(self.set.get(index))
                    .map(|(gate, a)| (gate.0)(a));
                self.completed.push((index, announced));
            }
        }
        if !was_done && self.is_done(index) {
            self.mark_for_visibility_update(index);
        }
        result
    }

    /// `revoke`.
    pub fn revoke(&mut self, index: u32, criterion: u16) -> bool {
        let was_done = self.is_done(index);
        let result = self.set_time(index, criterion, None);
        if result {
            self.register_listeners(index);
            self.changed.insert(index);
        }
        if was_done && !self.is_done(index) {
            self.mark_for_visibility_update(index);
        }
        result
    }

    /// `AdvancementCommands.Action.perform`: grants the remaining or revokes the completed
    /// criteria; whether the advancement was not done (grant) or had progress (revoke).
    pub fn perform(&mut self, action: Grant, index: u32) -> bool {
        let count = self.set.get(index).map_or(0, |a| a.criteria.len());
        let criteria = (0..count).filter_map(|c| u16::try_from(c).ok());
        match action {
            Grant::Grant => {
                if self.is_done(index) {
                    return false;
                }
                for c in criteria {
                    if !self.criterion_done(index, c) {
                        self.award(index, c);
                    }
                }
                true
            }
            Grant::Revoke => {
                if !self.has_progress(index) {
                    return false;
                }
                for c in criteria {
                    if self.criterion_done(index, c) {
                        self.revoke(index, c);
                    }
                }
                true
            }
        }
    }

    /// Whether rewards and announcements are due.
    pub fn has_completed(&self) -> bool {
        !self.completed.is_empty()
    }

    /// The completed advancements whose rewards and announcements are due.
    pub fn take_completed(&mut self) -> Vec<u32> {
        self.take_completed_announced()
            .into_iter()
            .map(|(index, _)| index)
            .collect()
    }

    /// [`take_completed`](Self::take_completed) with the announcements the [`DoneGate`]
    /// decided at the completions.
    pub fn take_completed_announced(&mut self) -> Vec<Completed> {
        std::mem::take(&mut self.completed)
    }

    fn mark_for_visibility_update(&mut self, index: u32) {
        if self.set.get(index).is_some_and(|a| a.in_tree) {
            self.roots_to_update.insert(self.set.root(index));
        }
    }

    fn register_listeners(&mut self, index: u32) {
        if self.is_done(index) {
            return;
        }
        let set = Arc::clone(&self.set);
        let Some(a) = set.get(index) else {
            return;
        };
        for (c, criterion) in (0u16..).zip(&a.criteria) {
            let kind = criterion.trigger.index();
            if !self.criterion_done(index, c)
                && let Some(l) = self.listeners.get_mut(kind)
            {
                l.insert((index, c));
                if let Some(peak) = self.listener_peak.get_mut(kind) {
                    *peak = (*peak).max(l.len());
                }
            }
        }
    }

    fn unregister_listeners(&mut self, index: u32) {
        let done = self.is_done(index);
        let set = Arc::clone(&self.set);
        let Some(a) = set.get(index) else {
            return;
        };
        for (c, criterion) in (0u16..).zip(&a.criteria) {
            let kind = criterion.trigger.index();
            if (done || self.criterion_done(index, c))
                && let Some(l) = self.listeners.get_mut(kind)
            {
                l.remove((index, c));
                // `removeListener` drops the emptied map; the next one starts small.
                if l.is_empty()
                    && let Some(peak) = self.listener_peak.get_mut(kind)
                {
                    *peak = 0;
                }
            }
        }
    }

    /// Whether an unfinished criterion listens for `kind`.
    pub fn listens(&self, kind: TriggerKind) -> bool {
        self.listeners
            .get(kind.index())
            .is_some_and(|l| !l.is_empty())
    }

    /// Queues an event of the game for [`process`](Self::process) if anything listens for it.
    pub fn trigger(&mut self, event: Event) {
        if self.listens(event.kind()) {
            self.events.push(event);
        }
    }

    /// Queues the event `make` builds if anything listens for `kind` (the event is only built
    /// then).
    pub fn trigger_with(&mut self, kind: TriggerKind, make: impl FnOnce() -> Event) {
        if self.listens(kind) {
            let event = make();
            debug_assert_eq!(event.kind(), kind);
            self.events.push(event);
        }
    }

    /// An [`Event::Item`] trigger (`consume_item`, `filled_bucket`, `used_totem`,
    /// `shot_crossbow`, `using_item`) with a copy of `stack`.
    pub fn trigger_item(&mut self, kind: TriggerKind, stack: &ItemStack) {
        self.trigger_with(kind, || Event::Item(kind, stack.clone()));
    }

    /// A data-less trigger (`slept_in_bed`, `hero_of_the_village`, `voluntary_exile`,
    /// `avoid_vibration`, `started_riding`).
    pub fn trigger_player(&mut self, kind: TriggerKind) {
        self.trigger_with(kind, || Event::Player(kind));
    }

    /// `ContainerListener.slotChanged` of the inventory: `inventory_changed` for every slot of
    /// the inventory that changed since the last call. With `events` first Paper's
    /// `PlayerInventorySlotChangeEvent` (the slot in the inventory menu's numbering), which
    /// may leave the trigger out.
    pub fn check_inventory(
        &mut self,
        inventory: &PlayerInventory,
        events: Option<crate::inventory_events::PlayerHooks<'_>>,
    ) {
        let slots = inventory
            .items
            .iter()
            .chain(inventory.armor.iter())
            .chain(std::iter::once(&inventory.offhand));
        self.seen_inventory.resize(SLOTS, ItemStack::EMPTY);
        let listens = self.listens(TriggerKind::INVENTORY_CHANGED);
        for (index, (seen, now)) in self.seen_inventory.iter_mut().zip(slots).enumerate() {
            if !crate::item::matches(seen, now) {
                let old = std::mem::replace(seen, now.clone());
                let advance = events.is_none_or(|(hooks, uuid)| {
                    let slot = crate::inventory::menu_slot_of(index)
                        .and_then(|s| i32::try_from(s).ok())
                        .unwrap_or(-1);
                    let kind = crate::hooks::EventKind::InventorySlotChange;
                    crate::inventory_events::slot_change(hooks, kind, uuid, slot, &old, now)
                });
                if listens && advance {
                    self.events.push(Event::InventoryChanged(now.clone()));
                }
            }
        }
    }

    /// Whether events wait for [`process`](Self::process), also those after a completion.
    pub fn has_events(&self) -> bool {
        !self.events.is_empty() || !self.paused.is_empty()
    }

    /// Evaluates the queued events, then `extra`. Stops right after an award that completes
    /// an advancement: Vanilla's `award` grants its rewards there, before the next criterion,
    /// so the caller gives them ([`take_completed_announced`](Self::take_completed_announced))
    /// and calls again for the rest. Events queued meanwhile (by the rewards) run first, as
    /// Vanilla's triggers run inside the rewards.
    pub fn process(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        extra: impl IntoIterator<Item = Event>,
        ctx: &TriggerContext<'_>,
    ) {
        let mut fresh = std::mem::take(&mut self.events);
        fresh.extend(extra);
        if !fresh.is_empty() {
            self.paused.push(Paused {
                awards: Vec::new().into_iter(),
                events: fresh.into_iter(),
            });
        }
        while let Some(mut rest) = self.paused.pop() {
            while let Some((a, c)) = rest.awards.next() {
                if self.award_completes(a, c) {
                    self.pause(rest);
                    return;
                }
            }
            while let Some(event) = rest.events.next() {
                rest.awards = self.matched(game_data, &event, ctx).into_iter();
                while let Some((a, c)) = rest.awards.next() {
                    if self.award_completes(a, c) {
                        self.pause(rest);
                        return;
                    }
                }
            }
        }
    }

    /// [`award`](Self::award); whether it completed the advancement.
    fn award_completes(&mut self, index: u32, criterion: u16) -> bool {
        let before = self.completed.len();
        self.award(index, criterion);
        self.completed.len() > before
    }

    /// Keeps what [`process`](Self::process) has left after a completion.
    fn pause(&mut self, rest: Paused) {
        if rest.awards.len() > 0 || rest.events.len() > 0 {
            self.paused.push(rest);
        }
    }

    /// `SimpleCriterionTrigger.trigger`: awards every listening criterion the event meets.
    pub fn fire(
        &mut self,
        data: Option<&hybrid_gamedata::GameData>,
        event: &Event,
        ctx: &TriggerContext<'_>,
    ) {
        for (a, c) in self.matched(data, event, ctx) {
            self.award(a, c);
        }
    }

    /// The listening criteria the event meets, in the order `trigger` awards them: all are
    /// matched before the first award.
    fn matched(
        &self,
        data: Option<&hybrid_gamedata::GameData>,
        event: &Event,
        ctx: &TriggerContext<'_>,
    ) -> Vec<(u32, u16)> {
        let Some(listeners) = self.listeners.get(event.kind().index()) else {
            return Vec::new();
        };
        if listeners.is_empty() {
            return Vec::new();
        }
        let set = Arc::clone(&self.set);
        // The player predicates read this progress as it is before the awards.
        let world = super::trigger::WithProgress {
            world: ctx.world,
            progress: self,
        };
        let ctx = ctx.with_world(&world);
        let mut matched: Vec<(u32, u16)> = listeners
            .iter()
            .filter(|&(a, c)| {
                set.get(a)
                    .and_then(|a| a.criteria.get(usize::from(c)))
                    .is_some_and(|c| c.conditions.matches(data, event, &ctx))
            })
            .collect();
        // The listeners are a `HashMap` by `TriggerInstanceKey(advancement, criterion)`, filled
        // in the advancements' order: the awards follow its iteration order.
        if matched.len() > 1 {
            let peak = self
                .listener_peak
                .get(event.kind().index())
                .copied()
                .unwrap_or(0);
            crate::state::entities::java_hash_order_sized(&mut matched, peak, |&(a, c)| {
                set.get(a).map_or(0, |a| {
                    let name = a
                        .criteria
                        .get(usize::from(c))
                        .map_or("", |c| c.name.as_str());
                    trigger_key_hash(&a.id, name)
                })
            });
        }
        matched
    }

    /// `evaluateVisibility` of the tree under `index`; returns whether it or a descendant is
    /// done.
    fn evaluate(&self, index: u32, stack: &mut Vec<Rule>, out: &mut Vec<(u32, bool)>) -> bool {
        let done = self.is_done(index);
        let a = self.set.get(index);
        let rule = match a.and_then(|a| a.display.as_ref()) {
            None => Rule::Hide,
            Some(_) if done => Rule::Show,
            Some(d) if d.hidden => Rule::Hide,
            Some(_) => Rule::NoChange,
        };
        let mut any_done = done;
        stack.push(rule);
        for &child in a.map_or(&[][..], |a| a.children.as_slice()) {
            any_done |= self.evaluate(child, stack, out);
        }
        let shown = any_done
            || stack
                .iter()
                .rev()
                .take(VISIBILITY_DEPTH.saturating_add(1))
                .find(|r| **r != Rule::NoChange)
                .is_some_and(|r| *r == Rule::Show);
        stack.pop();
        out.push((index, shown));
        any_done
    }

    fn progress_entry(&self, index: u32) -> Option<AdvancementProgress> {
        let a = self.set.get(index)?;
        let mut criteria: Vec<_> = (0u16..)
            .zip(&a.criteria)
            .map(|(c, criterion)| (criterion.name.clone(), self.criterion_time(index, c)))
            .collect();
        // `AdvancementProgress.criteria` is a `HashMap` filled in the requirements' order.
        crate::state::entities::java_hash_order_by(&mut criteria, |(name, _)| name.as_str());
        Some(AdvancementProgress {
            id: Identifier::new(&a.id).ok()?,
            criteria,
        })
    }

    /// `flushDirty`: the visibility and progress changes since the last call; the first call
    /// resets the client's advancements.
    pub fn flush(&mut self, show_advancements: bool) -> Option<UpdateAdvancements> {
        let mut packet = None;
        if self.first_packet || !self.roots_to_update.is_empty() || !self.changed.is_empty() {
            let mut added = Vec::new();
            let mut removed = Vec::new();
            for root in std::mem::take(&mut self.roots_to_update) {
                let mut out = Vec::new();
                let mut stack = vec![Rule::NoChange; VISIBILITY_DEPTH.saturating_add(1)];
                self.evaluate(root, &mut stack, &mut out);
                for (index, shown) in out {
                    let Some(slot) = self
                        .visible
                        .get_mut(usize::try_from(index).unwrap_or(usize::MAX))
                    else {
                        continue;
                    };
                    if shown && !*slot {
                        *slot = true;
                        if let Some(a) = self.set.get(index) {
                            added.push(a.entry());
                        }
                        self.changed.insert(index);
                    } else if !shown && *slot {
                        *slot = false;
                        if let Some(id) = self
                            .set
                            .get(index)
                            .and_then(|a| Identifier::new(&a.id).ok())
                        {
                            removed.push(id);
                        }
                    }
                }
            }
            let mut progress: Vec<AdvancementProgress> = std::mem::take(&mut self.changed)
                .into_iter()
                .filter(|&i| self.is_visible(i))
                .filter_map(|i| self.progress_entry(i))
                .collect();
            // The packet's lists are a `HashMap` and `HashSet`s by `Identifier`.
            crate::state::entities::java_hash_order_by_code(&mut progress, |p| id_hash(&p.id));
            crate::state::entities::java_hash_order_by_code(&mut added, |a| id_hash(&a.id));
            crate::state::entities::java_hash_order_by_code(&mut removed, id_hash);
            if !progress.is_empty() || !added.is_empty() || !removed.is_empty() {
                packet = Some(UpdateAdvancements {
                    reset: self.first_packet,
                    added,
                    removed,
                    progress,
                    show_advancements,
                });
            }
        }
        self.first_packet = false;
        packet
    }

    fn is_visible(&self, index: u32) -> bool {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.visible.get(i))
            .copied()
            .unwrap_or(false)
    }

    /// `setSelectedTab`: a visible root, or none; the packet when the tab changed.
    pub fn select_tab(&mut self, id: Option<&str>) -> Option<SelectAdvancementsTab> {
        let old = self.selected_tab;
        self.selected_tab = id.and_then(|id| self.set.index(id)).filter(|&i| {
            self.set
                .get(i)
                .is_some_and(|a| a.is_root() && a.display.is_some())
        });
        (old != self.selected_tab).then(|| SelectAdvancementsTab {
            tab: self
                .selected_tab
                .and_then(|i| self.set.get(i))
                .and_then(|a| Identifier::new(&a.id).ok()),
        })
    }
}

/// `Identifier.hashCode`.
/// `TriggerInstanceKey.hashCode` (a record: `31 * advancement + criterion`) of an advancement
/// id (`namespace:path`) and a criterion name.
fn trigger_key_hash(id: &str, criterion: &str) -> i32 {
    let (namespace, path) = hybrid_data::registry::split_identifier(id);
    let hash = hybrid_base::math::java_string_hash;
    let id = 31i32.wrapping_mul(hash(namespace)).wrapping_add(hash(path));
    31i32.wrapping_mul(id).wrapping_add(hash(criterion))
}

fn id_hash(id: &Identifier) -> i32 {
    31i32
        .wrapping_mul(hybrid_base::math::java_string_hash(id.namespace()))
        .wrapping_add(hybrid_base::math::java_string_hash(id.path()))
}

impl hybrid_gamedata::advancements::predicate::AdvancementProgress for PlayerAdvancements {
    fn done(&self, id: &str) -> Option<bool> {
        let index = self.advancements().index(id)?;
        Some(self.is_done(index))
    }

    fn criterion_done(&self, id: &str, criterion: &str) -> Option<bool> {
        let set = self.advancements();
        let index = set.index(id)?;
        let c = set.get(index)?.criterion(criterion)?;
        Some(PlayerAdvancements::criterion_done(self, index, c))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn set() -> Arc<Advancements> {
        let mut files = BTreeMap::new();
        let display = |bg: bool, hidden: bool| {
            format!(
                "\"display\": {{{} \"hidden\": {hidden}, \"icon\": {{\"id\": \"minecraft:stone\"}}, \"title\": \"t\", \"description\": \"d\"}}",
                if bg {
                    "\"background\": \"minecraft:b\","
                } else {
                    ""
                }
            )
        };
        files.insert(
            "minecraft:root".to_owned(),
            format!(
                "{{\"criteria\": {{\"x\": {{\"trigger\": \"minecraft:tick\"}}}}, {}}}",
                display(true, false)
            ),
        );
        files.insert(
            "minecraft:child".to_owned(),
            format!(
                "{{\"parent\": \"minecraft:root\", \"criteria\": {{\"a\": {{\"trigger\": \"minecraft:impossible\"}}, \"b\": {{\"trigger\": \"minecraft:impossible\"}}}}, {}}}",
                display(false, false)
            ),
        );
        files.insert(
            "minecraft:secret".to_owned(),
            format!(
                "{{\"parent\": \"minecraft:child\", \"criteria\": {{\"a\": {{\"trigger\": \"minecraft:impossible\"}}}}, {}}}",
                display(false, true)
            ),
        );
        Arc::new(Advancements::load(&files))
    }

    #[test]
    fn players_without_progress_share_listeners_until_one_awards() {
        let set = set();
        let root = set.index("minecraft:root").unwrap();
        let mut a = PlayerAdvancements::load(Arc::clone(&set), None);
        let b = PlayerAdvancements::load(Arc::clone(&set), None);
        let tick = TriggerKind::TICK.index();
        assert!(Arc::ptr_eq(
            &a.listeners.get(tick).unwrap().shared,
            &b.listeners.get(tick).unwrap().shared
        ));
        assert!(a.award(root, 0));
        assert!(!a.listens(TriggerKind::TICK) && b.listens(TriggerKind::TICK));
        let json = a.to_json();
        let back = PlayerAdvancements::load(Arc::clone(&set), Some(&json));
        assert!(!back.listens(TriggerKind::TICK));
        let impossible = TriggerKind::IMPOSSIBLE.index();
        assert!(Arc::ptr_eq(
            &back.listeners.get(impossible).unwrap().shared,
            &b.listeners.get(impossible).unwrap().shared
        ));
    }

    #[test]
    fn award_visibility_and_save() {
        let set = set();
        let root = set.index("minecraft:root").unwrap();
        let child = set.index("minecraft:child").unwrap();
        let secret = set.index("minecraft:secret").unwrap();
        let mut p = PlayerAdvancements::load(Arc::clone(&set), None);
        assert!(p.listens(TriggerKind::TICK));
        // A fresh player sees nothing.
        assert!(p.flush(true).is_none());
        assert!(p.award(root, 0));
        assert!(!p.award(root, 0));
        assert_eq!(p.take_completed(), vec![root]);
        assert!(!p.listens(TriggerKind::TICK));
        let packet = p.flush(true).unwrap();
        assert!(!packet.reset);
        // The root and its child are visible, the hidden grandchild is not.
        let added: Vec<&str> = packet.added.iter().map(|e| e.id.as_str()).collect();
        assert!(added.contains(&"minecraft:root") && added.contains(&"minecraft:child"));
        assert!(!added.contains(&"minecraft:secret"));
        assert!(p.perform(Grant::Grant, child));
        assert!(!p.perform(Grant::Grant, child));
        // A hidden advancement stays hidden until it is done.
        let packet = p.flush(false).unwrap();
        assert!(packet.added.is_empty() && packet.progress.len() == 1);
        let json = p.to_json();
        let back = PlayerAdvancements::load(Arc::clone(&set), Some(&json));
        assert!(back.is_done(root) && back.is_done(child) && !back.is_done(secret));
        let mut back = back;
        let first = back.flush(true).unwrap();
        assert!(first.reset);
        assert_eq!(first.progress.len(), 2);
        assert!(back.perform(Grant::Revoke, child));
        assert!(!back.is_done(child));
        assert!(back.select_tab(Some("minecraft:root")).is_some());
        assert!(back.select_tab(Some("minecraft:root")).is_none());
        assert!(
            back.select_tab(Some("minecraft:child"))
                .unwrap()
                .tab
                .is_none()
        );
    }

    /// Paper's done event fires right after the criterion that completes an advancement
    /// (`PlayerAdvancements.award`), once per completion; each completion is due for its
    /// rewards once, with the announcement the event decided.
    #[test]
    fn done_follows_its_completing_criterion_once() {
        let set = set();
        let root = set.index("minecraft:root").unwrap();
        let child = set.index("minecraft:child").unwrap();
        let log = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let mut p = PlayerAdvancements::load(Arc::clone(&set), None);
        let grants = Arc::clone(&log);
        p.grant_gate = Some(GrantGate(Arc::new(move |a: &str, c: &str| {
            grants.lock().unwrap().push(format!("grant {a} {c}"));
            true
        })));
        let dones = Arc::clone(&log);
        p.done_gate = Some(DoneGate(Arc::new(move |a| {
            dones.lock().unwrap().push(format!("done {}", a.id));
            Some(hybrid_protocol::text::Component::text(a.id.clone()))
        })));
        assert!(p.award(root, 0));
        assert!(!p.award(root, 0));
        assert!(p.perform(Grant::Grant, child));
        assert!(!p.perform(Grant::Grant, child));
        assert_eq!(
            *log.lock().unwrap(),
            [
                "grant minecraft:root x",
                "done minecraft:root",
                "grant minecraft:child a",
                "grant minecraft:child b",
                "done minecraft:child",
            ]
        );
        let due = p.take_completed_announced();
        assert_eq!(
            due,
            [
                (
                    root,
                    Some(Some(hybrid_protocol::text::Component::text(
                        "minecraft:root"
                    )))
                ),
                (
                    child,
                    Some(Some(hybrid_protocol::text::Component::text(
                        "minecraft:child"
                    )))
                ),
            ]
        );
        assert_eq!(p.take_completed_announced(), []);
        // Without a gate the completion leaves the event to the rewards.
        let mut q = PlayerAdvancements::load(set, None);
        assert!(q.award(root, 0));
        assert_eq!(q.take_completed_announced(), [(root, None)]);
    }

    /// `trigger` matches every listener of an event first, then `award` grants each and the
    /// rewards of a completion right after it: `process` stops there for them, and the
    /// triggers the rewards fire run before the rest (each completion due once).
    #[test]
    fn process_stops_after_each_completion_for_its_rewards() {
        struct Nowhere;
        impl hybrid_gamedata::advancements::predicate::World for Nowhere {
            fn dimension(&self) -> &'static str {
                "minecraft:overworld"
            }
            fn block(
                &self,
                _: hybrid_base::BlockPos,
            ) -> Option<hybrid_data::block::BlockState> {
                None
            }
            fn biome(&self, _: hybrid_base::BlockPos) -> Option<String> {
                None
            }
            fn in_tag(&self, _: &str, _: &str, _: &str) -> bool {
                false
            }
        }
        let mut files = BTreeMap::new();
        let one =
            |trigger: &str| format!("{{\"criteria\": {{\"x\": {{\"trigger\": \"{trigger}\"}}}}}}");
        files.insert("minecraft:a".to_owned(), one("minecraft:tick"));
        files.insert("minecraft:b".to_owned(), one("minecraft:tick"));
        files.insert("minecraft:c".to_owned(), one("minecraft:inventory_changed"));
        let set = Arc::new(Advancements::load(&files));
        let [a, b, c] =
            ["minecraft:a", "minecraft:b", "minecraft:c"].map(|id| set.index(id).unwrap());
        let mut p = PlayerAdvancements::load(Arc::clone(&set), None);
        let inventory = PlayerInventory::default();
        let view = hybrid_gamedata::advancements::predicate::EntityView::new(
            "minecraft:player",
            hybrid_base::Vec3::ZERO,
        );
        let ctx = TriggerContext::new(&Nowhere, &view, &inventory);
        p.trigger(Event::Tick);
        p.process(None, [], &ctx);
        let first = p.take_completed();
        assert!(first == [a] || first == [b], "{first:?}");
        assert!(p.has_events());
        // A reward's trigger (an unlocked recipe, an item given) runs before the event's rest.
        p.trigger(Event::InventoryChanged(ItemStack::EMPTY));
        p.process(None, [], &ctx);
        assert_eq!(p.take_completed(), [c]);
        p.process(None, [], &ctx);
        let second = p.take_completed();
        assert_eq!(second, [if first == [a] { b } else { a }]);
        assert!(!p.has_events());
        p.process(None, [], &ctx);
        assert_eq!(p.take_completed(), Vec::<u32>::new());
    }

    /// Counts the `INVENTORY_SLOT_CHANGE` events plugins would see.
    #[derive(Default)]
    struct SlotChanges(std::sync::atomic::AtomicUsize);

    impl crate::hooks::GameHooks for SlotChanges {
        fn wants(&self, kind: crate::hooks::EventKind) -> bool {
            kind == crate::hooks::EventKind::InventorySlotChange
        }

        fn event(&self, _world: crate::hooks::HookWorld<'_>, _event: &mut crate::hooks::Event) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// A plugin's `broadcast_changes` reports a slot change at once; the player's next tick
    /// checks the same inventory and does not report it again.
    #[test]
    fn broadcast_then_tick_reports_a_change_once() {
        let mut p = PlayerAdvancements::load(set(), None);
        let mut inventory = PlayerInventory::default();
        let hooks = SlotChanges::default();
        let count = || hooks.0.load(std::sync::atomic::Ordering::Relaxed);
        p.check_inventory(&inventory, Some((&hooks, 1)));
        let before = count();
        inventory.items[0] = crate::item::ItemStack::new(1, 1);
        // `broadcast_changes` within the plugin's call.
        p.check_inventory(&inventory, Some((&hooks, 1)));
        assert_eq!(count(), before + 1);
        // The player's tick.
        p.check_inventory(&inventory, Some((&hooks, 1)));
        assert_eq!(count(), before + 1);
    }
}
