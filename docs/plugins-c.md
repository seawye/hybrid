# C plugins

[Plugin development](plugins.md) › C plugins

The header [`hybrid.h`](../crates/hybrid-abi/include/hybrid.h) declares the whole API
for C: every record, constant and interface table with its documentation (types `Ss*`,
constants `SS_*`). A plugin is a shared library that exports `hybrid_plugin_abi`, returning
its `HybridPluginInfo`:

- `abi_major` 1 and the `abi_minor` it was built against, `panic_strategy` `UNWIND`, the target
  triple of the server, and its `load`, `enable` and `disable` functions.
- `load` receives the `HybridHostRoot`: `interface(plugin, name, major, min_minor, &minor)` returns
  each interface table (`HYBRID_PLAYERS_NAME`, `HYBRID_PLAYERS_MAJOR`, `HYBRID_PLAYERS_MINOR`), `log` logs,
  `last_error` gives the message of the last failed call.
- Every function returns an `HybridStatus`; results go to a last `out` parameter (a pointer, an
  `HybridStrBuf` for strings, an `HybridByteSink` for bytes, an `HybridListSink_*` for lists).

The example [`examples/c-plugin`](../examples/c-plugin) greets players when they join; its
source names the compiler command. Any language with a C interface works the same way.
