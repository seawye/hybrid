//! Value form of the command tree: `{nodes: [..], root}`, a node as
//! `{type: root | literal | argument, name, parser: {type, ..properties}, suggestions,
//! executable, restricted, children, redirect}`.

use hybrid_data::names::command_argument_type as arg;
use hybrid_data::registry::{
    COMMAND_ARGUMENT_TYPE, COMMAND_SUGGESTION_TYPE, CONTEXT_KEY_SET, Registry, qualify,
};
use hybrid_nbt::Tag;

use super::{compound, get_or, kind, typed};
use crate::codec::{Error, Result};
use crate::commands::{CommandTree, Node, NodeKind, Parser, ParserProps, StringKind, Suggestions};
use crate::value::{Names, PacketValue, get, put};

/// The `&'static` name of entry `name` of `registry`.
fn entry(registry: &Registry, tag: Option<&Tag>, what: &'static str) -> Result<&'static str> {
    let name = tag.and_then(Tag::as_str).ok_or(Error::Invalid(what))?;
    registry
        .id(&qualify(name))
        .and_then(|id| registry.name(id))
        .ok_or(Error::Invalid(what))
}

impl PacketValue for Parser {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = typed(self.name);
        match &self.props {
            ParserProps::None | ParserProps::String(_) => {}
            ParserProps::Float { min, max } => {
                put(&mut c, "min", min, names);
                put(&mut c, "max", max, names);
            }
            ParserProps::Double { min, max } => {
                put(&mut c, "min", min, names);
                put(&mut c, "max", max, names);
            }
            ParserProps::Integer { min, max } => {
                put(&mut c, "min", min, names);
                put(&mut c, "max", max, names);
            }
            ParserProps::Long { min, max } => {
                put(&mut c, "min", min, names);
                put(&mut c, "max", max, names);
            }
            ParserProps::Entity {
                single,
                players_only,
            } => {
                put(&mut c, "single", single, names);
                put(&mut c, "players_only", players_only, names);
            }
            ParserProps::ScoreHolder { multiple } => put(&mut c, "multiple", multiple, names),
            ParserProps::Time { min } => put(&mut c, "min", min, names),
            ParserProps::Vec { center } => put(&mut c, "center", center, names),
            ParserProps::Registry(registry) => put(&mut c, "registry", registry, names),
            ParserProps::Context(set) => c.insert("context", *set),
        }
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let name = entry(
            &COMMAND_ARGUMENT_TYPE,
            c.get("type"),
            "unknown argument type",
        )?;
        let flag = |key| get_or(c, key, false, names);
        let props = match name {
            arg::FLOAT => ParserProps::Float {
                min: get(c, "min", "", names)?,
                max: get(c, "max", "", names)?,
            },
            arg::DOUBLE => ParserProps::Double {
                min: get(c, "min", "", names)?,
                max: get(c, "max", "", names)?,
            },
            arg::INTEGER => ParserProps::Integer {
                min: get(c, "min", "", names)?,
                max: get(c, "max", "", names)?,
            },
            arg::LONG => ParserProps::Long {
                min: get(c, "min", "", names)?,
                max: get(c, "max", "", names)?,
            },
            arg::WORD => ParserProps::String(StringKind::SingleWord),
            arg::QUOTED_STRING => ParserProps::String(StringKind::QuotablePhrase),
            arg::GREEDY_STRING => ParserProps::String(StringKind::GreedyPhrase),
            arg::ENTITY => ParserProps::Entity {
                single: flag("single")?,
                players_only: flag("players_only")?,
            },
            arg::SCORE_HOLDER => ParserProps::ScoreHolder {
                multiple: flag("multiple")?,
            },
            arg::TIME => ParserProps::Time {
                min: get_or(c, "min", 0, names)?,
            },
            arg::VEC2 | arg::VEC3 => ParserProps::Vec {
                center: flag("center")?,
            },
            arg::RESOURCE_OR_TAG | arg::RESOURCE | arg::RESOURCE_SELECTOR => {
                ParserProps::Registry(get(c, "registry", "missing field registry", names)?)
            }
            arg::PATTERN => return Err(Error::Invalid("pattern argument")),
            _ if c.get("context").is_some() => ParserProps::Context(entry(
                &CONTEXT_KEY_SET,
                c.get("context"),
                "unknown context key set",
            )?),
            _ => ParserProps::None,
        };
        Ok(Self { name, props })
    }
}

/// A suggestion type's name, or the literal suggestions as a list.
impl PacketValue for Suggestions {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        match self {
            Self::Type(name) => Tag::String((*name).to_owned()),
            Self::Literal(values) => values.to_tag(names),
        }
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        if tag.as_str().is_some() {
            return entry(
                &COMMAND_SUGGESTION_TYPE,
                Some(tag),
                "unknown suggestion type",
            )
            .map(Self::Type);
        }
        Vec::<String>::from_tag(tag, names).map(Self::Literal)
    }
}

impl PacketValue for Node {
    fn to_tag(&self, names: Names<'_>) -> Tag {
        let mut c = match &self.kind {
            NodeKind::Root => typed("root"),
            NodeKind::Literal(literal) => typed("literal").with("name", literal.as_str()),
            NodeKind::Argument {
                name,
                parser,
                suggestions,
            } => {
                let mut c = typed("argument")
                    .with("name", name.as_str())
                    .with("parser", parser.to_tag(names));
                put(&mut c, "suggestions", suggestions, names);
                c
            }
        };
        put(&mut c, "executable", &self.executable, names);
        put(&mut c, "restricted", &self.restricted, names);
        put(&mut c, "children", &self.children, names);
        put(&mut c, "redirect", &self.redirect, names);
        Tag::Compound(c)
    }

    fn from_tag(tag: &Tag, names: Names<'_>) -> Result<Self> {
        let c = compound(tag)?;
        let kind = match kind(c)? {
            "root" => NodeKind::Root,
            "literal" => NodeKind::Literal(get(c, "name", "missing field name", names)?),
            "argument" => NodeKind::Argument {
                name: get(c, "name", "missing field name", names)?,
                parser: get(c, "parser", "missing field parser", names)?,
                suggestions: get(c, "suggestions", "", names)?,
            },
            _ => return Err(Error::Invalid("command node type")),
        };
        Ok(Self {
            kind,
            executable: get_or(c, "executable", false, names)?,
            restricted: get_or(c, "restricted", false, names)?,
            children: get_or(c, "children", Vec::new(), names)?,
            redirect: get(c, "redirect", "", names)?,
        })
    }
}

crate::value_struct!(CommandTree { nodes, root });
