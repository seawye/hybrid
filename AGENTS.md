# Contributing a pull request to Hybrid

## Agree on scope

Read [CONTRIBUTING.md](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md).
Report security issues [privately](SECURITY.md). For a bug fix, open a PR directly.
For features, behaviour changes, new commands or options, and larger refactors,
open an issue and get agreement before implementing. Start from `dev` and target
`dev` with one topic per PR. Write code, comments and documentation in English.

## Find the right place

- Follow [setup](docs/development.md#setup). Rustup installs the pinned toolchain.
  Have network access, curl and a JDK available for the first build. Run
  `cargo xtask setup` once per clone to install the merge driver.
- Find the [owner of the state](docs/architecture/README.md#who-owns-what) and
  trace the relevant tick or callback there. Route core OS access through
  [hybrid-platform](CONTRIBUTING.md#platform-layer).
- Edit the source of generated files. See [Vanilla data](docs/development.md#vanilla-data)
  for extraction and code generation. Run `cargo xtask regen` after a merge.

## Protect the affected behaviour

- **Mechanics** — Preserve observable tick order and random calls. Name the matching
  Vanilla method in the doc comment. Declare intentional differences per profile in
  `hybrid-config`. Only security fixes may deviate in `vanilla`.
- **Transfers and storage** — Trace ownership through success, cancellation, failure
  and reload. Check that items and entities cannot be duplicated or lost and that
  player and world data survive.
- **Tick work** — Avoid global locks and quadratic scans over players or entities.
  For performance claims, compare the same workload before and after using the
  [benchmark guide](docs/development.md#benchmarks).
- **Plugins** — Copy out what you need and release locks before callbacks, sinks
  or drops. Keep the [C ABI](crates/hybrid-abi/src/lib.rs) backward compatible.
  Append functions to existing tables and use the ABI views for foreign data.
- **Input** — Handle malformed packets, saves, data packs and plugin input without
  panicking. Follow the [clean code rules](CONTRIBUTING.md#clean-code).
- **Provenance** — Write original code. Never commit Mojang code, assets or extracted
  data. Follow the [provenance rules](CONTRIBUTING.md#provenance) and record shipped
  third-party material and its licence in [NOTICE](NOTICE). Contributions use
  [Apache 2.0](LICENSE).

## Check the change and open the PR

1. Test new behaviour. Run `cargo nextest run -p <crate>` or `cargo test -p <crate>`
   for each changed crate. For dependency changes, use `cargo deny check`.
2. For mechanics, add or extend a [parity scenario](docs/development.md#parity-tests).
   Use the `vanilla` profile. Record a new or changed scenario against Vanilla with
   `cargo xtask golden regen <name>` (JDK 25), then compare every tick.
3. Before pushing, run [`scripts/quick-check.sh`](scripts/quick-check.sh).
   It checks golden freshness. **Run `cargo xtask parity quick` separately** for
   the quick parity tier listed in the [PR template](.github/pull_request_template.md).

For example, when fixing a failed hopper transfer, check both item restoration
and comparator timing with this existing scenario:

```sh
HYBRID_SCENARIO=block_hopper_take_fails_comparator cargo test -p hybrid-test --test parity
```

In the PR, explain what changed and why, link the issue if any, and report checks
and results. Include the relevant scenario for mechanics or before/after numbers
for a performance claim. Flag any checks you could not run. Commit sign-off
(`git commit -s`) is recommended and optional.
