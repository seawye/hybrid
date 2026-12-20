//! Text components with server-side contents resolved for a command source (Vanilla's
//! `ComponentUtils.resolve` with a `ResolutionContext`): entity selectors, scores and NBT.

use hybrid_command::error::CommandError;
use hybrid_command::reader::StringReader;
use hybrid_command::selector::{Filter, Order, SelectorParser};
use hybrid_data::registry::qualify;
use hybrid_game::scoreboard::NumberFormat;
use hybrid_nbt::Tag;
use hybrid_protocol::text::{Arg, Component, Content, HoverEvent, NbtSource, Style};

use super::Env;
use super::exec::format_list;
use super::select::{self, Target};
use super::source::CommandSource;

/// `ResolutionContext`'s default depth limit; deeper parts are copied.
const DEPTH_LIMIT: u32 = 100;
/// `DEFAULT_RESOLVED_COMPONENT_LIMIT`: NBT contents resolved per component.
const NBT_LIMIT: u32 = 65_536;

struct Context<'a, 'e> {
    env: &'a Env<'e>,
    source: &'a CommandSource,
    /// `defaultScoreboardEntity`: the score holder of `*` in score contents.
    holder: Option<String>,
    nbt_count: u32,
    /// Whether the result may differ when resolved again as it is: a selector that draws
    /// random numbers (`sort=random`, `predicate=`) or NBT contents took part.
    varies: bool,
}

/// `ComponentUtils.resolve` with `withSource(source)` and, when given, `withEntityOverride`.
pub fn resolve(
    env: &Env<'_>,
    source: &CommandSource,
    component: &Component,
    entity: Option<&Target>,
) -> Result<Component, CommandError> {
    resolve_once(env, source, component, entity).0
}

/// [`resolve`], and whether resolving it again right away could give another result (else
/// a second resolution in the same state is the same component).
pub fn resolve_once(
    env: &Env<'_>,
    source: &CommandSource,
    component: &Component,
    entity: Option<&Target>,
) -> (Result<Component, CommandError>, bool) {
    let holder = match entity {
        Some(t) => Some(t.score_name()),
        None => source.entity.as_ref().map(|e| {
            if e.is_player() {
                e.name.clone()
            } else {
                hybrid_protocol::types::Uuid(e.uuid).to_string()
            }
        }),
    };
    let mut ctx = Context {
        env,
        source,
        holder,
        nbt_count: 0,
        varies: false,
    };
    let resolved = ctx.resolve(env.level.game_data(), component, 0);
    (resolved, ctx.varies)
}

/// Whether resolving `component` gives it back unchanged: no part of it has server-side
/// contents (selectors, scores, NBT) where [`resolve`] looks.
pub fn is_static(component: &Component) -> bool {
    let contents = match &component.content {
        Content::Selector { .. } | Content::Score { .. } | Content::Nbt { .. } => false,
        Content::Translatable { args, .. } => args.iter().all(|a| match a {
            Arg::Component(c) => is_static(c),
            _ => true,
        }),
        _ => true,
    };
    let hover = match component.style.hover_event.as_deref() {
        Some(HoverEvent::ShowText(text)) => is_static(text),
        _ => true,
    };
    contents && hover && component.extra.iter().all(is_static)
}

/// `Style.applyTo`: the attributes of `over`, the others of `under`.
fn apply_to(over: &Style, under: &Style) -> Style {
    Style {
        color: over.color.or(under.color),
        shadow_color: over.shadow_color.or(under.shadow_color),
        bold: over.bold.or(under.bold),
        italic: over.italic.or(under.italic),
        underlined: over.underlined.or(under.underlined),
        strikethrough: over.strikethrough.or(under.strikethrough),
        obfuscated: over.obfuscated.or(under.obfuscated),
        click_event: over
            .click_event
            .clone()
            .or_else(|| under.click_event.clone()),
        hover_event: over
            .hover_event
            .clone()
            .or_else(|| under.hover_event.clone()),
        insertion: over.insertion.clone().or_else(|| under.insertion.clone()),
        font: over.font.clone().or_else(|| under.font.clone()),
    }
}

impl Context<'_, '_> {
    fn resolve(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        component: &Component,
        depth: u32,
    ) -> Result<Component, CommandError> {
        if depth > DEPTH_LIMIT {
            return Ok(component.clone());
        }
        let inner = depth.saturating_add(1);
        let mut out = self.contents(game_data, &component.content, inner)?;
        for sibling in &component.extra {
            let resolved = self.resolve(game_data, sibling, inner)?;
            out.extra.push(resolved);
        }
        let mut style = component.style.clone();
        if let Some(hover) = style.hover_event.as_deref()
            && let HoverEvent::ShowText(text) = hover
        {
            let text = self.resolve(game_data, text, inner)?;
            style.hover_event = Some(Box::new(HoverEvent::ShowText(text)));
        }
        out.style = apply_to(&style, &out.style);
        Ok(out)
    }

    fn separator(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        separator: Option<&Component>,
        depth: u32,
    ) -> Result<Option<Component>, CommandError> {
        separator
            .map(|s| self.resolve(game_data, s, depth))
            .transpose()
    }

    /// `ComponentContents.resolve`.
    fn contents(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        content: &Content,
        depth: u32,
    ) -> Result<Component, CommandError> {
        match content {
            Content::Translatable {
                key,
                fallback,
                args,
            } => {
                let mut resolved = Vec::with_capacity(args.len());
                for arg in args {
                    resolved.push(match arg {
                        Arg::Component(c) => Arg::from(self.resolve(game_data, c, depth)?),
                        other => other.clone(),
                    });
                }
                Ok(Component::new(Content::Translatable {
                    key: key.clone(),
                    fallback: fallback.clone(),
                    args: resolved,
                }))
            }
            Content::Selector { pattern, separator } => {
                let separator = self.separator(game_data, separator.as_deref(), depth)?;
                let names = self
                    .select(pattern)?
                    .iter()
                    .map(|t| t.display(self.env.global))
                    .collect();
                Ok(join(names, separator))
            }
            Content::Score { name, objective } => self.score(name, objective),
            Content::Nbt {
                path,
                interpret,
                plain,
                separator,
                source,
            } => self.nbt(
                game_data,
                path,
                (*interpret, *plain),
                separator.as_deref(),
                source,
                depth,
            ),
            other => Ok(Component::new(other.clone())),
        }
    }

    /// The entities of a selector pattern (`EntitySelector.findEntities`).
    fn select(&mut self, pattern: &str) -> Result<Vec<Target>, CommandError> {
        let commands = self.env.global.systems.commands();
        let limits = commands.limits();
        let mut reader = StringReader::new(pattern);
        let selector = SelectorParser::new(&mut reader, true, limits).parse()?;
        if selector.order == Order::Random
            || selector
                .filters
                .iter()
                .any(|f| matches!(f, Filter::Predicate { .. }))
        {
            self.varies = true;
        }
        select::optional(self.env, self.source, &selector)
    }

    /// `ScoreContents.resolve`.
    fn score(&mut self, name: &str, objective: &str) -> Result<Component, CommandError> {
        let holder = if name.starts_with('@') {
            let found = self.select(name)?;
            match found.as_slice() {
                [] => name.to_owned(),
                [one] => one.score_name(),
                _ => return Err(CommandError::new("argument.entity.toomany", vec![])),
            }
        } else if name == "*" {
            self.holder.clone().unwrap_or_else(|| name.to_owned())
        } else {
            name.to_owned()
        };
        let board = self.env.global.systems.game.scoreboard();
        let Some(objective) = board.objective(objective) else {
            return Ok(Component::empty());
        };
        let Some(score) = board.score(&holder, &objective.name) else {
            return Ok(Component::empty());
        };
        // `ReadOnlyScoreInfo.formatValue(objective.numberFormatOrDefault(NO_STYLE))`.
        let format = score
            .number_format
            .as_ref()
            .or(objective.number_format.as_ref());
        Ok(match format {
            Some(NumberFormat::Blank) => Component::empty(),
            Some(NumberFormat::Fixed(c)) => (**c).clone(),
            Some(NumberFormat::Styled(style)) => {
                Component::text(score.value.to_string()).style((**style).clone())
            }
            None => Component::text(score.value.to_string()),
        })
    }

    /// `NbtContents.resolve` for storage and entities; values are shown like `/data get`
    /// (`TextComponentTagVisitor`), uncoloured when `plain`.
    fn nbt(
        &mut self,
        game_data: Option<&hybrid_gamedata::GameData>,
        path: &str,
        (interpret, plain): (bool, bool),
        separator: Option<&Component>,
        source: &NbtSource,
        depth: u32,
    ) -> Result<Component, CommandError> {
        self.varies = true;
        if self.nbt_count > NBT_LIMIT {
            return Ok(Component::empty());
        }
        self.nbt_count = self.nbt_count.saturating_add(1);
        let commands = self.env.global.systems.commands();
        let limits = commands.limits();
        let Ok(path) = hybrid_command::nbt_path::parse(&mut StringReader::new(path), limits)
        else {
            return Ok(Component::empty());
        };
        let roots: Vec<Tag> = match source {
            NbtSource::Storage(id) => {
                let storage = self.env.global.systems.game.storage();
                vec![Tag::Compound(
                    storage.get(&qualify(id)).cloned().unwrap_or_default(),
                )]
            }
            NbtSource::Entity(pattern) => self
                .select(pattern)?
                .iter()
                .filter_map(|t| t.entity)
                .filter_map(|id| super::data::entity_nbt(game_data, &self.env.level.entities, id))
                .map(Tag::Compound)
                .collect(),
            // Block entity data is not readable by commands yet.
            NbtSource::Block(_) => Vec::new(),
        };
        let values: Vec<Tag> = roots
            .iter()
            .filter_map(|root| super::nbt_ops::get(&path, root).ok())
            .flatten()
            .collect();
        let separator = self
            .separator(game_data, separator, depth)?
            .unwrap_or_else(|| Component::text(", "));
        let mut parts = Vec::with_capacity(values.len());
        for value in &values {
            if interpret {
                if let Ok(c) = Component::try_from_nbt(value) {
                    parts.push(self.resolve(game_data, &c, depth)?);
                }
            } else {
                parts.push(super::data_cmd::tag_text(value, !plain));
            }
        }
        Ok(join(parts, Some(separator)))
    }
}

/// `ComponentUtils.formatList` with an optional separator (default: gray `, `).
fn join(parts: Vec<Component>, separator: Option<Component>) -> Component {
    let Some(separator) = separator else {
        return format_list(parts);
    };
    let mut parts = parts.into_iter();
    let Some(first) = parts.next() else {
        return Component::empty();
    };
    let mut rest = parts.peekable();
    if rest.peek().is_none() {
        return first;
    }
    let mut out = Component::empty().append(first);
    for part in rest {
        out = out.append(separator.clone()).append(part);
    }
    out
}
