//! `--log-chat`: what a player sees of the views a server keeps per player (boss bars,
//! scoreboard, teams, world border) as the vanilla client keeps them, the one-shot effects it
//! got (animations, level events, screens, ...) and the packets the vanilla client refuses or
//! warns about (`violation`). The `!view` say command prints all of it (kind `view`), sorted, so
//! that two servers' runs compare line by line; the effects and violations start anew. `!skins`
//! prints the skin the client shows for each player of its player list (kind `view`).

use std::collections::BTreeMap;

use hybrid_protocol::Decode;
use hybrid_protocol::codec::Reader;
use hybrid_protocol::ids::play::clientbound as id;
use hybrid_protocol::packets::play::clientbound::{
    Animate, BlockDestruction, BlockEntityData, BossEvent, BossEventOperation, ClearTitles,
    CommandSuggestions, CustomChatCompletions, EntityEvent, GameEvent, HurtAnimation,
    InitializeBorder, LevelEvent, MapItemData, PlayerInfoRemove, PlayerInfoUpdate, PlayerLookAt,
    RemoveMobEffect, ResetScore, ServerLinks, SetBorderCenter, SetBorderLerpSize, SetBorderSize,
    SetBorderWarningDelay, SetBorderWarningDistance, SetDisplayObjective, SetExperience, SetHealth,
    SetObjective, SetPlayerTeam, SetScore, StoreCookie, TakeItemEntity, TeamAction, TeamParameters,
    UpdateMobEffect, info_action,
};
use hybrid_protocol::packets::play::clientbound::{ObjectiveAction, ObjectiveParameters};
use hybrid_protocol::text::Component;

/// The client's view of one bot.
#[derive(Default)]
pub(crate) struct ClientView {
    /// The bot's own entity id (from the login).
    own: i32,
    bars: BTreeMap<u128, Bar>,
    objectives: BTreeMap<String, String>,
    display: BTreeMap<i32, String>,
    /// (objective, holder) -> score text.
    scores: BTreeMap<(String, String), String>,
    teams: BTreeMap<String, Team>,
    border: Option<Border>,
    /// The player list's profiles: UUID -> (name, skin URL of its `textures` property).
    players: BTreeMap<u128, (String, Option<String>)>,
    events: Vec<String>,
    violations: Vec<String>,
}

struct Bar {
    name: String,
    progress: f32,
    style: String,
    flags: String,
}

#[derive(Default)]
struct Team {
    look: String,
    members: Vec<String>,
}

#[derive(Default, Clone, Copy)]
struct Border {
    center: (f64, f64),
    size: f64,
    warning_blocks: i32,
    warning_time: i32,
}

fn text(c: &Component) -> String {
    c.plain()
}

impl ClientView {
    /// Takes in a play packet (`frame` with its id) when it belongs to a view.
    pub(crate) fn packet(&mut self, packet_id: i32, frame: &[u8]) {
        let mut r = Reader::new(frame);
        if r.varint().is_err() {
            return;
        }
        if let Err(e) = self.read(packet_id, &mut r) {
            self.violations
                .push(format!("undecodable packet {packet_id}: {e}"));
        }
    }

    fn who(&self, entity: i32) -> &'static str {
        if entity == self.own { "self" } else { "other" }
    }

    fn event(&mut self, line: String) {
        self.events.push(line);
    }

    fn read(&mut self, packet_id: i32, r: &mut Reader<'_>) -> hybrid_protocol::Result<()> {
        match packet_id {
            id::LOGIN => {
                *self = Self {
                    own: r.i32()?,
                    ..Self::default()
                };
            }
            // The level is new: the client's border is the default one until the server's.
            id::RESPAWN => self.border = None,
            // A new play session after the configuration: a new scoreboard.
            id::START_CONFIGURATION => {
                let own = self.own;
                *self = Self {
                    own,
                    ..Self::default()
                };
            }
            id::BOSS_EVENT => self.boss(BossEvent::decode(r)?),
            id::SET_OBJECTIVE => self.objective(SetObjective::decode(r)?),
            id::SET_DISPLAY_OBJECTIVE => {
                let d = SetDisplayObjective::decode(r)?;
                if d.objective.is_empty() || !self.objectives.contains_key(&d.objective) {
                    self.display.remove(&d.slot);
                } else {
                    self.display.insert(d.slot, d.objective);
                }
            }
            id::SET_SCORE => {
                let s = SetScore::decode(r)?;
                if self.objectives.contains_key(&s.objective) {
                    let shown = s.display.as_ref().map(text).unwrap_or_default();
                    self.scores
                        .insert((s.objective, s.owner), format!("{} {shown}", s.score));
                } else {
                    self.violations.push(format!(
                        "score of {} for unknown objective {}",
                        s.owner, s.objective
                    ));
                }
            }
            id::RESET_SCORE => {
                let s = ResetScore::decode(r)?;
                match s.objective {
                    Some(o) => {
                        self.scores.remove(&(o, s.owner));
                    }
                    None => self.scores.retain(|(_, h), _| *h != s.owner),
                }
            }
            id::SET_PLAYER_TEAM => self.team(SetPlayerTeam::decode(r)?),
            id::PLAYER_INFO_UPDATE => self.info(&PlayerInfoUpdate::decode(r)?),
            id::PLAYER_INFO_REMOVE => {
                for id in PlayerInfoRemove::decode(r)?.ids {
                    self.players.remove(&id.0);
                }
            }
            _ => self.border_or_event(packet_id, r)?,
        }
        Ok(())
    }

    /// The profiles of added players; a change of the listing is an effect (latency and game
    /// mode updates are timing).
    fn info(&mut self, u: &PlayerInfoUpdate) {
        if u.actions & info_action::ADD_PLAYER != 0 {
            for e in &u.entries {
                if let Some(p) = &e.profile {
                    let skin = p
                        .properties
                        .iter()
                        .find(|p| p.name == "textures")
                        .map(|p| skin_url(&p.value));
                    self.players.insert(e.id.0, (p.name.clone(), skin));
                }
            }
        } else if u.actions & info_action::UPDATE_LISTED != 0 {
            let listed: Vec<bool> = u.entries.iter().map(|e| e.listed).collect();
            self.event(format!("listed {listed:?}"));
        }
    }

    /// Prints the skins of the player list (`!skins`): `skin <name> <url>`, `none` without
    /// textures.
    pub(crate) fn print_skins(&self, bot: &str) {
        let mut lines: Vec<String> = self
            .players
            .values()
            .map(|(name, skin)| format!("skin {name} {}", skin.as_deref().unwrap_or("none")))
            .collect();
        lines.sort();
        for line in lines {
            let json = serde_json::Value::String(line).to_string();
            crate::control::log_text(bot, "view", &json, None);
        }
    }

    fn boss(&mut self, b: BossEvent) {
        let key = b.id.0;
        if let BossEventOperation::Add {
            name,
            progress,
            color,
            overlay,
            flags,
        } = b.operation
        {
            let bar = Bar {
                name: text(&name),
                progress,
                style: format!("{color:?} {overlay:?}"),
                flags: format!("{flags:?}"),
            };
            self.bars.insert(key, bar);
            return;
        }
        if matches!(b.operation, BossEventOperation::Remove) {
            self.bars.remove(&key);
            return;
        }
        let Some(bar) = self.bars.get_mut(&key) else {
            // The vanilla client fails on a change of a bar it does not have.
            self.violations
                .push(format!("boss bar change without bar: {:?}", b.operation));
            return;
        };
        match b.operation {
            BossEventOperation::UpdateProgress(p) => bar.progress = p,
            BossEventOperation::UpdateName(n) => bar.name = text(&n),
            BossEventOperation::UpdateStyle { color, overlay } => {
                bar.style = format!("{color:?} {overlay:?}");
            }
            BossEventOperation::UpdateProperties(f) => bar.flags = format!("{f:?}"),
            BossEventOperation::Add { .. } | BossEventOperation::Remove => {}
        }
    }

    fn objective(&mut self, o: SetObjective) {
        let look = |p: &ObjectiveParameters| {
            format!("'{}' render={}", text(&p.display_name), p.render_type)
        };
        match o.action {
            ObjectiveAction::Add(p) => {
                if self.objectives.contains_key(&o.name) {
                    // `Scoreboard.addObjective` throws: the client drops the connection.
                    self.violations
                        .push(format!("objective {} added twice", o.name));
                }
                self.objectives.insert(o.name, look(&p));
            }
            ObjectiveAction::Change(p) => {
                if let Some(l) = self.objectives.get_mut(&o.name) {
                    *l = look(&p);
                }
            }
            ObjectiveAction::Remove => {
                self.objectives.remove(&o.name);
                self.display.retain(|_, n| *n != o.name);
                self.scores.retain(|(obj, _), _| *obj != o.name);
            }
        }
    }

    fn team(&mut self, t: SetPlayerTeam) {
        let look = |p: &TeamParameters| {
            format!(
                "display='{}' prefix='{}' suffix='{}' color={:?} options={} nametag={} collision={}",
                text(&p.display_name),
                text(&p.prefix),
                text(&p.suffix),
                p.color,
                p.options,
                p.nametag_visibility,
                p.collision_rule
            )
        };
        if let TeamAction::Add(p, members) = &t.action {
            if self.teams.contains_key(&t.name) {
                // `Scoreboard.addPlayerTeam` throws: the client drops the connection.
                self.violations.push(format!("team {} added twice", t.name));
            }
            self.teams.insert(
                t.name.clone(),
                Team {
                    look: look(p),
                    members: Vec::new(),
                },
            );
            self.join(&t.name, members);
            return;
        }
        if !self.teams.contains_key(&t.name) {
            self.violations
                .push(format!("change of unknown team {}", t.name));
            return;
        }
        match t.action {
            TeamAction::Remove => {
                self.teams.remove(&t.name);
            }
            TeamAction::Change(p) => {
                if let Some(team) = self.teams.get_mut(&t.name) {
                    team.look = look(&p);
                }
            }
            TeamAction::Join(members) => self.join(&t.name, &members),
            TeamAction::Leave(members) => {
                let team = self.teams.entry(t.name.clone()).or_default();
                for m in members {
                    match team.members.iter().position(|x| *x == m) {
                        Some(i) => {
                            team.members.remove(i);
                        }
                        // `removePlayerFromTeam` throws.
                        None => self
                            .violations
                            .push(format!("{m} left team {} it was not in", t.name)),
                    }
                }
            }
            TeamAction::Add(..) => {}
        }
    }

    /// Members join a team; a member of another team leaves that one (`addPlayerToTeam`).
    fn join(&mut self, name: &str, members: &[String]) {
        for m in members {
            for team in self.teams.values_mut() {
                team.members.retain(|x| x != m);
            }
            if let Some(team) = self.teams.get_mut(name) {
                team.members.push(m.clone());
            }
        }
    }

    fn border_or_event(
        &mut self,
        packet_id: i32,
        r: &mut Reader<'_>,
    ) -> hybrid_protocol::Result<()> {
        let border = self.border.get_or_insert(Border {
            size: 59_999_968.0,
            warning_blocks: 5,
            warning_time: 300,
            ..Border::default()
        });
        match packet_id {
            id::INITIALIZE_BORDER => {
                let b = InitializeBorder::decode(r)?;
                *border = Border {
                    center: (b.center_x, b.center_z),
                    size: b.new_size,
                    warning_blocks: b.warning_blocks,
                    warning_time: b.warning_time,
                };
            }
            id::SET_BORDER_CENTER => {
                let b = SetBorderCenter::decode(r)?;
                border.center = (b.center_x, b.center_z);
            }
            id::SET_BORDER_SIZE => border.size = SetBorderSize::decode(r)?.size,
            id::SET_BORDER_LERP_SIZE => border.size = SetBorderLerpSize::decode(r)?.new_size,
            id::SET_BORDER_WARNING_DELAY => {
                border.warning_time = SetBorderWarningDelay::decode(r)?.warning_delay;
            }
            id::SET_BORDER_WARNING_DISTANCE => {
                border.warning_blocks = SetBorderWarningDistance::decode(r)?.warning_blocks;
            }
            _ => {
                if let Some(line) = self.one_shot(packet_id, r)? {
                    self.event(line);
                }
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines, reason = "one arm per packet")]
    fn one_shot(
        &self,
        packet_id: i32,
        r: &mut Reader<'_>,
    ) -> hybrid_protocol::Result<Option<String>> {
        Ok(Some(match packet_id {
            id::ANIMATE => {
                let a = Animate::decode(r)?;
                format!("animate {} action={}", self.who(a.entity_id), a.action)
            }
            id::HURT_ANIMATION => {
                let a = HurtAnimation::decode(r)?;
                format!("hurt {} yaw={:.1}", self.who(a.entity_id), a.yaw)
            }
            id::ENTITY_EVENT => {
                let e = EntityEvent::decode(r)?;
                format!("entity_event {} {}", self.who(e.entity_id), e.event)
            }
            id::TAKE_ITEM_ENTITY => {
                let t = TakeItemEntity::decode(r)?;
                format!("pickup by {} amount={}", self.who(t.player_id), t.amount)
            }
            id::LEVEL_EVENT => {
                let e = LevelEvent::decode(r)?;
                let p = e.pos;
                format!(
                    "level_event {} at {} {} {} data={} global={}",
                    e.event, p.x, p.y, p.z, e.data, e.global
                )
            }
            id::BLOCK_DESTRUCTION => {
                let b = BlockDestruction::decode(r)?;
                let p = b.pos;
                format!("block_damage {} {} {} stage={}", p.x, p.y, p.z, b.progress)
            }
            id::SET_HEALTH => {
                let h = SetHealth::decode(r)?;
                format!(
                    "health {:.1} food={} saturation={:.1}",
                    h.health, h.food, h.saturation
                )
            }
            id::SET_EXPERIENCE => {
                let x = SetExperience::decode(r)?;
                format!(
                    "experience {:.2} level={} total={}",
                    x.progress, x.level, x.total
                )
            }
            id::UPDATE_MOB_EFFECT => {
                let e = UpdateMobEffect::decode(r)?;
                format!(
                    "effect {} {} amplifier={} duration={} flags={}",
                    self.who(e.entity_id),
                    e.effect,
                    e.amplifier,
                    e.duration,
                    e.flags
                )
            }
            id::REMOVE_MOB_EFFECT => {
                let e = RemoveMobEffect::decode(r)?;
                format!("effect removed {} {}", self.who(e.entity_id), e.effect)
            }
            id::CLEAR_TITLES => format!("clear_titles reset={}", ClearTitles::decode(r)?.reset),
            id::GAME_EVENT => {
                let g = GameEvent::decode(r)?;
                // Only the screens: win game, demo, elder guardian.
                if !matches!(g.event, 4 | 5 | 10) {
                    return Ok(None);
                }
                format!("screen {} {:.0}", g.event, g.param)
            }
            id::PLAYER_LOOK_AT => {
                let l = PlayerLookAt::decode(r)?;
                match l.entity {
                    Some(e) => format!(
                        "look_at {} anchor={} from={}",
                        self.who(e.entity_id),
                        e.anchor,
                        l.from_anchor
                    ),
                    None => format!(
                        "look_at {:.1} {:.1} {:.1} from={}",
                        l.x, l.y, l.z, l.from_anchor
                    ),
                }
            }
            id::BLOCK_ENTITY_DATA => {
                let b = BlockEntityData::decode(r)?;
                let p = b.pos;
                format!("block_entity {} {} {} kind={}", p.x, p.y, p.z, b.kind)
            }
            id::MAP_ITEM_DATA => {
                let m = MapItemData::decode(r)?;
                let patch = m.patch.map_or_else(String::new, |p| {
                    let sum = p
                        .colors
                        .iter()
                        .fold(0u32, |h, &c| h.wrapping_mul(31).wrapping_add(u32::from(c)));
                    format!(
                        " patch {}x{} at {},{} colors={sum:08x}",
                        p.width, p.height, p.start_x, p.start_y
                    )
                });
                format!(
                    "map {} scale={} locked={} decorations={}{patch}",
                    m.map_id,
                    m.scale,
                    m.locked,
                    m.decorations.map_or(0, |d| d.len())
                )
            }
            id::COMMAND_SUGGESTIONS => {
                let s = CommandSuggestions::decode(r)?;
                let texts: Vec<String> = s
                    .suggestions
                    .iter()
                    .map(|x| match &x.tooltip {
                        Some(t) => format!("{} ({})", x.text, text(t)),
                        None => x.text.clone(),
                    })
                    .collect();
                format!("suggestions {} {} {texts:?}", s.start, s.length)
            }
            id::STORE_COOKIE => {
                let c = StoreCookie::decode(r)?;
                format!("cookie {} {:?}", c.key, c.payload.0)
            }
            id::SERVER_LINKS => {
                let l = ServerLinks::decode(r)?;
                let links: Vec<String> = l.links.iter().map(|k| k.url.clone()).collect();
                format!("links {links:?}")
            }
            id::CUSTOM_CHAT_COMPLETIONS => {
                let c = CustomChatCompletions::decode(r)?;
                format!("completions {:?} {:?}", c.action, c.entries)
            }
            _ => return Ok(None),
        }))
    }

    /// Prints the view (`!view`); the effects and violations start anew.
    pub(crate) fn print(&mut self, bot: &str) {
        let mut lines: Vec<String> = Vec::new();
        lines.extend(self.bars.values().map(|b| {
            format!(
                "bar '{}' p={:.2} {} {}",
                b.name, b.progress, b.style, b.flags
            )
        }));
        lines.extend(
            self.objectives
                .iter()
                .map(|(n, l)| format!("objective {n} {l}")),
        );
        lines.extend(self.display.iter().map(|(s, n)| format!("display {s} {n}")));
        lines.extend(
            self.scores
                .iter()
                .map(|((o, h), v)| format!("score {o} {h} = {v}")),
        );
        lines.extend(self.teams.iter().map(|(n, t)| {
            let mut members = t.members.clone();
            members.sort();
            format!("team {n} {} members={members:?}", t.look)
        }));
        if let Some(b) = self.border {
            lines.push(format!(
                "border center={:.1},{:.1} size={:.1} warning={} blocks {} ticks",
                b.center.0, b.center.1, b.size, b.warning_blocks, b.warning_time
            ));
        }
        lines.extend(self.events.drain(..).map(|e| format!("got {e}")));
        lines.extend(self.violations.drain(..).map(|v| format!("violation {v}")));
        lines.sort();
        lines.dedup();
        for line in lines {
            let json = serde_json::Value::String(line).to_string();
            crate::control::log_text(bot, "view", &json, None);
        }
    }
}

/// The skin URL of a `textures` property value (Base64 JSON); `textures without a skin` when
/// it has none.
fn skin_url(value: &str) -> String {
    let json = base64(value).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    json.as_ref()
        .and_then(|j| j.pointer("/textures/SKIN/url"))
        .and_then(serde_json::Value::as_str)
        .map_or_else(|| "textures without a skin".to_owned(), str::to_owned)
}

/// Standard Base64 (padding optional); `None` when it is not.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes().filter(|&c| c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xFF).ok()?);
        }
    }
    Some(out)
}
