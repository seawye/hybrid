# Commands and permissions

[Plugin development](plugins.md) › Commands and permissions

Commands are Brigadier trees: literal words and typed arguments, each node with optional
requirements, an action and suggestions. They run on the owner of their sender.

```rust
load.command(
    Command::<Self>::literal("warp")
        .requires("warps.use")
        .then(
            Command::<Self>::argument("name", ArgType::Word)
                .suggests(|this, _ctx, _req| Ok(this.warps.keys().cloned().collect()))
                .executes(|this, ctx, inv| {
                    let to = this.warps.get(inv.string("name").unwrap_or_default());
                    // ...
                    Ok(1)
                }),
        ),
)?;
```

- Callbacks that use the plugin's state name the plugin type on their node
  (`Command::<Self>::literal`), so the compiler knows what `this` is.
- `executes` returns the command's result; an error's message is sent to the sender.
- Arguments: `inv.string`, `int`, `float`, `bool`, `players`, `entities`, `block_pos`, `vec3`;
  `inv.sender()` tells who runs it (console, player, command block, entity), `inv.player()`
  fails for anything but a player.
- Argument types follow Paper's and parse exactly like Vanilla's: besides words, strings,
  numbers, players, entities, positions, rotations, identifiers, block states, items, text,
  SNBT, game modes, durations and UUIDs there are `World`, `FinePosition`, `Resource(registry)`
  (an entry that must exist, e.g. `Resource("minecraft:enchantment")`), `ResourceKey(registry)`,
  `NamedColor`, `HexColor`, `ItemPredicate`, `BlockPredicate`, `IntegerRange`, `DoubleRange`,
  `SignedMessage`, `ScoreboardDisplaySlot`, `ObjectiveCriteria`, `Angle`, `Axes`,
  `ColumnBlockPos`, `ColumnFinePosition`, `PlayerProfiles`, `TemplateMirror`,
  `TemplateRotation`, `Heightmap`, `EntityAnchor` and `Style` (commands 1.8). `inv.world_arg`
  reads a world, `inv.range` the bounds of a range; the `ArgType` docs say which accessor
  reads the others. Predicates and styles arrive as typed.
- `requires_level(2)` asks for an operator level, `requires("node")` for a permission node.
- `hybrid_plugin::run_console("say hi")` runs any command as the console in the next
  global phase. `WorldMut::run_command(Sender::Console, "say hi")` runs it now, in the
  callback's context, and tells whether it parsed, its successes and its result value (Paper's
  `dispatchCommand`); a world the context does not own answers `WRONG_OWNER`.

## Permissions

`load.permission("myplugin.use", PermissionDefault::True)` registers a node with its default
(`False`, `True`, `Op`, `NotOp`). `Player::has_permission(node)` checks it; a permission plugin
answers checks as the server's permission provider ([Providers](plugins-providers.md)). After a
player's permissions change, `hybrid_plugin::update(player)` sends the player its command
tree again.

`raw::commands::grant(player, node, value, ticks)` gives (or denies) an online player a node
for a while (0 ticks: until it is revoked, the player leaves or the plugin is disabled);
grants answer before the permission provider, the latest grant of a node wins.
`revoke(grant)` ends one early. Each change sends the player its command tree again and fires
`event::PermissionsChanged` (granted, revoked, expired). `raw::commands::remove(name)` drops a
command the plugin registered, at any time; every player gets its command tree again, and a
server command it replaced comes back. Registering the name again afterwards replaces the
command.

A plugin another plugin hosts in a sandbox (a WebAssembly plugin) registers and grants only nodes
that do not belong to somebody else: the server's (`minecraft.…`, `bukkit.…`, `hybrid.…`),
those of another loaded plugin and wildcards answer `DENIED`. It has at most 4096 nodes with a
default, 4096 grants at once and 1024 commands (removed ones included) until it is loaded again.

The command storage (what `/data ... storage` reads and writes) is open to plugins too:
`raw::commands::storage(id)` returns the compound of an id as NBT, `set_storage(id, nbt)`
replaces it (an empty compound removes it) and `storage_keys()` lists the ids. The server
saves it with the world.

## Suggestions

`event::TabComplete` sees every command line a player asks suggestions for, with the
suggestions the server found, and may replace them (with tooltips). A command registered with
`command_flag::ASYNC_SUGGEST` gets its suggestion callback called off the tick; while such a
command exists, all suggestions are answered on a background thread. Otherwise the suggestions
are found on the tick and only the `TabComplete` handlers run off it.
