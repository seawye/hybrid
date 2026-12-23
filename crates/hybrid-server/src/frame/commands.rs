//! What command execution reaches of the server ([`CommandFrame`] of the [`Frame`]) and of a
//! world on its owner ([`WorldPorts`] of the [`ServerWorld`]).

use std::borrow::Cow;
use std::sync::Arc;

use hybrid_base::Vec3;
use hybrid_command::error::CommandError;
use hybrid_command::{Args, Parsed, SuggestionsBuilder};
use hybrid_command_exec::syntax::{CommandId, suggest};
use hybrid_command_exec::{
    CommandFrame, CommandSource, Env, Parts, SourceKind, SurvivalAction, UnknownCommand,
    WorldPorts, WorldTask,
};
use hybrid_game::entities::Entities;
use hybrid_game::level::Level;
use hybrid_nbt::Compound;
use hybrid_protocol::SharedPacket;
use hybrid_protocol::text::Component;
use hybrid_world::entity::EntityId;

use super::Frame;
use crate::survival::WorldSurvival;
use crate::world::{ServerWorld, WorldId};

impl Frame {
    fn link_inventory(&self, level: &Level) {
        let state = &self.global.world;
        if let Some(j) = state.level.writer().journal()
            && let Some(id) = state.dimensions.world(&level.chunks.info().dimension)
        {
            j.link(id.0);
        }
    }
}

impl CommandFrame for Frame {
    fn parts(&self) -> Parts<'_> {
        self.global.parts()
    }

    fn arc(&self) -> Arc<dyn CommandFrame> {
        self.shared()
    }

    fn queue_in_world(&self, world: WorldId, task: WorldTask) -> bool {
        self.run_in_world(world, move |w: &mut ServerWorld| task(w))
    }

    fn save_all(&self, flush: bool, then: Box<dyn FnOnce(bool) + Send>) -> bool {
        let Some(handle) = self.handle.get() else {
            return false;
        };
        handle.run_global(move |server| server.save_everything(flush, true, Some(then)));
        true
    }

    fn stop(&self) {
        Frame::stop(self);
    }

    fn take_entity(
        &self,
        level: &mut Level,
        id: EntityId,
        pos: Vec3,
        y_rot: f32,
        x_rot: f32,
    ) -> Option<Compound> {
        let nbt = ServerWorld::take_entity(level, id, pos, y_rot, x_rot)?;
        self.link_inventory(level);
        Some(nbt)
    }

    fn load_moved(&self, level: &mut Level, nbt: Compound) {
        self.link_inventory(level);
        ServerWorld::load_moved(level, nbt);
    }

    fn lend_left_level(
        &self,
        world: WorldId,
        level: &std::cell::RefCell<&mut Level>,
        f: &mut dyn FnMut(),
    ) {
        crate::world::idle::with_left_level(world.index(), level, f);
    }

    fn english(&self, text: &Component) -> String {
        self.global.edge.english(text)
    }

    fn console_text(&self, text: &Component) -> String {
        self.global.edge.console_text(text)
    }

    fn broadcasts_to_ops(&self, kind: &SourceKind) -> bool {
        match kind {
            SourceKind::Console => self.global.edge.broadcast_console_to_ops,
            SourceKind::Rcon(_) => self.global.edge.broadcast_rcon_to_ops,
            _ => false,
        }
    }

    fn broadcast_chat(
        &self,
        message: &hybrid_game::player::ChatMessage,
        chat_type: &hybrid_protocol::chat::ChatTypeBound,
        log_key: &str,
    ) {
        crate::chat::broadcast_chat(&self.global, message, chat_type, log_key);
    }

    fn broadcast_border(&self, entities: &Entities, packet: &Arc<SharedPacket>) {
        crate::border::broadcast_border_shared(&self.global, entities, packet);
    }

    fn wants_event(&self, kind: u32) -> bool {
        self.global.plugin.plugins.wants(kind)
    }

    fn fire_event(
        &self,
        world: WorldId,
        level: Option<&Level>,
        event: &mut hybrid_game::hooks::Event,
    ) {
        let Some(level) = level else {
            return crate::plugins::fire_detached(&self.global, world, event);
        };
        let wanted = hybrid_plugin_bridge::game_codes::abi_kind(event.kind);
        if self.global.plugin.plugins.wants(wanted) {
            let hooks = crate::plugins::hooks_of_world(&self.global, world);
            let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
            hooks.event_in(Some(&mut view), event);
        }
    }

    fn game_mode_change(
        &self,
        at: Option<(&Level, WorldId)>,
        player: u128,
        from: hybrid_config::GameMode,
        to: hybrid_config::GameMode,
    ) -> bool {
        let Some((level, world)) = at else {
            return crate::plugins::game_mode_change(self, None, player, from, to);
        };
        let hooks = crate::plugins::hooks_of_world(&self.global, world);
        let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
        crate::plugins::game_mode_change(self, Some(&mut view), player, from, to)
    }

    fn player_kick(&self, world: WorldId, player: u128, reason: Component) -> Option<Component> {
        let world = u32::from(world.0);
        crate::plugins::player_kick(&self.global.plugin.plugins, world, player, reason)
    }

    fn unknown_command(
        &self,
        at: Option<(&Level, WorldId)>,
        player: Option<u128>,
        command: &str,
        message: &Component,
    ) -> UnknownCommand {
        let Some((level, world)) = at else {
            return crate::plugins::unknown_command(self, None, player, command, message);
        };
        let hooks = crate::plugins::hooks_of_world(&self.global, world);
        let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
        crate::plugins::unknown_command(self, Some(&mut view), player, command, message)
    }

    fn server_command<'a>(
        &self,
        sender: u32,
        from: (&str, u64),
        command: &'a str,
    ) -> Option<Cow<'a, str>> {
        crate::plugins::server_command(self, sender, from, command)
    }

    fn block_command<'a>(
        &self,
        (level, world): (&Level, WorldId),
        (pos, minecart): (hybrid_base::Vec3, u128),
        command: &'a str,
    ) -> Option<Cow<'a, str>> {
        if !self
            .global
            .plugin
            .plugins
            .wants(hybrid_abi::events::event::BLOCK_COMMAND)
        {
            return Some(Cow::Borrowed(command));
        }
        let hooks = crate::plugins::hooks_of_world(&self.global, world);
        let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
        let at = [pos.x, pos.y, pos.z];
        crate::plugins::block_command(self, (&mut view, world), (at, minecart), command)
    }

    fn player_command(
        &self,
        level: &Level,
        world: WorldId,
        player: u128,
        name: &str,
        command: &str,
    ) -> hybrid_plugin_host::TextDecision {
        let hooks = crate::plugins::hooks_of_world(&self.global, world);
        let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
        self.global.plugin.plugins.player_command(
            hybrid_plugin_host::EventWorlds::Own(Some(&mut view)),
            player,
            name,
            command,
        )
    }

    fn plugin_command(
        &self,
        level: &Level,
        world: WorldId,
        command: u32,
        sender: &hybrid_plugin_host::Sender,
        input: &str,
        args: &[hybrid_plugin_host::Arg],
    ) -> Option<i32> {
        let hooks = crate::plugins::hooks_of_world(&self.global, world);
        let mut view = hooks.view(hybrid_game::hooks::HookWorld::of(level));
        self.global
            .plugin
            .plugins
            .execute_command(command, sender, input, args, Some(&mut view))
    }

    fn has_permission(
        &self,
        player: u128,
        node: &str,
        operator: bool,
        at: Option<hybrid_plugin_host::Location>,
    ) -> bool {
        self.global
            .plugin
            .plugins
            .has_permission_at(player, node, operator, at)
    }

    fn permission_answer(
        &self,
        player: u128,
        node: &str,
        operator: bool,
        at: Option<hybrid_plugin_host::Location>,
    ) -> Option<bool> {
        self.global
            .plugin
            .plugins
            .permission_answer_at(player, node, operator, at)
    }

    fn async_suggestions(&self) -> bool {
        self.global.plugin.plugins.async_suggestions()
    }

    fn run_in_background(&self, job: Box<dyn FnOnce() + Send>) {
        self.global.plugin.plugins.run_in_background(job);
    }

    fn tab_complete(
        &self,
        player: u128,
        line: &str,
        start: &mut u32,
        texts: &[&str],
    ) -> Option<Result<Option<String>, ()>> {
        self.global
            .plugin
            .plugins
            .tab_complete(player, line, start, texts)
    }

    fn record_command(&self, origin: &str, line: &str) {
        self.global.diagnostics.session.server_command(origin, line);
    }

    fn count_intervention(&self) {
        self.global
            .diagnostics
            .own_interventions
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    fn run_server_command(
        &self,
        parsed: &Parsed<CommandId>,
        source: &CommandSource,
        env: &mut Env<'_>,
    ) -> Result<i32, CommandError> {
        use crate::commands::plugins_cmd;
        match parsed.command {
            CommandId::Hybrid(op) => {
                crate::commands::hybrid_cmd::run(op, parsed, source, env, self)
            }
            CommandId::Plugins => Ok(plugins_cmd::plugins(source, &self.global)),
            CommandId::BukkitVersion => Ok(plugins_cmd::version(
                parsed.args.string("plugin").map(String::as_str),
                source,
                &self.global,
            )),
            CommandId::Paper(op) => crate::commands::paper_cmd::run(op, parsed, source, self),
            _ => Err(CommandError::new("command.unknown.command", vec![])),
        }
    }

    fn suggest_server(
        &self,
        provider: &str,
        source: &CommandSource,
        args: &Args,
        builder: &mut SuggestionsBuilder<'_>,
    ) -> bool {
        use crate::commands::{backup_cmd, config_cmd, plugin_manager, plugins_cmd, schedule_cmd};
        if provider.starts_with(hybrid_plugin_host::SUGGEST_PREFIX) {
            let input = builder.input().to_owned();
            let args = hybrid_command_exec::dispatch::plugin_args(None, source, args, &input)
                .unwrap_or_default();
            let (start, list) = self.global.plugin.plugins.suggest_with_rotation(
                provider,
                &source.plugin_sender(),
                &args,
                builder.remaining(),
                Some(source.rot),
            );
            // `createOffset`: the provider's suggestions replace from where it said they begin.
            let mut from = builder.offset(builder.start().saturating_add(start));
            from.suggest_matching(list.iter().map(String::as_str));
            builder.add(from);
            return true;
        }
        if provider.starts_with("hybrid.config.") {
            config_cmd::suggest(provider, &self.global, builder);
            return true;
        }
        let frame = self.shared();
        let names = match provider {
            suggest::PLUGINS => plugins_cmd::names(&self.global),
            suggest::PLUGIN_FILES => plugin_manager::files(&self.global),
            suggest::HYBRID_BACKUPS => backup_cmd::names(&frame),
            suggest::HYBRID_SCHEDULE_TASKS => schedule_cmd::names(&frame),
            suggest::HYBRID_SCHEDULE_WHEN => schedule_cmd::when_examples(false),
            suggest::HYBRID_SCHEDULE_WHEN_QUOTED => schedule_cmd::when_examples(true),
            _ => return false,
        };
        builder.suggest_matching(names.iter().map(String::as_str));
        true
    }

    fn reload_packs(&self, ids: &[String], source: &CommandSource, cause: u32) {
        crate::packs::reload(&self.global, &self.shared(), ids, source, cause);
    }

    fn with_survival(&self, level: &mut Level, dimension: &str, action: SurvivalAction<'_>) {
        WorldSurvival::with_entities(
            level,
            &self.global,
            &self.shared(),
            dimension,
            |level, entities, env, cx| action(level, entities, env, cx),
        );
    }

    fn hurt_player(
        &self,
        level: &mut Level,
        dimension: &str,
        id: EntityId,
        source: hybrid_game::survival::DamageSource,
        amount: f32,
    ) -> bool {
        WorldSurvival::hurt(
            level,
            &self.global,
            &self.shared(),
            dimension,
            id,
            source,
            amount,
        )
    }

    fn kill_player(&self, level: &mut Level, dimension: &str, id: EntityId) {
        WorldSurvival::kill(level, &self.global, &self.shared(), dimension, id);
    }

    fn settle_advancements(&self, env: &mut Env<'_>, dimension: &str) {
        crate::progress::settle(&self.global, env, dimension);
    }

    fn grant_rewards(&self, env: &mut Env<'_>, id: EntityId) {
        crate::progress::rewards_now(&self.global, env, id);
    }

    fn loot(&self) -> &dyn hybrid_game::loot::LootAccess {
        &*self.global
    }

    fn loot_access(&self) -> Arc<dyn hybrid_game::loot::LootAccess> {
        Arc::new(crate::progress::ServerLootAccess::new(&self.global))
    }
}

impl WorldPorts for ServerWorld {
    fn id(&self) -> WorldId {
        ServerWorld::id(self)
    }

    fn dimension(&self) -> &str {
        ServerWorld::dimension(self)
    }

    fn level(&self) -> &Level {
        ServerWorld::level(self)
    }

    fn level_mut(&mut self) -> &mut Level {
        ServerWorld::level_mut(self)
    }

    fn frame(&self) -> &dyn CommandFrame {
        &**ServerWorld::frame(self)
    }

    fn level_and_frame(&mut self) -> (&mut Level, &dyn CommandFrame) {
        let (level, frame) = ServerWorld::level_and_frame(self);
        (level, &**frame)
    }

    fn idle(&mut self, f: &mut dyn FnMut(&dyn CommandFrame)) {
        let frame = Arc::clone(ServerWorld::frame(self));
        crate::plugins::holding(&frame.global, self, || f(&*frame));
    }

    fn set_spawn(&mut self, at: Vec3, yaw: f32) {
        self.players.level.spawn = (at, yaw);
    }

    fn pair_added(&mut self) {
        let frame = Arc::clone(ServerWorld::frame(self));
        ServerWorld::pair_added(self, &frame.global, &frame);
    }

    fn teleport_to_world(
        &mut self,
        uuid: u128,
        world: WorldId,
        pos: Vec3,
        rotation: Option<(f32, f32)>,
        cause: Option<u32>,
    ) {
        let frame = Arc::clone(ServerWorld::frame(self));
        ServerWorld::teleport_to_world(
            self,
            &frame.global,
            &frame,
            uuid,
            world,
            pos,
            rotation,
            cause,
        );
    }
}
