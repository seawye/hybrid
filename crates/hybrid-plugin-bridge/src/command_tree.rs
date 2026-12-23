//! The plugins' command trees ([`hybrid_plugin_host::CommandTree`]) in the server's
//! Brigadier tree.

use hybrid_abi::commands::arg;
use hybrid_command::{ArgumentType, Builder, Dispatcher, StringKind, argument, literal};
use hybrid_plugin_host::{CommandNode, CommandTree};

/// Adds the plugins' trees to `dispatcher`; `key` maps a plugin command key to the
/// dispatcher's. A plugin's top-level name replaces a built-in command of that name (renamed to
/// `minecraft:<name>`), not an earlier plugin's. A plugin that runs inside another one replaces
/// no built-in command: its own one is `<plugin id>:<name>` then.
pub fn register<C: Copy>(
    dispatcher: &mut Dispatcher<C>,
    trees: &[CommandTree],
    key: impl Fn(u32) -> C,
) {
    // Names of built-in commands hosted plugins wanted: still free for the plugins after them.
    let mut left: Vec<&str> = Vec::new();
    for tree in trees {
        let name = tree.root.name.as_str();
        let mut first = tree.first_of_name;
        if let Some(at) = left.iter().position(|n| *n == name)
            && !tree.hosted
        {
            left.swap_remove(at);
            first = true;
        }
        let taken = dispatcher.child(Dispatcher::<C>::ROOT, name).is_some();
        let mut own = None;
        if tree.hosted && first && (taken || of_the_server(name)) {
            let namespaced = format!("{}:{name}", tree.plugin);
            log::warn!(
                "[{}] /{name} is a command of the server; the plugin's one is /{namespaced}",
                tree.plugin
            );
            left.push(name);
            if dispatcher
                .child(Dispatcher::<C>::ROOT, &namespaced)
                .is_some()
            {
                continue;
            }
            own = Some(namespaced);
        } else if taken {
            // Like Paper's command map: a plugin's command takes the label of a Vanilla one,
            // which stays reachable as `minecraft:<label>`; an earlier plugin's command is kept.
            let namespaced = format!("{}:{name}", hybrid_data::registry::MINECRAFT);
            if !first || !dispatcher.rename_command(name, &namespaced) {
                log::debug!(
                    "[{}] The command /{name} already exists; the plugin's one is skipped",
                    tree.plugin
                );
                continue;
            }
        }
        if let Some(bad) = unknown_registry(&tree.root) {
            log::error!(
                "[{}] The argument <{}> of /{name} names no registry clients know ({:?}); the command is skipped",
                tree.plugin,
                bad.name,
                bad.registry.as_deref().unwrap_or_default(),
            );
            continue;
        }
        dispatcher.register(match own {
            Some(name) => {
                let mut root = tree.root.clone();
                root.name = name;
                build(&root, &key)
            }
            None => build(&tree.root, &key),
        });
    }
}

/// Whether the name is in a namespace of the server's own commands.
fn of_the_server(name: &str) -> bool {
    name.split_once(':')
        .is_some_and(|(namespace, _)| matches!(namespace, "minecraft" | "bukkit"))
}

/// The registry name of a `RESOURCE` (`client`: one the client has, built-in or sent in the
/// configuration) or `RESOURCE_KEY` argument; without a namespace it is `minecraft`'s.
fn registry(name: &str, client: bool) -> Option<&'static str> {
    use hybrid_data::dynamic_registries::{SYNCHRONIZED, WORLD};
    let name = hybrid_data::registry::qualify(name);
    let name = name.as_ref();
    hybrid_data::registry::Registry::by_name(name)
        .map(|r| r.name)
        .or_else(|| SYNCHRONIZED.iter().copied().find(|r| *r == name))
        .or_else(|| {
            (!client)
                .then(|| WORLD.iter().copied().find(|r| *r == name))
                .flatten()
        })
}

/// The first node of a tree whose registry no client knows.
fn unknown_registry(node: &CommandNode) -> Option<&CommandNode> {
    let resource = match node.argument {
        Some(arg::RESOURCE) => Some(true),
        Some(arg::RESOURCE_KEY) => Some(false),
        _ => None,
    };
    if let Some(client) = resource
        && node
            .registry
            .as_deref()
            .and_then(|r| registry(r, client))
            .is_none()
    {
        return Some(node);
    }
    node.children.iter().find_map(unknown_registry)
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

fn build<C: Copy>(node: &CommandNode, key: &impl Fn(u32) -> C) -> Builder<C> {
    let mut b = match node.argument {
        None => literal(&node.name),
        Some(kind) => argument(&node.name, argument_type(node, kind)),
    };
    b = b.requires(node.level);
    if let Some(permission) = &node.permission {
        b = b.permission(leak(permission));
    }
    if let Some(command) = node.executes {
        b = b.executes(key(command));
    }
    if let Some(provider) = &node.suggests {
        b = b.suggests(leak(provider));
    }
    for child in &node.children {
        b = b.then(build(child, key));
    }
    b
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "plugin bounds are clamped to the argument's range"
)]
fn argument_type(node: &CommandNode, kind: u32) -> ArgumentType {
    let int = |v: Option<f64>| v.map(|v| v.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32);
    let entity = |single, players_only| ArgumentType::Entity {
        single,
        players_only,
    };
    match kind {
        arg::BOOL => ArgumentType::Bool,
        arg::INTEGER => ArgumentType::Integer {
            min: int(node.min),
            max: int(node.max),
        },
        arg::LONG => ArgumentType::Long {
            min: node.min.map(|v| v as i64),
            max: node.max.map(|v| v as i64),
        },
        arg::FLOAT => ArgumentType::Float {
            min: node.min.map(|v| v as f32),
            max: node.max.map(|v| v as f32),
        },
        arg::DOUBLE => ArgumentType::Double {
            min: node.min,
            max: node.max,
        },
        arg::WORD => ArgumentType::String(StringKind::SingleWord),
        arg::STRING => ArgumentType::String(StringKind::QuotablePhrase),
        arg::GREEDY_STRING => ArgumentType::String(StringKind::GreedyPhrase),
        arg::PLAYER => entity(true, true),
        arg::PLAYERS => entity(false, true),
        arg::ENTITY => entity(true, false),
        arg::ENTITIES => entity(false, false),
        arg::VEC3 => ArgumentType::Vec3 { center: true },
        arg::ROTATION => ArgumentType::Rotation,
        arg::IDENTIFIER => ArgumentType::Identifier,
        arg::BLOCK_STATE => ArgumentType::BlockState,
        arg::ITEM_STACK => ArgumentType::ItemStack,
        arg::COMPONENT => ArgumentType::Component,
        arg::NBT_COMPOUND => ArgumentType::NbtCompound,
        arg::GAME_MODE => ArgumentType::GameMode,
        arg::TIME => ArgumentType::Time { min: 0 },
        arg::UUID => ArgumentType::Uuid,
        arg::WORLD => ArgumentType::Dimension,
        arg::FINE_POSITION => ArgumentType::Vec3 { center: false },
        arg::RESOURCE | arg::RESOURCE_KEY => {
            // Checked by `unknown_registry` before the tree is built.
            let client = kind == arg::RESOURCE;
            let registry = node
                .registry
                .as_deref()
                .and_then(|r| registry(r, client))
                .unwrap_or(hybrid_data::names::registry::ITEM);
            if client {
                ArgumentType::Resource { registry }
            } else {
                ArgumentType::ResourceKey { registry }
            }
        }
        arg::NAMED_COLOR => ArgumentType::TeamColor,
        arg::HEX_COLOR => ArgumentType::HexColor,
        arg::ITEM_PREDICATE => ArgumentType::ItemPredicate,
        arg::BLOCK_PREDICATE => ArgumentType::BlockPredicate,
        arg::INTEGER_RANGE => ArgumentType::IntRange,
        arg::DOUBLE_RANGE => ArgumentType::FloatRange,
        arg::SIGNED_MESSAGE => ArgumentType::Message,
        arg::SCOREBOARD_DISPLAY_SLOT => ArgumentType::ScoreboardSlot,
        arg::OBJECTIVE_CRITERIA => ArgumentType::ObjectiveCriteria,
        arg::ANGLE => ArgumentType::Angle,
        arg::AXES => ArgumentType::Swizzle,
        arg::COLUMN_BLOCK_POS => ArgumentType::ColumnPos,
        arg::COLUMN_FINE_POSITION => ArgumentType::Vec2 { center: false },
        arg::PLAYER_PROFILES => ArgumentType::GameProfile,
        arg::TEMPLATE_MIRROR => ArgumentType::TemplateMirror,
        arg::TEMPLATE_ROTATION => ArgumentType::TemplateRotation,
        arg::HEIGHTMAP => ArgumentType::Heightmap,
        arg::ENTITY_ANCHOR => ArgumentType::EntityAnchor,
        arg::STYLE => ArgumentType::Style,
        _ => ArgumentType::BlockPos,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Op;

    impl hybrid_command::Source for Op {
        fn permission_level(&self) -> u8 {
            4
        }

        fn online_player_names(&self) -> Vec<String> {
            Vec::new()
        }
    }

    fn tree(name: &str, number: u32, first_of_name: bool) -> CommandTree {
        let node = |name: &str, argument, executes| CommandNode {
            name: name.into(),
            argument,
            min: None,
            max: None,
            level: 0,
            permission: None,
            executes,
            suggests: None,
            registry: None,
            children: Vec::new(),
        };
        let mut root = node(name, None, None);
        root.children
            .push(node("word", Some(arg::WORD), Some(number << 16 | 1)));
        CommandTree {
            plugin: "test".into(),
            first_of_name,
            hosted: false,
            root,
        }
    }

    #[test]
    fn late_trees_keep_the_nodes_of_the_old_tree() {
        let mut dispatcher = Dispatcher::<u32>::new();
        register(&mut dispatcher, &[tree("early", 0, true)], |n| n);
        let early = dispatcher.find(&["early"]);
        assert!(early.is_some());
        // A compiled function keeps the parse of the old tree (node ids into it).
        let compiled = dispatcher.parse_command("early abc", &Op).expect("parses");
        let mut next = dispatcher.clone();
        register(
            &mut next,
            &[tree("/set", 1, true), tree("worldedit:/set", 2, true)],
            |n| n,
        );
        assert_eq!(
            next.find(&["early"]),
            early,
            "existing nodes keep their ids"
        );
        let set = next.find(&["/set", "word"]).expect("/set is added");
        assert_eq!(next.node(set).and_then(|n| n.command), Some(1 << 16 | 1));
        assert!(next.find(&["worldedit:/set"]).is_some());
        assert!(
            dispatcher.find(&["/set"]).is_none(),
            "the old tree is unchanged"
        );
        for arg in compiled.args.iter() {
            assert_eq!(
                format!("{:?}", next.node(arg.node).map(|n| &n.kind)),
                format!("{:?}", dispatcher.node(arg.node).map(|n| &n.kind)),
            );
        }
        let again = next.parse_command("early abc", &Op).expect("parses");
        assert_eq!(again.command, compiled.command);
    }

    #[test]
    fn a_later_tree_of_a_taken_name_is_skipped() {
        let mut dispatcher = Dispatcher::<u32>::new();
        register(&mut dispatcher, &[tree("dup", 0, true)], |n| n);
        let mut next = dispatcher.clone();
        register(&mut next, &[tree("dup", 1, false)], |n| n);
        assert_eq!(
            next.parse_command("dup x", &Op).map(|p| p.command).ok(),
            Some(1)
        );
    }

    #[test]
    fn a_plugin_command_takes_the_label_of_a_vanilla_one() {
        let mut dispatcher = Dispatcher::<u32>::new();
        dispatcher.register(
            literal("tp")
                .then(argument("word", ArgumentType::String(StringKind::SingleWord)).executes(99)),
        );
        register(&mut dispatcher, &[tree("tp", 0, true)], |n| n);
        assert_eq!(
            dispatcher
                .parse_command("tp x", &Op)
                .map(|p| p.command)
                .ok(),
            Some(1)
        );
        assert_eq!(
            dispatcher
                .parse_command("minecraft:tp x", &Op)
                .map(|p| p.command)
                .ok(),
            Some(99)
        );
    }

    #[test]
    fn a_hosted_plugin_takes_no_name_of_a_built_in_command() {
        let mut dispatcher = Dispatcher::<u32>::new();
        dispatcher.register(
            literal("tp")
                .then(argument("word", ArgumentType::String(StringKind::SingleWord)).executes(99)),
        );
        let hosted = |name, number| CommandTree {
            plugin: "shop".into(),
            hosted: true,
            ..tree(name, number, true)
        };
        let trees = [
            hosted("tp", 0),
            hosted("minecraft:tp", 1),
            hosted("shop", 2),
        ];
        register(&mut dispatcher, &trees, |n| n);
        let command = |d: &Dispatcher<u32>, line: &str| {
            d.parse_command(line, &Op).map(|parsed| parsed.command).ok()
        };
        assert_eq!(command(&dispatcher, "tp x"), Some(99));
        assert_eq!(command(&dispatcher, "shop:tp x"), Some(1));
        assert_eq!(command(&dispatcher, "minecraft:tp x"), None);
        assert_eq!(command(&dispatcher, "shop x"), Some(2 << 16 | 1));
        // Another plugin still takes the label, though the hosted one asked first.
        let mut dispatcher = Dispatcher::<u32>::new();
        dispatcher.register(literal("tp").executes(99));
        register(
            &mut dispatcher,
            &[hosted("tp", 0), tree("tp", 1, false)],
            |n| n,
        );
        assert_eq!(command(&dispatcher, "tp x"), Some(1 << 16 | 1));
        assert_eq!(command(&dispatcher, "minecraft:tp"), Some(99));
    }
}
