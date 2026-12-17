//! `/world` and `/lobby` in the command tree the client gets, and the names it asks the proxy
//! to suggest for their `<player>` arguments.

use hybrid_protocol::commands::{CommandTree, Node, NodeKind, Parser, StringKind, Suggestions};
use hybrid_protocol::types::Uuid;

use super::Worlds;
use super::command::DIFFICULTIES;
use crate::Shared;

/// Subcommands with a `<player>` argument the proxy suggests (`follow` only for admins).
const WITH_PLAYER: [&str; 4] = ["invite", "uninvite", "join", "follow"];
/// Subcommands without arguments.
const PLAIN: [&str; 3] = ["home", "list", "help"];

/// Appends `node`; its index.
fn push(tree: &mut CommandTree, node: Node) -> Option<i32> {
    let index = i32::try_from(tree.nodes.len()).ok()?;
    tree.nodes.push(node);
    Some(index)
}

fn literal(name: &str, children: Vec<i32>) -> Node {
    Node {
        kind: NodeKind::Literal(name.to_owned()),
        executable: true,
        restricted: false,
        children,
        redirect: None,
    }
}

/// A one-word `<player>` argument whose suggestions the client asks the proxy for.
fn player() -> Node {
    Node {
        kind: NodeKind::Argument {
            name: "player".to_owned(),
            parser: Parser::string(StringKind::SingleWord),
            suggestions: Some(Suggestions::named("minecraft:ask_server")),
        },
        executable: true,
        restricted: false,
        children: Vec::new(),
        redirect: None,
    }
}

/// Whether the root already has a literal `name` (the backend's own command wins).
fn exists(tree: &CommandTree, root: usize, name: &str) -> bool {
    tree.nodes.get(root).is_some_and(|r| {
        r.children.iter().any(|&c| {
            usize::try_from(c)
                .ok()
                .and_then(|c| tree.nodes.get(c))
                .is_some_and(|n| matches!(&n.kind, NodeKind::Literal(l) if l == name))
        })
    })
}

/// Adds `/world` (with all its subcommands and arguments) and `/lobby` under `root`; `admin`
/// adds the admins' subcommands.
pub(crate) fn inject(tree: &mut CommandTree, root: usize, world: bool, lobby: bool, admin: bool) {
    let mut top = Vec::new();
    if world && !exists(tree, root, "world") {
        let mut subs = Vec::new();
        for name in WITH_PLAYER.into_iter().filter(|n| admin || *n != "follow") {
            let Some(arg) = push(tree, player()) else {
                return;
            };
            subs.extend(push(tree, literal(name, vec![arg])));
        }
        for name in PLAIN {
            subs.extend(push(tree, literal(name, Vec::new())));
        }
        let levels: Vec<i32> = DIFFICULTIES
            .iter()
            .filter_map(|d| push(tree, literal(d, Vec::new())))
            .collect();
        subs.extend(push(tree, literal("difficulty", levels)));
        let answers: Vec<i32> = ["confirm", "cancel"]
            .iter()
            .filter_map(|a| push(tree, literal(a, Vec::new())))
            .collect();
        subs.extend(push(tree, literal("delete", answers)));
        top.extend(push(tree, literal("world", subs)));
    }
    if lobby && !exists(tree, root, "lobby") {
        top.extend(push(tree, literal("lobby", Vec::new())));
    }
    if let Some(r) = tree.nodes.get_mut(root) {
        r.children.extend(top);
    }
}

/// The names to suggest for `/world <sub> <player>`: online players for `invite` (and an
/// admin's `follow`), invited players for `uninvite`, owners who invited the player for `join`
/// (every owner for an admin).
pub(crate) fn names(
    worlds: &Worlds,
    shared: &Shared,
    (id, me): (Uuid, &str),
    sub: &str,
    admin: bool,
) -> Vec<String> {
    match sub {
        "invite" | "follow" => shared.players.lock().map_or_else(
            |_| Vec::new(),
            |players| {
                players
                    .values()
                    .filter(|p| p.name != me)
                    .map(|p| p.name.clone())
                    .collect()
            },
        ),
        "uninvite" => worlds
            .lock()
            .worlds
            .iter()
            .find(|w| w.owner == id)
            .map(|w| w.invited.iter().map(|f| f.name.clone()).collect())
            .unwrap_or_default(),
        "join" => worlds
            .lock()
            .worlds
            .iter()
            .filter(|w| admin || w.invited.iter().any(|f| f.is(id, me)))
            .map(|w| w.owner_name.clone())
            .collect(),
        "difficulty" => DIFFICULTIES.iter().map(|d| (*d).to_owned()).collect(),
        _ => Vec::new(),
    }
}
