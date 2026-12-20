//! Wire form of the command tree (`ClientboundCommandsPacket`) and of argument parsers
//! (`ArgumentTypeInfos`).

use crate::codec::{Decode, DecodeLimited, Encode, Error, Reader, Result, write_len, write_varint};
use crate::types::Identifier;
use hybrid_data::names;
use hybrid_data::registry::{
    COMMAND_ARGUMENT_TYPE, COMMAND_SUGGESTION_TYPE, CONTEXT_KEY_SET, Registry,
};

/// Node flags of the commands packet.
mod flag {
    pub const TYPE_MASK: u8 = 3;
    pub const LITERAL: u8 = 1;
    pub const ARGUMENT: u8 = 2;
    pub const EXECUTABLE: u8 = 4;
    pub const REDIRECT: u8 = 8;
    pub const CUSTOM_SUGGESTIONS: u8 = 16;
    pub const RESTRICTED: u8 = 32;
}

/// Brigadier's string argument kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StringKind {
    /// One word without spaces.
    SingleWord,
    /// A word or a quoted phrase.
    QuotablePhrase,
    /// The rest of the input.
    GreedyPhrase,
}

/// The properties an argument parser sends to the client.
#[derive(Debug, Clone, PartialEq)]
pub enum ParserProps {
    /// No properties.
    None,
    /// `minecraft:float` bounds.
    Float { min: Option<f32>, max: Option<f32> },
    /// `minecraft:double` bounds.
    Double { min: Option<f64>, max: Option<f64> },
    /// `minecraft:integer` bounds.
    Integer { min: Option<i32>, max: Option<i32> },
    /// `minecraft:long` bounds.
    Long { min: Option<i64>, max: Option<i64> },
    /// `minecraft:word`, `minecraft:quoted_string` or `minecraft:greedy_string`: the kind
    /// follows from the name, nothing is sent.
    String(StringKind),
    /// `minecraft:entity`.
    Entity { single: bool, players_only: bool },
    /// `minecraft:score_holder`.
    ScoreHolder { multiple: bool },
    /// `minecraft:time`: minimum ticks (sent as int bounds without a maximum).
    Time { min: i32 },
    /// `minecraft:vec2` and `minecraft:vec3`: whole x and z get centred.
    Vec { center: bool },
    /// Registry-bound parsers (`resource`, `resource_or_tag`, `resource_selector`).
    Registry(Identifier),
    /// Loot-context parsers (`loot_table`, `loot_predicate`, `loot_modifier`, `slot_source`,
    /// `context_*_provider`): their `minecraft:context_key_set` entry.
    Context(&'static str),
}

/// An argument parser: its name in `minecraft:command_argument_type` and its properties.
#[derive(Debug, Clone, PartialEq)]
pub struct Parser {
    /// Parser name in `minecraft:command_argument_type`, e.g. `minecraft:entity`.
    pub name: &'static str,
    /// Properties.
    pub props: ParserProps,
}

impl Parser {
    /// A parser without properties.
    pub const fn plain(name: &'static str) -> Self {
        Self {
            name,
            props: ParserProps::None,
        }
    }

    /// The string parser of a kind.
    pub const fn string(kind: StringKind) -> Self {
        Self {
            name: match kind {
                StringKind::SingleWord => names::command_argument_type::WORD,
                StringKind::QuotablePhrase => names::command_argument_type::QUOTED_STRING,
                StringKind::GreedyPhrase => names::command_argument_type::GREEDY_STRING,
            },
            props: ParserProps::String(kind),
        }
    }

    /// Wire id; a parser the registry does not know goes out as `minecraft:word`.
    fn id(&self) -> i32 {
        COMMAND_ARGUMENT_TYPE
            .id(self.name)
            .or_else(|| COMMAND_ARGUMENT_TYPE.id(names::command_argument_type::WORD))
            .map_or(0, i32::from)
    }
}

fn registry_name(registry: &Registry, id: i32) -> Option<&'static str> {
    u16::try_from(id).ok().and_then(|i| registry.name(i))
}

fn bounds_flags(min: bool, max: bool) -> u8 {
    u8::from(min) | (u8::from(max) << 1)
}

impl Encode for Parser {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(out, self.id());
        match &self.props {
            ParserProps::None | ParserProps::String(_) => {}
            ParserProps::Float { min, max } => {
                out.push(bounds_flags(min.is_some(), max.is_some()));
                min.iter().chain(max.iter()).for_each(|v| v.encode(out));
            }
            ParserProps::Double { min, max } => {
                out.push(bounds_flags(min.is_some(), max.is_some()));
                min.iter().chain(max.iter()).for_each(|v| v.encode(out));
            }
            ParserProps::Integer { min, max } => {
                out.push(bounds_flags(min.is_some(), max.is_some()));
                min.iter().chain(max.iter()).for_each(|v| v.encode(out));
            }
            ParserProps::Long { min, max } => {
                out.push(bounds_flags(min.is_some(), max.is_some()));
                min.iter().chain(max.iter()).for_each(|v| v.encode(out));
            }
            ParserProps::Entity {
                single,
                players_only,
            } => out.push(u8::from(*single) | (u8::from(*players_only) << 1)),
            ParserProps::ScoreHolder { multiple } => out.push(u8::from(*multiple)),
            ParserProps::Time { min } => {
                out.push(bounds_flags(true, false));
                min.encode(out);
            }
            ParserProps::Vec { center } => out.push(u8::from(*center)),
            ParserProps::Registry(registry) => registry.encode(out),
            ParserProps::Context(set) => {
                write_varint(out, CONTEXT_KEY_SET.id(set).map_or(0, i32::from));
            }
        }
    }
}

impl Decode for Parser {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let name = registry_name(&COMMAND_ARGUMENT_TYPE, r.varint()?)
            .ok_or(Error::Invalid("unknown argument type"))?;
        let props = match name {
            names::command_argument_type::FLOAT => {
                let f = r.u8()?;
                ParserProps::Float {
                    min: if f & 1 != 0 { Some(r.f32()?) } else { None },
                    max: if f & 2 != 0 { Some(r.f32()?) } else { None },
                }
            }
            names::command_argument_type::DOUBLE => {
                let f = r.u8()?;
                ParserProps::Double {
                    min: if f & 1 != 0 { Some(r.f64()?) } else { None },
                    max: if f & 2 != 0 { Some(r.f64()?) } else { None },
                }
            }
            names::command_argument_type::INTEGER => {
                let f = r.u8()?;
                ParserProps::Integer {
                    min: if f & 1 != 0 { Some(r.i32()?) } else { None },
                    max: if f & 2 != 0 { Some(r.i32()?) } else { None },
                }
            }
            names::command_argument_type::LONG => {
                let f = r.u8()?;
                ParserProps::Long {
                    min: if f & 1 != 0 { Some(r.i64()?) } else { None },
                    max: if f & 2 != 0 { Some(r.i64()?) } else { None },
                }
            }
            names::command_argument_type::WORD => ParserProps::String(StringKind::SingleWord),
            names::command_argument_type::QUOTED_STRING => {
                ParserProps::String(StringKind::QuotablePhrase)
            }
            names::command_argument_type::GREEDY_STRING => {
                ParserProps::String(StringKind::GreedyPhrase)
            }
            names::command_argument_type::ENTITY => {
                let f = r.u8()?;
                ParserProps::Entity {
                    single: f & 1 != 0,
                    players_only: f & 2 != 0,
                }
            }
            names::command_argument_type::SCORE_HOLDER => ParserProps::ScoreHolder {
                multiple: r.u8()? & 1 != 0,
            },
            names::command_argument_type::TIME => {
                let f = r.u8()?;
                let min = if f & 1 != 0 { r.i32()? } else { i32::MIN };
                if f & 2 != 0 {
                    r.i32()?;
                }
                ParserProps::Time { min }
            }
            names::command_argument_type::VEC2 | names::command_argument_type::VEC3 => {
                ParserProps::Vec {
                    center: r.u8()? != 0,
                }
            }
            names::command_argument_type::RESOURCE_OR_TAG
            | names::command_argument_type::RESOURCE
            | names::command_argument_type::RESOURCE_SELECTOR => {
                ParserProps::Registry(Identifier::decode(r)?)
            }
            names::registry::LOOT_TABLE
            | names::command_argument_type::LOOT_PREDICATE
            | names::command_argument_type::LOOT_MODIFIER
            | names::registry::SLOT_SOURCE
            | names::registry::CONTEXT_FLOAT_PROVIDER
            | names::registry::CONTEXT_INT_PROVIDER => ParserProps::Context(
                registry_name(&CONTEXT_KEY_SET, r.varint()?)
                    .ok_or(Error::Invalid("unknown context key set"))?,
            ),
            // A pattern and an optional error component: never sent by this server.
            names::command_argument_type::PATTERN => {
                return Err(Error::Invalid("pattern argument"));
            }
            _ => ParserProps::None,
        };
        Ok(Self { name, props })
    }
}

/// What a node is.
#[derive(Debug, Clone, PartialEq)]
pub enum NodeKind {
    /// The root.
    Root,
    /// A literal word.
    Literal(String),
    /// An argument.
    Argument {
        /// Argument name.
        name: String,
        /// Its parser.
        parser: Parser,
        /// Custom suggestions (`minecraft:command_suggestion_type`): `minecraft:ask_server`
        /// asks the server, the others the client resolves itself.
        suggestions: Option<Suggestions>,
    },
}

/// A node's custom suggestions (`SerializableCustomSuggestion`).
#[derive(Debug, Clone, PartialEq)]
pub enum Suggestions {
    /// A data-less type such as `minecraft:ask_server` or `minecraft:summonable_entities`.
    Type(&'static str),
    /// `minecraft:literal`: fixed strings.
    Literal(Vec<String>),
}

impl Suggestions {
    /// The suggestion type of a provider name; names the registry does not know ask the server.
    pub fn named(name: &str) -> Self {
        let id = COMMAND_SUGGESTION_TYPE.id(name).unwrap_or(0);
        Self::Type(
            COMMAND_SUGGESTION_TYPE
                .name(id)
                .unwrap_or(names::command_suggestion_type::ASK_SERVER),
        )
    }
}

impl Suggestions {
    /// The suggestion type's name.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Type(name) => name,
            Self::Literal(_) => names::command_suggestion_type::LITERAL,
        }
    }
}

impl Encode for Suggestions {
    fn encode(&self, out: &mut Vec<u8>) {
        write_varint(
            out,
            COMMAND_SUGGESTION_TYPE.id(self.name()).map_or(0, i32::from),
        );
        if let Self::Literal(values) = self {
            write_len(out, values.len());
            for v in values {
                v.encode(out);
            }
        }
    }
}

impl Decode for Suggestions {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let name = registry_name(&COMMAND_SUGGESTION_TYPE, r.varint()?)
            .ok_or(Error::Invalid("unknown suggestion type"))?;
        if name != names::command_suggestion_type::LITERAL {
            return Ok(Self::Type(name));
        }
        let n = r.len_prefix("literal suggestions", 1 << 16, 1)?;
        let mut values = Vec::with_capacity(n);
        for _ in 0..n {
            values.push(String::decode_limited(r, 32767)?);
        }
        Ok(Self::Literal(values))
    }
}

/// One node of the commands packet.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Kind and payload.
    pub kind: NodeKind,
    /// The command can end at this node.
    pub executable: bool,
    /// The node needs a permission (`Commands.COMMAND_NODE_INSPECTOR.isRestricted`).
    pub restricted: bool,
    /// Child node indices.
    pub children: Vec<i32>,
    /// Redirect target index.
    pub redirect: Option<i32>,
}

impl Encode for Node {
    fn encode(&self, out: &mut Vec<u8>) {
        let mut flags = match &self.kind {
            NodeKind::Root => 0,
            NodeKind::Literal(_) => flag::LITERAL,
            NodeKind::Argument { suggestions, .. } => {
                flag::ARGUMENT
                    | if suggestions.is_some() {
                        flag::CUSTOM_SUGGESTIONS
                    } else {
                        0
                    }
            }
        };
        if self.executable {
            flags |= flag::EXECUTABLE;
        }
        if self.redirect.is_some() {
            flags |= flag::REDIRECT;
        }
        if self.restricted {
            flags |= flag::RESTRICTED;
        }
        out.push(flags);
        write_len(out, self.children.len());
        for &child in &self.children {
            write_varint(out, child);
        }
        if let Some(redirect) = self.redirect {
            write_varint(out, redirect);
        }
        match &self.kind {
            NodeKind::Root => {}
            NodeKind::Literal(literal) => literal.encode(out),
            NodeKind::Argument {
                name,
                parser,
                suggestions,
            } => {
                name.encode(out);
                parser.encode(out);
                if let Some(s) = suggestions {
                    s.encode(out);
                }
            }
        }
    }
}

impl Decode for Node {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let flags = r.u8()?;
        let n = r.len_prefix("node children", 1 << 16, 1)?;
        let mut children = Vec::with_capacity(n);
        for _ in 0..n {
            children.push(r.varint()?);
        }
        let redirect = if flags & flag::REDIRECT != 0 {
            Some(r.varint()?)
        } else {
            None
        };
        let kind = match flags & flag::TYPE_MASK {
            0 => NodeKind::Root,
            flag::LITERAL => NodeKind::Literal(String::decode_limited(r, 32767)?),
            flag::ARGUMENT => NodeKind::Argument {
                name: String::decode_limited(r, 32767)?,
                parser: Parser::decode(r)?,
                suggestions: if flags & flag::CUSTOM_SUGGESTIONS != 0 {
                    Some(Suggestions::decode(r)?)
                } else {
                    None
                },
            },
            _ => return Err(Error::Invalid("command node type")),
        };
        Ok(Self {
            kind,
            executable: flags & flag::EXECUTABLE != 0,
            restricted: flags & flag::RESTRICTED != 0,
            children,
            redirect,
        })
    }
}

/// `ClientboundCommandsPacket.Entry` list plus the root index.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CommandTree {
    /// Nodes in breadth-first order.
    pub nodes: Vec<Node>,
    /// Index of the root node.
    pub root: i32,
}

impl Encode for CommandTree {
    fn encode(&self, out: &mut Vec<u8>) {
        write_len(out, self.nodes.len());
        for node in &self.nodes {
            node.encode(out);
        }
        write_varint(out, self.root);
    }
}

impl Decode for CommandTree {
    fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let n = r.len_prefix("command nodes", 1 << 16, 2)?;
        let mut nodes = Vec::with_capacity(n);
        for _ in 0..n {
            nodes.push(Node::decode(r)?);
        }
        Ok(Self {
            nodes,
            root: r.varint()?,
        })
    }
}
