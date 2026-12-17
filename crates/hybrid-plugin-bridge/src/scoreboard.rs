//! `hybrid.scoreboard` for plugins: objectives, scores and teams of the main
//! scoreboard. Each change works like the `/scoreboard` or `/team` command that does the same,
//! without its feedback, and is sent to the players.

use hybrid_abi::scoreboard::{
    ObjectiveInfo, ScoreInfo, TeamInfo, display_slot, number_format, render_type, team_option,
};
use hybrid_abi::{Items, Str};
use hybrid_game::scoreboard::{
    COLOR_NAMES, CollisionRule, CriteriaKind, NumberFormat, Objective, RenderType, Scoreboard,
    Team, Visibility,
};
use hybrid_plugin_host::Text;
use hybrid_plugin_host::api::{Caller, Error, Result, ScoreboardGlobal};
use hybrid_protocol::text::Component;

use super::{Services, component};
use crate::PluginFrame;

/// Runs `f` on the main scoreboard and sends what changed.
fn with_board<R>(
    global: &dyn PluginFrame,
    f: impl FnOnce(&mut Scoreboard) -> Result<R>,
) -> Result<R> {
    let result = f(&mut global.parts().systems.game.scoreboard());
    hybrid_command_exec::scoreboard::flush(&global.parts());
    result
}

/// A name of an objective, holder or team.
pub(super) fn name(s: &str) -> Result<&str> {
    if s.is_empty() || s.len() > 32767 {
        return Err(Error::invalid("a name is empty or too long"));
    }
    Ok(s)
}

/// A text component from a plugin's JSON or a plain text.
pub(super) fn json_or_text(value: &str) -> Component {
    match serde_json::from_str::<serde_json::Value>(value) {
        Ok(v) if v.is_object() || v.is_array() || v.is_string() => Component::from_json(&v),
        _ => Component::text(value),
    }
}

/// `/scoreboard objectives add <name> <criterion> <display>`.
pub(super) fn objective_add(
    global: &dyn PluginFrame,
    objective: &str,
    criterion: &str,
    display: Component,
) -> Result<()> {
    let (objective, criterion) = (name(objective)?, name(criterion)?);
    let criteria =
        CriteriaKind::by_name(criterion).ok_or_else(|| Error::invalid("unknown criterion"))?;
    with_board(global, |board| {
        if objective.contains(' ') || board.objective(objective).is_some() {
            return Err(Error::invalid(
                "the objective exists or its name has a space",
            ));
        }
        board.add_objective(Objective {
            name: objective.to_owned(),
            render_type: criteria.default_render_type(),
            criteria,
            display_name: display,
            display_auto_update: false,
            number_format: None,
        });
        Ok(())
    })
}

/// `/scoreboard objectives remove <name>`.
pub(super) fn objective_remove(global: &dyn PluginFrame, objective: &str) -> Result<()> {
    let objective = name(objective)?;
    with_board(global, |board| {
        if board.remove_objective(objective) {
            Ok(())
        } else {
            Err(Error::not_found("no such objective"))
        }
    })
}

/// `/scoreboard objectives setdisplay <slot> [<objective>]`.
pub(super) fn objective_display(
    global: &dyn PluginFrame,
    slot: u32,
    objective: Option<&str>,
) -> Result<()> {
    let slot = u8::try_from(slot)
        .ok()
        .filter(|s| u32::from(*s) < display_slot::SIDEBAR_TEAM_BLACK + 16)
        .ok_or_else(|| Error::invalid("unknown display slot"))?;
    with_board(global, |board| {
        if objective.is_some_and(|o| board.objective(o).is_none()) {
            return Err(Error::not_found("no such objective"));
        }
        board.set_display(slot, objective);
        Ok(())
    })
}

/// A holder's score in an objective.
pub(super) fn score(global: &dyn PluginFrame, objective: &str, holder: &str) -> Result<i32> {
    let (objective, holder) = (name(objective)?, name(holder)?);
    with_board(global, |board| {
        if board.objective(objective).is_none() {
            return Err(Error::not_found("no such objective"));
        }
        board
            .score(holder, objective)
            .map(|s| s.value)
            .ok_or_else(|| Error::not_found("the holder has no score"))
    })
}

/// `/scoreboard players set <holder> <objective> <value>`.
pub(super) fn score_set(
    global: &dyn PluginFrame,
    objective: &str,
    holder: &str,
    value: i32,
) -> Result<()> {
    let (objective, holder) = (name(objective)?, name(holder)?);
    with_board(global, |board| {
        if board
            .objective(objective)
            .is_some_and(|o| o.criteria.is_read_only())
        {
            return Err(Error::invalid("the objective is read-only"));
        }
        if board.set_score(holder, objective, value, None) {
            Ok(())
        } else {
            Err(Error::not_found("no such objective"))
        }
    })
}

/// `/scoreboard players reset <holder> [<objective>]`.
pub(super) fn score_reset(
    global: &dyn PluginFrame,
    objective: Option<&str>,
    holder: &str,
) -> Result<()> {
    let holder = name(holder)?;
    with_board(global, |board| {
        match objective {
            Some(o) => board.reset_score(holder, o),
            None => board.reset_all(holder),
        };
        Ok(())
    })
}

/// `/team add <name>`.
pub(super) fn team_add(global: &dyn PluginFrame, team: &str) -> Result<()> {
    let team = name(team)?;
    with_board(global, |board| {
        if team.contains(' ') || !board.add_team(team) {
            return Err(Error::invalid("the team exists or its name has a space"));
        }
        Ok(())
    })
}

/// `/team remove <name>`.
pub(super) fn team_remove(global: &dyn PluginFrame, team: &str) -> Result<()> {
    let team = name(team)?;
    with_board(global, |board| {
        if board.remove_team(team) {
            Ok(())
        } else {
            Err(Error::not_found("no such team"))
        }
    })
}

/// `/team join <team> <holder>`.
pub(super) fn team_join(global: &dyn PluginFrame, team: &str, holder: &str) -> Result<()> {
    let (team, holder) = (name(team)?, name(holder)?);
    with_board(global, |board| {
        if board.team(team).is_none() {
            return Err(Error::not_found("no such team"));
        }
        board.join_team(holder, team);
        Ok(())
    })
}

/// `/team leave <holder>`.
pub(super) fn team_leave(global: &dyn PluginFrame, holder: &str) -> Result<()> {
    let holder = name(holder)?;
    with_board(global, |board| {
        board.leave_team(holder);
        Ok(())
    })
}

/// `/team modify <team> <option> <value>`, the option by its `/team modify` name.
pub(super) fn team_modify(
    global: &dyn PluginFrame,
    team: &str,
    option: &str,
    value: &str,
) -> Result<()> {
    let team = name(team)?;
    with_board(global, |board| {
        let mut changed = board
            .team(team)
            .cloned()
            .ok_or_else(|| Error::not_found("no such team"))?;
        modify_team(&mut changed, option, value)?;
        board.modify_team(team, |t| *t = changed);
        Ok(())
    })
}

/// The team of a holder.
pub(super) fn team_of(global: &dyn PluginFrame, holder: &str) -> Result<String> {
    let holder = name(holder)?;
    with_board(global, |board| {
        board
            .team_of(holder)
            .map(|t| t.name.clone())
            .ok_or_else(|| Error::not_found("the holder is in no team"))
    })
}

/// The `/team modify` name of a [`team_option`].
fn option_name(option: u32) -> Result<&'static str> {
    Ok(match option {
        team_option::DISPLAY_NAME => "displayName",
        team_option::COLOR => "color",
        team_option::PREFIX => "prefix",
        team_option::SUFFIX => "suffix",
        team_option::FRIENDLY_FIRE => "friendlyFire",
        team_option::SEE_FRIENDLY_INVISIBLES => "seeFriendlyInvisibles",
        team_option::NAMETAG_VISIBILITY => "nametagVisibility",
        team_option::DEATH_MESSAGE_VISIBILITY => "deathMessageVisibility",
        team_option::COLLISION_RULE => "collisionRule",
        _ => return Err(Error::invalid("unknown team option")),
    })
}

/// Changes a team option by its `/team modify` name.
pub(super) fn modify_team(team: &mut Team, option: &str, value: &str) -> Result<()> {
    let invalid = || Error::invalid("invalid value for the team option");
    let visibility = |v: &str| {
        Visibility::ALL
            .into_iter()
            .find(|x| x.name() == v)
            .ok_or_else(invalid)
    };
    let flag = |v: &str| match v {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(invalid()),
    };
    match option {
        "displayName" => team.display_name = json_or_text(value),
        "prefix" => team.prefix = json_or_text(value),
        "suffix" => team.suffix = json_or_text(value),
        "color" => {
            team.color = match value {
                "reset" => None,
                v => Some(
                    COLOR_NAMES
                        .iter()
                        .position(|c| *c == v)
                        .and_then(|i| u8::try_from(i).ok())
                        .ok_or_else(invalid)?,
                ),
            };
        }
        "friendlyFire" => team.allow_friendly_fire = flag(value)?,
        "seeFriendlyInvisibles" => team.see_friendly_invisibles = flag(value)?,
        "nametagVisibility" => team.nametag_visibility = visibility(value)?,
        "deathMessageVisibility" => team.death_message_visibility = visibility(value)?,
        "collisionRule" => {
            team.collision_rule = CollisionRule::ALL
                .into_iter()
                .find(|x| x.name() == value)
                .ok_or_else(invalid)?;
        }
        _ => return Err(Error::invalid("unknown team option")),
    }
    Ok(())
}

/// A number format from its kind and value (JSON text); `None` for [`number_format::NONE`].
pub(super) fn format_of(kind: u32, value: Text<'_>) -> Result<Option<NumberFormat>> {
    Ok(match kind {
        number_format::NONE => None,
        number_format::BLANK => Some(NumberFormat::Blank),
        number_format::STYLED => Some(NumberFormat::Styled(Box::new(component(value).style))),
        number_format::FIXED => Some(NumberFormat::Fixed(Box::new(component(value)))),
        _ => return Err(Error::invalid("unknown number format")),
    })
}

/// A number format's kind and value as JSON text.
fn format_parts(format: Option<&NumberFormat>) -> (u32, String) {
    match format {
        None => (number_format::NONE, String::new()),
        Some(NumberFormat::Blank) => (number_format::BLANK, String::new()),
        Some(NumberFormat::Styled(style)) => {
            let mut text = Component::text("");
            text.style = (**style).clone();
            (number_format::STYLED, text.to_json_string())
        }
        Some(NumberFormat::Fixed(c)) => (number_format::FIXED, c.to_json_string()),
    }
}

/// An existing objective's name.
fn existing(board: &Scoreboard, objective: &str) -> Result<String> {
    board
        .objective(name(objective)?)
        .map(|o| o.name.clone())
        .ok_or_else(|| Error::not_found("no such objective"))
}

impl ScoreboardGlobal for Services {
    fn objective_add(
        &self,
        _caller: &Caller<'_>,
        objective: &str,
        criterion: &str,
        display: Text<'_>,
    ) -> Result<()> {
        objective_add(&*self.live()?, objective, criterion, component(display))
    }

    fn objective_remove(&self, _caller: &Caller<'_>, objective: &str) -> Result<()> {
        objective_remove(&*self.live()?, objective)
    }

    fn objective_display(&self, _caller: &Caller<'_>, slot: u32, objective: &str) -> Result<()> {
        let objective = (!objective.is_empty()).then_some(objective);
        objective_display(&*self.live()?, slot, objective)
    }

    fn score(&self, _caller: &Caller<'_>, objective: &str, holder: &str) -> Result<i32> {
        score(&*self.live()?, objective, holder)
    }

    fn score_set(
        &self,
        _caller: &Caller<'_>,
        objective: &str,
        holder: &str,
        value: i32,
    ) -> Result<()> {
        score_set(&*self.live()?, objective, holder, value)
    }

    fn score_reset(&self, _caller: &Caller<'_>, objective: &str, holder: &str) -> Result<()> {
        let objective = (!objective.is_empty()).then_some(objective);
        score_reset(&*self.live()?, objective, holder)
    }

    fn team_add(&self, _caller: &Caller<'_>, team: &str) -> Result<()> {
        team_add(&*self.live()?, team)
    }

    fn team_remove(&self, _caller: &Caller<'_>, team: &str) -> Result<()> {
        team_remove(&*self.live()?, team)
    }

    fn team_join(&self, _caller: &Caller<'_>, team: &str, holder: &str) -> Result<()> {
        team_join(&*self.live()?, team, holder)
    }

    fn team_leave(&self, _caller: &Caller<'_>, holder: &str) -> Result<()> {
        team_leave(&*self.live()?, holder)
    }

    fn team_set(&self, _caller: &Caller<'_>, team: &str, option: u32, value: &str) -> Result<()> {
        team_modify(&*self.live()?, team, option_name(option)?, value)
    }

    fn team_of(&self, _caller: &Caller<'_>, holder: &str) -> Result<String> {
        team_of(&*self.live()?, holder)
    }

    fn teams(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&Str)) -> Result<()> {
        let global = self.live()?;
        // Copied before the plugin's sink runs: it may call back into the scoreboard.
        let names: Vec<String> = global
            .parts()
            .systems
            .game
            .scoreboard()
            .teams()
            .map(|t| t.name.clone())
            .collect();
        for team in &names {
            out(&Str::new(team));
        }
        Ok(())
    }

    fn team(&self, _caller: &Caller<'_>, team: &str, out: &mut dyn FnMut(&TeamInfo)) -> Result<()> {
        let global = self.live()?;
        // Copied before the plugin's sink runs: it may call back into the scoreboard.
        let (team_name, texts, color, flags, rules, players) = {
            let board = global.parts().systems.game.scoreboard();
            let team = board
                .team(name(team)?)
                .ok_or_else(|| Error::not_found("no such team"))?;
            let texts =
                [&team.display_name, &team.prefix, &team.suffix].map(|t| t.to_json().to_string());
            let color = team
                .color
                .and_then(|c| COLOR_NAMES.get(usize::from(c)).copied())
                .unwrap_or("reset");
            let flags = [team.allow_friendly_fire, team.see_friendly_invisibles].map(u32::from);
            let rules = [
                team.nametag_visibility.name().to_string(),
                team.death_message_visibility.name().to_string(),
                team.collision_rule.name().to_string(),
            ];
            let players: Vec<String> = team.players.iter().map(ToString::to_string).collect();
            (team.name.clone(), texts, color, flags, rules, players)
        };
        let members: Vec<Str> = players.iter().map(|p| Str::new(p)).collect();
        out(&TeamInfo {
            size: hybrid_abi::size_of::<TeamInfo>(),
            name: Str::new(&team_name),
            display_name: Str::new(&texts[0]),
            prefix: Str::new(&texts[1]),
            suffix: Str::new(&texts[2]),
            color: Str::new(color),
            friendly_fire: flags[0],
            see_friendly_invisibles: flags[1],
            nametag_visibility: Str::new(&rules[0]),
            death_message_visibility: Str::new(&rules[1]),
            collision_rule: Str::new(&rules[2]),
            members: Items::new(&members),
        });
        Ok(())
    }

    fn objectives(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&ObjectiveInfo)) -> Result<()> {
        let global = self.live()?;
        // Copied before the plugin's sink runs: it may call back into the scoreboard.
        let objectives: Vec<_> = {
            let board = global.parts().systems.game.scoreboard();
            board
                .objectives()
                .map(|o| {
                    let (format, value) = format_parts(o.number_format.as_ref());
                    let render = match o.render_type {
                        RenderType::Integer => render_type::INTEGER,
                        RenderType::Hearts => render_type::HEARTS,
                    };
                    let slots: Vec<u32> =
                        board.slots_of(&o.name).into_iter().map(u32::from).collect();
                    let texts = [
                        o.name.clone(),
                        o.criteria.name(),
                        o.display_name.to_json_string(),
                        value,
                    ];
                    (texts, render, format, slots)
                })
                .collect()
        };
        for (texts, render, format, slots) in &objectives {
            out(&ObjectiveInfo {
                size: hybrid_abi::size_of::<ObjectiveInfo>(),
                name: Str::new(&texts[0]),
                criterion: Str::new(&texts[1]),
                display: Str::new(&texts[2]),
                render_type: *render,
                number_format: *format,
                format_value: Str::new(&texts[3]),
                slots: Items::new(slots),
            });
        }
        Ok(())
    }

    fn objective_set(
        &self,
        _caller: &Caller<'_>,
        objective: &str,
        display: Text<'_>,
        render: u32,
    ) -> Result<()> {
        let render = match render {
            render_type::INTEGER => RenderType::Integer,
            render_type::HEARTS => RenderType::Hearts,
            _ => return Err(Error::invalid("unknown render type")),
        };
        let display = component(display);
        with_board(&*self.live()?, |board| {
            let objective = existing(board, objective)?;
            board.modify_objective(&objective, |o| {
                o.display_name = display;
                o.render_type = render;
            });
            Ok(())
        })
    }

    fn objective_set_format(
        &self,
        _caller: &Caller<'_>,
        objective: &str,
        format: u32,
        value: Text<'_>,
    ) -> Result<()> {
        let format = format_of(format, value)?;
        with_board(&*self.live()?, |board| {
            let objective = existing(board, objective)?;
            board.modify_objective(&objective, |o| o.number_format = format);
            Ok(())
        })
    }

    fn scores(
        &self,
        _caller: &Caller<'_>,
        objective: &str,
        out: &mut dyn FnMut(&ScoreInfo),
    ) -> Result<()> {
        let global = self.live()?;
        // Copied before the plugin's sink runs: it may call back into the scoreboard.
        let scores: Vec<_> = {
            let board = global.parts().systems.game.scoreboard();
            let objective = existing(&board, objective)?;
            board
                .scores_in(&objective)
                .into_iter()
                .map(|(holder, score)| {
                    let display = score
                        .display
                        .as_ref()
                        .map(Component::to_json_string)
                        .unwrap_or_default();
                    let (format, value) = format_parts(score.number_format.as_ref());
                    let texts = [holder.to_string(), display, value];
                    (texts, score.value, u32::from(score.locked), format)
                })
                .collect()
        };
        for (texts, value, locked, format) in &scores {
            out(&ScoreInfo {
                size: hybrid_abi::size_of::<ScoreInfo>(),
                holder: Str::new(&texts[0]),
                value: *value,
                locked: *locked,
                display: Str::new(&texts[1]),
                number_format: *format,
                format_value: Str::new(&texts[2]),
            });
        }
        Ok(())
    }

    fn holders(&self, _caller: &Caller<'_>, out: &mut dyn FnMut(&Str)) -> Result<()> {
        let global = self.live()?;
        // Copied before the plugin's sink runs: it may call back into the scoreboard.
        let holders: Vec<String> = global
            .parts()
            .systems
            .game
            .scoreboard()
            .holders()
            .map(ToString::to_string)
            .collect();
        for holder in &holders {
            out(&Str::new(holder));
        }
        Ok(())
    }

    fn score_set_locked(
        &self,
        _caller: &Caller<'_>,
        objective: &str,
        holder: &str,
        locked: bool,
    ) -> Result<()> {
        let holder = name(holder)?;
        with_board(&*self.live()?, |board| {
            let objective = existing(board, objective)?;
            board.set_locked(holder, &objective, locked);
            Ok(())
        })
    }

    fn score_set_display(
        &self,
        _caller: &Caller<'_>,
        objective: &str,
        holder: &str,
        display: Text<'_>,
    ) -> Result<()> {
        let holder = name(holder)?;
        let display = (!display.as_str().is_empty()).then(|| component(display));
        with_board(&*self.live()?, |board| {
            let objective = existing(board, objective)?;
            board.set_score_display(holder, &objective, display);
            Ok(())
        })
    }

    fn score_set_format(
        &self,
        _caller: &Caller<'_>,
        objective: &str,
        holder: &str,
        format: u32,
        value: Text<'_>,
    ) -> Result<()> {
        let holder = name(holder)?;
        let format = format_of(format, value)?;
        with_board(&*self.live()?, |board| {
            let objective = existing(board, objective)?;
            board.set_score_format(holder, &objective, format);
            Ok(())
        })
    }
}
