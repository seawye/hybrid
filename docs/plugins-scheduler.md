# Scheduler

[Plugin development](plugins.md) › Scheduler

Tasks run on owners ([Concepts](plugins-concepts.md#owners-and-contexts)):

```rust
// Once, on a player's owner, a second later.
scheduler::run_on(Owner::of_entity(player), 20, move |ctx| {
    ctx.entity(player).set(prop::GLOWING, &Value::Bool(false))
})?;

// Every five seconds on the global owner.
scheduler::every(Owner::Global, 0, 100, |_ctx| hybrid_plugin::server::broadcast("Tip: ..."))?;

// Slow work off the game.
scheduler::run_async(move || save_to_database(&stats))?;
```

- Delays and periods are in ticks. A task on an entity's owner follows the entity from world to
  world and ends when the entity is removed.
- `run_on` and `every` return a `TaskId`; `cancel()` stops the task (a running call finishes).
- A background task may not touch the game; it schedules a task on an owner for that.
- Tasks get no plugin state; they capture what they need (an `Arc`, a UUID).
