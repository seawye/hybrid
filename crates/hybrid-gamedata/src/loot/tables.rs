//! Loading and lookup of the loot tables of the data packs.

use super::{
    BlockLootContext, CONTENTS_OVERFLOW, Cond, Entry, EntryKind, Eval, FloatProvider, Func,
    FuncKind, IntProvider, LootContext, LootRandom, LootTables, LootTags, Parser, Res, Table,
    TableRef, next_int_between, object,
};
use crate::registry_errors::ElementError;
use hybrid_base::hash::FxHashMap;
use hybrid_data::block::{BLOCKS, BlockState};
use hybrid_data::item::ITEMS;
use hybrid_data::names;
use hybrid_protocol::item::ItemStack;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

impl LootTables {
    /// Sets the block tags of the packs these tables came from ([`BlockSet::Tag`]).
    #[inline]
    pub fn set_block_tags(&mut self, tags: std::sync::Arc<crate::tags::TagIndex>) {
        self.block_tags = Some(tags);
    }

    /// Loads every `data/<ns>/loot_table/**.json` of the packs in `roots` (each root contains
    /// `data/`; later roots override earlier ones), like the reloadable `loot_table` registry.
    /// Broken files are left out and listed in [`LootTables::broken`] (registry loading errors:
    /// the caller fails the load).
    pub fn load(roots: &[PathBuf]) -> LootTables {
        let mut table_files = BTreeMap::new();
        let mut predicate_files = BTreeMap::new();
        let mut modifier_files = BTreeMap::new();
        let mut int_files = BTreeMap::new();
        let mut float_files = BTreeMap::new();
        let mut slot_files = BTreeMap::new();
        for root in roots {
            // `pack.mcmeta`'s filter hides what the packs below have.
            if let Some(filter) = hybrid_datapack::filter::PackFilter::of(root) {
                filter.retain(&mut table_files, "loot_table", ".json");
                filter.retain(&mut predicate_files, "predicate", ".json");
                filter.retain(&mut modifier_files, "item_modifier", ".json");
                filter.retain(&mut int_files, "context_int_provider", ".json");
                filter.retain(&mut float_files, "context_float_provider", ".json");
                filter.retain(&mut slot_files, "slot_source", ".json");
            }
            let data = root.join("data");
            let Ok(dir) = hybrid_datapack::files::read_dir(&data) else {
                log::warn!("loot tables: {} has no data directory", root.display());
                continue;
            };
            let mut namespaces: Vec<(String, PathBuf)> = dir
                .filter_map(Result::ok)
                .filter(hybrid_datapack::files::DirEntry::is_dir)
                .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
                .collect();
            namespaces.sort();
            for (ns, path) in namespaces {
                collect_json(
                    &path.join("loot_table"),
                    &format!("{ns}:"),
                    &mut table_files,
                );
                collect_json(
                    &path.join("predicate"),
                    &format!("{ns}:"),
                    &mut predicate_files,
                );
                collect_json(
                    &path.join("item_modifier"),
                    &format!("{ns}:"),
                    &mut modifier_files,
                );
                collect_json(
                    &path.join("context_int_provider"),
                    &format!("{ns}:"),
                    &mut int_files,
                );
                collect_json(
                    &path.join("context_float_provider"),
                    &format!("{ns}:"),
                    &mut float_files,
                );
                collect_json(
                    &path.join("slot_source"),
                    &format!("{ns}:"),
                    &mut slot_files,
                );
            }
        }
        let tag_of = |registry: &str, files: &BTreeMap<String, PathBuf>| {
            let (tags, warnings) =
                hybrid_datapack::load_tags_of(roots, registry, |e| files.contains_key(e));
            for w in warnings {
                log::warn!("loot tables: {w}");
            }
            tags.into_iter().collect::<HashMap<_, _>>()
        };
        let tags = LootTags {
            predicates: tag_of(names::registry::PREDICATE, &predicate_files),
            modifiers: tag_of(names::registry::ITEM_MODIFIER, &modifier_files),
            tables: tag_of(names::registry::LOOT_TABLE, &table_files),
        };
        let slot_tags = tag_of(names::registry::SLOT_SOURCE, &slot_files);
        let mut tables = LootTables::from_all(
            &read_files(&table_files),
            read_files(&predicate_files),
            &read_files(&modifier_files),
            &read_files(&int_files),
            &read_files(&float_files),
            tags,
        );
        let mut slot_sources = HashMap::new();
        for (id, json) in read_files(&slot_files) {
            match json {
                Ok(json) => {
                    slot_sources.insert(id, json);
                }
                Err(e) => {
                    tables
                        .broken
                        .push(ElementError::new(names::registry::SLOT_SOURCE, &id, e));
                }
            }
        }
        tables.slot_sources = slot_sources;
        tables.slot_source_tags = slot_tags;
        log::debug!(
            "loot tables: {} tables, {} predicates, {} item modifiers",
            tables.tables.len(),
            tables.predicates.len(),
            tables.modifiers.len()
        );
        tables
    }

    /// An empty set (tests).
    #[inline]
    pub fn empty() -> LootTables {
        LootTables {
            by_block: vec![u32::MAX; BLOCKS.len()].into_boxed_slice(),
            ..LootTables::default()
        }
    }

    /// Number of loaded tables.
    #[inline]
    pub fn len(&self) -> usize {
        self.tables.len()
    }

    /// Whether no table is loaded.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }

    /// The files that failed to parse, with the reason (registry loading errors).
    #[inline]
    pub fn broken(&self) -> &[ElementError] {
        &self.broken
    }

    /// The unsupported features the tables use, with the first file using each (already
    /// logged).
    #[inline]
    pub fn unsupported(&self) -> &[String] {
        &self.unsupported
    }

    /// The `random_sequence` of the loot table of `state`, if it has one.
    pub fn block_sequence(&self, state: BlockState) -> Option<&str> {
        let block = usize::from(state.block().0);
        self.by_block
            .get(block)
            .and_then(|&i| self.tables.get(usize::try_from(i).ok()?))
            .and_then(|t| t.sequence.as_deref())
    }

    /// Drops of breaking `ctx.state` (table `minecraft:blocks/<block path>`; no table → nothing).
    /// Appends to `out`, with emptied stacks as empty stacks.
    #[inline]
    pub fn block_drops(
        &self,
        game_data: Option<&crate::GameData>,
        ctx: &BlockLootContext<'_>,
        rng: &mut dyn LootRandom,
        out: &mut Vec<ItemStack>,
    ) {
        self.block_drops_at(game_data, ctx, None, rng, out);
    }

    /// [`Self::block_drops`] with level access: `neighbour` gives the loaded block at an
    /// offset from the broken block (`location_check`).
    pub fn block_drops_at(
        &self,
        game_data: Option<&crate::GameData>,
        ctx: &BlockLootContext<'_>,
        neighbour: Option<&dyn Fn(i32, i32, i32) -> Option<BlockState>>,
        rng: &mut dyn LootRandom,
        out: &mut Vec<ItemStack>,
    ) {
        if !ctx.state.is_valid() {
            return;
        }
        let block = usize::from(ctx.state.block().0);
        let Some(table) = self
            .by_block
            .get(block)
            .and_then(|&i| self.tables.get(usize::try_from(i).ok()?))
        else {
            return;
        };
        let ctx = LootContext {
            neighbour,
            ..ctx.as_loot()
        };
        let mut eval = Eval {
            tables: self,
            ctx: &ctx,
            rng,
            out,
            post: Vec::new(),
            depth: 0,
            allow_additional_cost: false,
            // `Block.getDrops` keeps stacks a function emptied: `popResource` still draws
            // their position.
            keep_empty: true,
            failed: false,
        };
        let mark = eval.out.len();
        eval.table(game_data, table);
        // Breaking the block still succeeds, without drops.
        let _ = eval.drop_failed(mark);
    }

    /// Whether the table `table_id` (e.g. `minecraft:chests/simple_dungeon`) is loaded.
    #[inline]
    pub fn contains(&self, table_id: &str) -> bool {
        self.by_name.contains_key(table_id)
    }

    /// `LootTable.getRandomItems(context)`: the stacks of the table `table_id`, split by max
    /// stack size, appended to `out` (an unknown table gives nothing, as Vanilla's empty
    /// table).
    #[inline]
    pub fn roll(
        &self,
        game_data: Option<&crate::GameData>,
        table_id: &str,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
        out: &mut Vec<ItemStack>,
    ) {
        // A failed roll drops nothing ([`Self::roll_keeping_empty`] reports it).
        let _ = self.roll_with(game_data, table_id, ctx, rng, out, false);
    }

    /// [`Self::roll`] that keeps discarded results as empty stacks, as `/loot` gets them from
    /// `LootTable.getRandomItems` (an empty dropped item still takes an entity seed, an empty
    /// replaced slot is cleared).
    #[inline]
    pub fn roll_keeping_empty(
        &self,
        game_data: Option<&crate::GameData>,
        table_id: &str,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
        out: &mut Vec<ItemStack>,
    ) -> Result<(), String> {
        self.roll_with(game_data, table_id, ctx, rng, out, true)
    }

    fn roll_with(
        &self,
        game_data: Option<&crate::GameData>,
        table_id: &str,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
        out: &mut Vec<ItemStack>,
        keep_empty: bool,
    ) -> Result<(), String> {
        let Some(table) = self
            .by_name
            .get(table_id)
            .and_then(|&i| self.tables.get(usize::try_from(i).ok()?))
        else {
            log::warn!("loot tables: unknown loot table {table_id}");
            return Ok(());
        };
        let mut eval = Eval {
            tables: self,
            ctx,
            rng,
            out,
            post: Vec::new(),
            depth: 0,
            allow_additional_cost: false,
            keep_empty,
            failed: false,
        };
        let mark = eval.out.len();
        eval.table(game_data, table);
        eval.drop_failed(mark)
    }

    /// `LootTable.getRandomItems` of the table `name` (e.g. `minecraft:spawners/trial_chamber/key`)
    /// with an empty context (no block, no tool, no entity). Appends to `out`; unknown tables
    /// drop nothing.
    #[inline]
    pub fn random_items(
        &self,
        game_data: Option<&crate::GameData>,
        name: &str,
        rng: &mut dyn LootRandom,
        out: &mut Vec<ItemStack>,
    ) {
        self.random_items_in(game_data, name, &LootContext::empty(), rng, out);
    }

    /// [`Self::random_items`] with a context.
    #[inline]
    pub fn random_items_in(
        &self,
        game_data: Option<&crate::GameData>,
        name: &str,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
        out: &mut Vec<ItemStack>,
    ) {
        if self.by_name.contains_key(name) {
            self.roll(game_data, name, ctx, rng, out);
        }
    }

    /// `LootTable.fill(container, params, seed)` with the context's random `rng`: rolls the
    /// table `table_id` and spreads the stacks over the empty slots of `items` in random order,
    /// splitting stacks into the free slots (`shuffleAndSplitItems`).
    pub fn fill(
        &self,
        game_data: Option<&crate::GameData>,
        table_id: &str,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
        items: &mut [ItemStack],
    ) {
        let mut stacks = Vec::new();
        self.roll(game_data, table_id, ctx, rng, &mut stacks);
        // `getAvailableSlots`.
        let mut slots: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_empty())
            .map(|(i, _)| i)
            .collect();
        shuffle(&mut slots, rng);
        shuffle_and_split(&mut stacks, slots.len(), rng);
        for stack in stacks {
            let Some(slot) = slots.pop() else {
                log::warn!("Tried to over-fill a container");
                return;
            };
            if let Some(target) = items.get_mut(slot) {
                *target = stack;
            }
        }
    }

    /// Drops of the loot table `table` (e.g. `minecraft:entities/cow`) for an entity loot
    /// context; a missing table drops nothing. Appends to `out`.
    pub fn table_drops(
        &self,
        game_data: Option<&crate::GameData>,
        table: &str,
        ctx: &BlockLootContext<'_>,
        rng: &mut dyn LootRandom,
        out: &mut Vec<ItemStack>,
    ) {
        if self.by_name.contains_key(table) {
            let ctx = LootContext {
                block_state: ctx.state.is_valid().then_some(ctx.state),
                tool: None,
                ..ctx.as_loot()
            };
            self.roll(game_data, table, &ctx, rng, out);
        }
    }

    /// A parser that resolves the named predicates and item modifiers of this set.
    pub(super) fn parser(&self) -> Parser<'_> {
        Parser {
            predicates: &self.predicate_ids,
            modifiers: &self.modifier_ids,
            ints: &self.int_ids,
            floats: &self.float_ids,
            tags: &self.tags,
            unsupported: Vec::new(),
        }
    }

    /// `LootTable.getRandomItems` of an inline table (`ResourceOrIdArgument` with a value), for
    /// `/loot`: discarded results stay as empty stacks ([`Self::roll_keeping_empty`]).
    pub fn roll_inline(
        &self,
        game_data: Option<&crate::GameData>,
        json: &Value,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
        out: &mut Vec<ItemStack>,
    ) -> Result<(), String> {
        let table = self.parser().table(json)?;
        let mut eval = Eval {
            tables: self,
            ctx,
            rng,
            out,
            post: Vec::new(),
            depth: 0,
            allow_additional_cost: false,
            keep_empty: true,
            failed: false,
        };
        let mark = eval.out.len();
        eval.table(game_data, &table);
        eval.drop_failed(mark)
    }

    /// Whether the named predicate is loaded.
    #[inline]
    pub fn has_predicate(&self, id: &str) -> bool {
        self.predicate_ids.contains_key(id)
    }

    /// Whether the named item modifier is loaded.
    #[inline]
    pub fn has_modifier(&self, id: &str) -> bool {
        self.modifier_ids.contains_key(id)
    }

    /// The JSON of the named predicate `id` (`data/<ns>/predicate/`).
    #[inline]
    pub fn predicate_json(&self, id: &str) -> Option<&Value> {
        self.predicate_json.get(id)
    }

    /// `LootItemCondition.test` of a named predicate (`None`: unknown) or, with `inline`, of
    /// an inline predicate (a list is `all_of`).
    pub fn test_predicate(
        &self,
        game_data: Option<&crate::GameData>,
        id: Option<&str>,
        inline: Option<&Value>,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
    ) -> Result<bool, String> {
        let owned;
        let cond = match (id, inline) {
            (Some(id), _) => {
                let i = *self
                    .predicate_ids
                    .get(id)
                    .ok_or_else(|| format!("unknown predicate {id}"))?;
                self.predicates
                    .get(usize::try_from(i).unwrap_or(usize::MAX))
                    .ok_or_else(|| format!("unknown predicate {id}"))?
            }
            (None, Some(Value::Array(list))) => {
                let mut parser = self.parser();
                let all = list
                    .iter()
                    .map(|c| parser.cond(c))
                    .collect::<Res<Vec<_>>>()?;
                owned = Cond::AllOf(all.into());
                &owned
            }
            (None, Some(v)) => {
                owned = self.parser().cond(v)?;
                &owned
            }
            (None, None) => return Err("no predicate".to_owned()),
        };
        let mut out = Vec::new();
        let mut eval = Eval {
            tables: self,
            ctx,
            rng,
            out: &mut out,
            post: Vec::new(),
            depth: 0,
            allow_additional_cost: false,
            keep_empty: false,
            failed: false,
        };
        Ok(eval.test(game_data, cond))
    }

    /// Whether a `context_int_provider` of the packs has this id.
    #[inline]
    pub fn has_int_provider(&self, id: &str) -> bool {
        self.int_ids.contains_key(id)
    }

    /// Whether a `context_float_provider` of the packs has this id.
    #[inline]
    pub fn has_float_provider(&self, id: &str) -> bool {
        self.float_ids.contains_key(id)
    }

    /// `getIntUnsafe` of a named int provider or an inline one (`/compute`, `data modify …
    /// compute`): `Err` for a provider that does not parse, `Ok(Err(message))` for an
    /// arithmetic failure.
    pub fn compute_int(
        &self,
        game_data: Option<&crate::GameData>,
        id: Option<&str>,
        inline: Option<&Value>,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
    ) -> Result<Result<i32, String>, String> {
        let provider = match (id, inline) {
            (Some(id), _) => IntProvider::Ref(
                *self
                    .int_ids
                    .get(id)
                    .ok_or_else(|| format!("unknown context_int_provider {id}"))?,
            ),
            (None, Some(v)) => self.parser().int_provider(v)?,
            (None, None) => return Err("no provider".to_owned()),
        };
        let mut out = Vec::new();
        let mut eval = Eval {
            tables: self,
            ctx,
            rng,
            out: &mut out,
            post: Vec::new(),
            depth: 0,
            allow_additional_cost: false,
            keep_empty: false,
            failed: false,
        };
        Ok(eval
            .int_unsafe(game_data, &provider)
            .map_err(|e| e.0.into_string()))
    }

    /// `getFloatUnsafe` of a named float provider or an inline one (see
    /// [`Self::compute_int`]); the value may be infinite or NaN.
    pub fn compute_float(
        &self,
        game_data: Option<&crate::GameData>,
        id: Option<&str>,
        inline: Option<&Value>,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
    ) -> Result<Result<f32, String>, String> {
        let provider = match (id, inline) {
            (Some(id), _) => FloatProvider::Ref(
                *self
                    .float_ids
                    .get(id)
                    .ok_or_else(|| format!("unknown context_float_provider {id}"))?,
            ),
            (None, Some(v)) => self.parser().float_provider(v)?,
            (None, None) => return Err("no provider".to_owned()),
        };
        let mut out = Vec::new();
        let mut eval = Eval {
            tables: self,
            ctx,
            rng,
            out: &mut out,
            post: Vec::new(),
            depth: 0,
            allow_additional_cost: false,
            keep_empty: false,
            failed: false,
        };
        Ok(eval
            .float_unsafe(game_data, &provider)
            .map_err(|e| e.0.into_string()))
    }

    /// `LootItemFunction.apply` of a named item modifier or, with `inline`, of an inline one
    /// (a list is a `sequence`).
    pub fn modify(
        &self,
        game_data: Option<&crate::GameData>,
        id: Option<&str>,
        inline: Option<&Value>,
        stack: &mut ItemStack,
        ctx: &LootContext<'_>,
        rng: &mut dyn LootRandom,
    ) -> Result<(), String> {
        let owned;
        let func = match (id, inline) {
            (Some(id), _) => {
                let i = *self
                    .modifier_ids
                    .get(id)
                    .ok_or_else(|| format!("unknown item modifier {id}"))?;
                self.modifiers
                    .get(usize::try_from(i).unwrap_or(usize::MAX))
                    .ok_or_else(|| format!("unknown item modifier {id}"))?
            }
            (None, Some(Value::Array(list))) => {
                let mut parser = self.parser();
                let all = list
                    .iter()
                    .map(|f| parser.func(f))
                    .collect::<Res<Vec<_>>>()?;
                owned = Func {
                    condition: None,
                    kind: FuncKind::Sequence(all.into()),
                };
                &owned
            }
            (None, Some(v)) => {
                owned = self.parser().func(v)?;
                &owned
            }
            (None, None) => return Err("no item modifier".to_owned()),
        };
        let mut out = Vec::new();
        let mut eval = Eval {
            tables: self,
            ctx,
            rng,
            out: &mut out,
            post: Vec::new(),
            depth: 0,
            allow_additional_cost: false,
            keep_empty: false,
            failed: false,
        };
        eval.apply(game_data, func, stack);
        if eval.failed {
            return Err(CONTENTS_OVERFLOW.to_owned());
        }
        Ok(())
    }

    /// The `random_sequence` of the block's table.
    pub fn block_random_sequence(&self, state: BlockState) -> Option<&str> {
        if !state.is_valid() {
            return None;
        }
        self.by_block
            .get(usize::from(state.block().0))
            .and_then(|&i| self.tables.get(usize::try_from(i).ok()?))?
            .sequence
            .as_deref()
    }

    /// The `random_sequence` of the table `table`.
    pub fn random_sequence(&self, table: &str) -> Option<&str> {
        self.by_name
            .get(table)
            .and_then(|&i| self.tables.get(usize::try_from(i).ok()?))?
            .sequence
            .as_deref()
    }

    /// Whether a table with this id is loaded.
    #[inline]
    pub fn has_table(&self, table: &str) -> bool {
        self.by_name.contains_key(table)
    }

    /// Builds the set from parsed JSON files: `(id, file content or read error)`.
    #[cfg(test)]
    #[allow(
        clippy::needless_pass_by_value,
        reason = "test helper: takes the file lists as the tests build them"
    )]
    pub(super) fn from_files(
        tables: Vec<(String, Result<Value, String>)>,
        predicates: Vec<(String, Result<Value, String>)>,
        modifiers: Vec<(String, Result<Value, String>)>,
    ) -> LootTables {
        Self::from_all(
            &tables,
            predicates,
            &modifiers,
            &[],
            &[],
            LootTags::default(),
        )
    }

    fn from_all(
        tables: &[(String, Result<Value, String>)],
        predicates: Vec<(String, Result<Value, String>)>,
        modifiers: &[(String, Result<Value, String>)],
        ints: &[(String, Result<Value, String>)],
        floats: &[(String, Result<Value, String>)],
        tags: LootTags,
    ) -> LootTables {
        let index = |files: &[(String, Result<Value, String>)]| -> FxHashMap<String, u32> {
            files
                .iter()
                .enumerate()
                .filter_map(|(i, (id, _))| Some((id.clone(), u32::try_from(i).ok()?)))
                .collect()
        };
        let predicate_ids = index(&predicates);
        let modifier_ids = index(modifiers);
        let int_ids = index(ints);
        let float_ids = index(floats);
        let mut parser = Parser {
            predicates: &predicate_ids,
            modifiers: &modifier_ids,
            ints: &int_ids,
            floats: &float_ids,
            tags: &tags,
            unsupported: Vec::new(),
        };
        let mut broken = Vec::new();
        let mut unsupported: BTreeMap<String, (String, usize)> = BTreeMap::new();
        let mut note = |parser: &mut Parser<'_>, id: &str| {
            for feature in parser.unsupported.drain(..) {
                unsupported
                    .entry(feature)
                    .or_insert_with(|| (id.to_owned(), 0))
                    .1 += 1;
            }
        };

        let mut parsed_predicates = Vec::with_capacity(predicates.len());
        for (id, json) in &predicates {
            let cond = json.as_ref().map_err(Clone::clone).and_then(|v| {
                let o = object(v)?;
                parser.cond_typed(o)
            });
            note(&mut parser, id);
            parsed_predicates.push(cond.unwrap_or_else(|e| {
                broken.push(ElementError::new(names::registry::PREDICATE, id, e));
                Cond::Const(false)
            }));
        }
        // A provider that fails to parse is an arithmetic failure where it is used.
        let mut parsed_ints = Vec::with_capacity(ints.len());
        for (id, json) in ints {
            let p = json
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|v| parser.int_provider(v));
            note(&mut parser, id);
            parsed_ints.push(p.unwrap_or_else(|e| {
                broken.push(ElementError::new(
                    names::registry::CONTEXT_INT_PROVIDER,
                    id,
                    e,
                ));
                IntProvider::Unsupported
            }));
        }
        let mut parsed_floats = Vec::with_capacity(floats.len());
        for (id, json) in floats {
            let p = json
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|v| parser.float_provider(v));
            note(&mut parser, id);
            parsed_floats.push(p.unwrap_or_else(|e| {
                broken.push(ElementError::new(
                    names::registry::CONTEXT_FLOAT_PROVIDER,
                    id,
                    e,
                ));
                FloatProvider::Unsupported
            }));
        }
        let mut parsed_modifiers = Vec::with_capacity(modifiers.len());
        for (id, json) in modifiers {
            let func = json
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|v| parser.func(v));
            note(&mut parser, id);
            parsed_modifiers.push(func.unwrap_or_else(|e| {
                broken.push(ElementError::new(names::registry::ITEM_MODIFIER, id, e));
                Func {
                    condition: None,
                    kind: FuncKind::Noop,
                }
            }));
        }
        let mut parsed_tables = Vec::with_capacity(tables.len());
        let mut by_name = HashMap::with_capacity(tables.len());
        for (id, json) in tables {
            let table = json
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|v| parser.table(v));
            note(&mut parser, id);
            match table {
                Ok(table) => {
                    if let Ok(i) = u32::try_from(parsed_tables.len()) {
                        by_name.insert(Box::from(id.as_str()), i);
                        parsed_tables.push(table);
                    }
                }
                Err(e) => broken.push(ElementError::new(names::registry::LOOT_TABLE, id, e)),
            }
        }

        warn_missing(&parsed_tables, &by_name);

        let unsupported: Vec<String> = unsupported
            .into_iter()
            .map(|(feature, (first, count))| {
                let line = format!("{feature} (in {first} and {count} places in total)");
                log::warn!("loot tables: unsupported {line}");
                line
            })
            .collect();

        let by_block = blocks_by_name(&by_name);

        let predicate_json = predicates
            .into_iter()
            .filter_map(|(id, json)| Some((id, json.ok()?)))
            .collect();
        let mut tables = LootTables {
            tables: parsed_tables,
            by_name,
            by_block,
            scores_only: Box::default(),
            predicates: parsed_predicates,
            modifiers: parsed_modifiers,
            predicate_ids,
            modifier_ids,
            int_providers: parsed_ints,
            float_providers: parsed_floats,
            int_ids,
            float_ids,
            predicate_json,
            broken,
            unsupported,
            block_tags: None,
            tags,
            slot_sources: HashMap::new(),
            slot_source_tags: HashMap::new(),
        };
        tables.scores_only = tables.find_scores_only();
        tables
    }

    /// The JSON of the slot source `id` (`data/<ns>/slot_source/`).
    #[inline]
    pub fn slot_source(&self, id: &str) -> Option<&Value> {
        self.slot_sources.get(id)
    }

    /// The slot sources of the tag `tag` (without `#`), in the tag's order.
    #[inline]
    pub fn slot_source_tag(&self, tag: &str) -> Option<&[String]> {
        self.slot_source_tags.get(tag).map(Vec::as_slice)
    }
}

/// The loot table directories [`LootTables::load`] reads.
pub const LOADED_KINDS: [&str; 5] = ["blocks", "chests", "archaeology", "pots", "spawners"];

/// `Util.shuffle(list, random)`.
fn shuffle<T>(list: &mut [T], rng: &mut dyn LootRandom) {
    for i in (2..=list.len()).rev() {
        let bound = i32::try_from(i).unwrap_or(i32::MAX);
        let to = usize::try_from(rng.next_int(bound)).unwrap_or(0);
        list.swap(i - 1, to);
    }
}

/// `LootTable.shuffleAndSplitItems`: splits stacks of more than one item while there are more
/// free slots than stacks, then shuffles.
fn shuffle_and_split(result: &mut Vec<ItemStack>, available: usize, rng: &mut dyn LootRandom) {
    let mut splittable = Vec::new();
    let mut kept = Vec::with_capacity(result.len());
    for stack in result.drain(..) {
        if stack.is_empty() {
            continue;
        }
        if stack.count > 1 {
            splittable.push(stack);
        } else {
            kept.push(stack);
        }
    }
    *result = kept;
    while available.saturating_sub(result.len() + splittable.len()) > 0 && !splittable.is_empty() {
        let last = i32::try_from(splittable.len() - 1).unwrap_or(0);
        let index = usize::try_from(next_int_between(rng, 0, last)).unwrap_or(0);
        if index >= splittable.len() {
            break;
        }
        let mut stack = splittable.remove(index);
        let remove = next_int_between(rng, 1, stack.count / 2);
        let copy = stack.split(remove);
        if stack.count > 1 && rng.next_boolean() {
            splittable.push(stack);
        } else {
            result.push(stack);
        }
        if copy.count > 1 && rng.next_boolean() {
            splittable.push(copy);
        } else {
            result.push(copy);
        }
    }
    result.append(&mut splittable);
    shuffle(result, rng);
}

/// Adds every `*.json` below `dir` as `<prefix><relative path without .json>`.
pub fn collect_json(dir: &Path, prefix: &str, out: &mut BTreeMap<String, PathBuf>) {
    fn walk(dir: &Path, rel: &str, prefix: &str, out: &mut BTreeMap<String, PathBuf>) {
        let Ok(entries) = hybrid_datapack::files::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if entry.is_dir() {
                walk(&path, &format!("{rel}{name}/"), prefix, out);
            } else if let Some(stem) = name.strip_suffix(".json") {
                out.insert(format!("{prefix}{rel}{stem}"), path);
            }
        }
    }
    walk(dir, "", prefix, out);
}

/// Reads and parses the files of [`collect_json`].
pub fn read_files(files: &BTreeMap<String, PathBuf>) -> Vec<(String, Result<Value, String>)> {
    files
        .iter()
        .map(|(id, path)| {
            let json = hybrid_datapack::files::read(path)
                .map_err(|e| format!("{}: {e}", path.display()))
                .and_then(|bytes| {
                    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
                });
            (id.clone(), json)
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The typed representation.

impl Table {
    /// Adds the names of referenced tables that are not loaded.
    fn missing_references(&self, loaded: &HashMap<Box<str>, u32>, out: &mut Vec<String>) {
        fn entry(e: &Entry, loaded: &HashMap<Box<str>, u32>, out: &mut Vec<String>) {
            match &e.kind {
                EntryKind::Tables { tables, .. } => {
                    for t in tables {
                        match t {
                            TableRef::Named(name) if !loaded.contains_key(name) => {
                                out.push(name.to_string());
                            }
                            TableRef::Named(_) => {}
                            TableRef::Inline(table) => table.missing_references(loaded, out),
                        }
                    }
                }
                EntryKind::Alternatives(children)
                | EntryKind::Sequence(children)
                | EntryKind::Group(children) => {
                    for c in children {
                        entry(c, loaded, out);
                    }
                }
                _ => {}
            }
        }
        for pool in &self.pools {
            for e in &pool.entries {
                entry(e, loaded, out);
            }
        }
    }
}

/// The smelting result of the items mob loot smelts (`furnace_smelt` without recipes).
pub(super) fn smelted(item: u16) -> Option<u16> {
    const PAIRS: [(&str, &str); 8] = [
        (names::item::BEEF, names::item::COOKED_BEEF),
        (names::item::PORKCHOP, names::item::COOKED_PORKCHOP),
        (names::item::CHICKEN, names::item::COOKED_CHICKEN),
        (names::item::MUTTON, names::item::COOKED_MUTTON),
        (names::item::RABBIT, names::item::COOKED_RABBIT),
        (names::item::COD, names::item::COOKED_COD),
        (names::item::SALMON, names::item::COOKED_SALMON),
        (names::item::POTATO, names::item::BAKED_POTATO),
    ];
    let name = ITEMS.get(usize::from(item))?.name;
    let cooked = PAIRS.iter().find(|(raw, _)| *raw == name)?.1;
    hybrid_data::registry::ITEM.id(cooked)
}

// ---------------------------------------------------------------------------------------------
// Parsing.

/// Logs the tables the loaded tables reference that are not loaded.
fn warn_missing(parsed_tables: &[Table], by_name: &HashMap<Box<str>, u32>) {
    let mut missing = Vec::new();
    for table in parsed_tables {
        table.missing_references(by_name, &mut missing);
    }
    missing.sort();
    missing.dedup();
    for name in &missing {
        log::warn!("loot tables: referenced table {name} is not loaded; it drops nothing");
    }
}

/// The loot table of each block (`u32::MAX`: none) by its name.
fn blocks_by_name(by_name: &HashMap<Box<str>, u32>) -> Box<[u32]> {
    BLOCKS
        .iter()
        .map(|info| {
            let (ns, path) = info
                .name
                .split_once(':')
                .unwrap_or(("minecraft", info.name));
            // `Blocks.wallVariant`: wall torches, signs, heads, banners and coral fans
            // use the table of their standing block (`overrideLootTable`).
            by_name
                .get(format!("{ns}:blocks/{path}").as_str())
                .or_else(|| {
                    path.contains("wall_").then(|| {
                        by_name.get(format!("{ns}:blocks/{}", path.replace("wall_", "")).as_str())
                    })?
                })
                .copied()
                .unwrap_or(u32::MAX)
        })
        .collect()
}
