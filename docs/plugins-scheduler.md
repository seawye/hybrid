# Scheduler

[Plugin development](plugins.md) › Scheduler

Tasks run on owners ([Concepts](plugins-concepts.md#owners-and-contexts)):

```rust
// Once, on a player's owner, a second later.
scheduler::run_on(Owner::of_entity(player), 20, move |ctx| {
    ctx.entity(player).set_glowing(false)
})?;

// Every five seconds on the global owner.
scheduler::every(Owner::Global, 0, 100, |_ctx| hybrid_plugin::server::broadcast("Tip: ..."))?;

// Slow work off the game.
scheduler::run_async(move || save_to_database(&stats))?;
```

- Delays and periods are in ticks.
- A task on an entity's owner works for every entity: players, mobs, displays, items. It runs in
  the world the entity is in when the task is due, also after a portal or a teleport to another
  world.
- When the entity was removed or unloaded with its chunk by then (or the player is offline), the
  task ends: the closure is dropped without running. It does not wait for the entity to come
  back. Scheduling itself succeeds, also for an unknown UUID. Plugins that use the C ABI or
  WebAssembly can set `retired`, which then runs instead.
- `run_on` and `every` return a `TaskId`; `cancel()` stops the task (a running call finishes).
- A background task may not touch the game; it schedules a task on an owner for that.
- Tasks get no plugin state; they capture what they need (an `Arc`, a UUID).
