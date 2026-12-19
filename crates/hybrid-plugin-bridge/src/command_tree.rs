//! The plugins' command trees ([`hybrid_plugin_host::CommandTree`]) in the server's
//! Brigadier tree.

use std::borrow::Cow;

use hybrid_abi::commands::arg;
use hybrid_command::{ArgumentType, Builder, Dispatcher, StringKind, argument, literal};
use hybrid_plugin_host::{CommandNode, CommandTree, PluginHost};

/// Adds the plugins' trees to `dispatcher`; `key` maps a plugin command key to the
/// dispatcher's. A plugin's top-level name replaces a built-in command of that name (renamed to
/// `minecraft:<name>`), not an earlier plugin's.
pub fn register<C: Copy>(
    dispatcher: &mut Dispatcher<C>,
    trees: &[CommandTree],
    key: impl Fn(u32) -> C,
) {
    for tree in trees {
        let name = &tree.root.name;
        if dispatcher.child(Dispatcher::<C>::ROOT, name).is_some() {
            // Like Paper's command map: a plugin's command takes the label of a Vanilla one,
            // which stays reachable as `minecraft:<label>`; an earlier plugin's command is kept.
            let namespaced = format!("{}:{name}", hybrid_data::registry::MINECRAFT);
            if !tree.first_of_name || !dispatcher.rename_command(name, &namespaced) {
                log::debug!(
                    "[{}] The command /{name} already exists; the plugin's one is skipped",
                    tree.plugin
                );
                continue;
            }
        }
        dispatcher.register(build(&tree.root, &key));
    }
}

/// Fires `PAPER_COMMAND_REGISTERED` for each tree when plugins listen, returning the
/// surviving trees with any valid mutated root literal applied. Callers may run this outside
/// command-tree locks before calling [`register`].
pub fn prepare_with_host<'a>(
    trees: &'a [CommandTree],
    host: &PluginHost,
) -> Cow<'a, [CommandTree]> {
    if !host.wants(hybrid_abi::events::event::PAPER_COMMAND_REGISTERED) {
        return Cow::Borrowed(trees);
    }
    let mut out = Vec::with_capacity(trees.len());
    for tree in trees {
        let label = tree.root.name.as_str();
        let command = label.split_once(':').map_or(label, |(_, cmd)| cmd);
        let raw_args = is_raw_args(&tree.root);
        let brigadier_json = node_json(&tree.root).to_string();
        match host.command_registered(command, label, &[], label, &brigadier_json, raw_args) {
            Some(Err(())) => {}
            Some(Ok(Some(new_literal))) => {
                let trimmed = new_literal.trim();
                if !trimmed.is_empty() && trimmed.len() <= 64 && !trimmed.contains(' ') {
                    let mut renamed = tree.clone();
                    trimmed.clone_into(&mut renamed.root.name);
                    out.push(renamed);
                } else {
                    out.push(tree.clone());
                }
            }
            None | Some(Ok(None)) => out.push(tree.clone()),
        }
    }
    Cow::Owned(out)
}

/// As [`register`], firing `PAPER_COMMAND_REGISTERED` through `host` when plugins listen.
/// Cancelled commands are omitted from the tree; a valid mutated `literal` renames the root
/// literal before registration.
pub fn register_with_host<C: Copy>(
    dispatcher: &mut Dispatcher<C>,
    trees: &[CommandTree],
    host: &PluginHost,
    key: impl Fn(u32) -> C,
) {
    let prepared = prepare_with_host(trees, host);
    register(dispatcher, &prepared, key);
}

fn is_raw_args(root: &CommandNode) -> bool {
    root.children.len() == 1
        && root.children[0].argument == Some(arg::GREEDY_STRING)
        && root.children[0].name == "args"
        && root.children[0].children.is_empty()
}

fn arg_type_name(kind: u32) -> &'static str {
    match kind {
        arg::BOOL => "brigadier:bool",
        arg::INTEGER => "brigadier:integer",
        arg::LONG => "brigadier:long",
        arg::FLOAT => "brigadier:float",
        arg::DOUBLE => "brigadier:double",
        arg::WORD => "brigadier:word",
        arg::STRING => "brigadier:string",
        arg::PLAYER => "minecraft:player",
        arg::PLAYERS => "minecraft:players",
        arg::BLOCK_POS => "minecraft:block_pos",
        arg::ENTITY => "minecraft:entity",
        arg::ENTITIES => "minecraft:entities",
        arg::VEC3 => "minecraft:vec3",
        arg::ROTATION => "minecraft:rotation",
        arg::IDENTIFIER => "minecraft:resource_location",
        arg::BLOCK_STATE => "minecraft:block_state",
        arg::ITEM_STACK => "minecraft:item_stack",
        arg::COMPONENT => "minecraft:component",
        arg::NBT_COMPOUND => "minecraft:nbt_compound_tag",
        arg::GAME_MODE => "minecraft:gamemode",
        arg::TIME => "minecraft:time",
        arg::UUID => "minecraft:uuid",
        _ => "brigadier:greedy_string",
    }
}

fn node_json(node: &CommandNode) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert("name".into(), serde_json::Value::from(node.name.as_str()));
    if let Some(kind) = node.argument {
        map.insert(
            "argument".into(),
            serde_json::Value::from(arg_type_name(kind)),
        );
    }
    if let Some(min) = node.min {
        map.insert("min".into(), serde_json::Value::from(min));
    }
    if let Some(max) = node.max {
        map.insert("max".into(), serde_json::Value::from(max));
    }
    map.insert("level".into(), serde_json::Value::from(node.level));
    if let Some(permission) = &node.permission {
        map.insert(
            "permission".into(),
            serde_json::Value::from(permission.as_str()),
        );
    }
    map.insert(
        "executes".into(),
        serde_json::Value::from(node.executes.is_some()),
    );
    if let Some(suggests) = &node.suggests {
        map.insert(
            "suggests".into(),
            serde_json::Value::from(suggests.as_str()),
        );
    }
    let children: Vec<serde_json::Value> = node.children.iter().map(node_json).collect();
    map.insert("children".into(), serde_json::Value::Array(children));
    serde_json::Value::Object(map)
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
            children: Vec::new(),
        };
        let mut root = node(name, None, None);
        root.children
            .push(node("word", Some(arg::WORD), Some(number << 16 | 1)));
        CommandTree {
            plugin: "test".into(),
            first_of_name,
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
    fn prepare_with_host_keeps_trees_without_listeners_and_builds_json() {
        let t = tree("custom", 3, true);
        let prepared = prepare_with_host(std::slice::from_ref(&t), &PluginHost::empty());
        assert!(matches!(prepared, Cow::Borrowed(_)));
        assert_eq!(prepared.len(), 1);
        assert_eq!(prepared[0].root.name, "custom");
        assert!(!is_raw_args(&t.root));

        let raw = CommandNode {
            name: "legacy".into(),
            argument: None,
            min: None,
            max: None,
            level: 0,
            permission: None,
            executes: None,
            suggests: None,
            children: vec![CommandNode {
                name: "args".into(),
                argument: Some(arg::GREEDY_STRING),
                min: None,
                max: None,
                level: 0,
                permission: None,
                executes: Some(1),
                suggests: None,
                children: Vec::new(),
            }],
        };
        assert!(is_raw_args(&raw));
        let json = node_json(&raw);
        let root_obj = json.as_object().expect("root object");
        assert_eq!(json["name"], "legacy");
        assert!(!root_obj.contains_key("argument"));
        assert!(!root_obj.contains_key("min"));
        assert!(!root_obj.contains_key("max"));
        assert!(!root_obj.contains_key("permission"));
        assert!(!root_obj.contains_key("suggests"));

        let child_obj = json["children"][0].as_object().expect("child object");
        assert_eq!(child_obj["name"], "args");
        assert_eq!(child_obj["argument"], "brigadier:greedy_string");
        assert_eq!(child_obj["executes"], true);
        assert!(!child_obj.contains_key("min"));
        assert!(!child_obj.contains_key("max"));

        let bounded = CommandNode {
            name: "count".into(),
            argument: Some(arg::INTEGER),
            min: Some(1.0),
            max: Some(64.0),
            level: 2,
            permission: Some("perm.count".into()),
            executes: Some(7),
            suggests: Some("plugin:nums".into()),
            children: Vec::new(),
        };
        let bjson = node_json(&bounded);
        assert_eq!(bjson["argument"], "brigadier:integer");
        assert_eq!(bjson["min"], 1.0);
        assert_eq!(bjson["max"], 64.0);
        assert_eq!(bjson["permission"], "perm.count");
        assert_eq!(bjson["suggests"], "plugin:nums");
        assert_eq!(arg_type_name(arg::BOOL), "brigadier:bool");
        assert_eq!(arg_type_name(arg::FLOAT), "brigadier:float");
        assert_eq!(arg_type_name(arg::DOUBLE), "brigadier:double");
        assert_eq!(arg_type_name(arg::WORD), "brigadier:word");
        assert_eq!(arg_type_name(arg::STRING), "brigadier:string");
        assert_eq!(arg_type_name(arg::PLAYER), "minecraft:player");
    }
}
