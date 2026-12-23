# Builder app

Hybrid Builder is a small window app for Windows, Linux and macOS that builds any version
of Hybrid, a branch of this repository or one of its commits, into a server folder,
optionally with the matching Open Bukkit Layer. It lives in its own repository,
[seawye/hybrid-builder](https://github.com/seawye/hybrid-builder), with releases of its
own (the Windows executable code-signed): download `hybrid-builder-<os>-<arch>.zip` from its
[newest release](https://github.com/seawye/hybrid-builder/releases/latest) or from
[hybrid.local/downloads](https://hybrid.local/downloads#builder). Its README explains how to
use it.

The builder relies on these parts of this repository; change them only together with it:

- the source archives of GitHub (`codeload`) and the Git HTTP interface for the branch list,
- the workspace layout it checks (a workspace `Cargo.toml`, `crates/hybrid` with the package
  `hybrid`),
- `rust-toolchain.toml`, the cargo profiles `release`, `release-fast` and `dev`, the feature
  `release-allocator` of `hybrid` and `HYBRID_COMMIT` for the version line,
- the layer pin `crates/hybrid-plugin-bridge/openbukkit.txt` and the release asset names of
  the Open Bukkit Layer it downloads,
- the `hybrid-abi` pin of the layer (`openbukkit-jvm/Cargo.toml`), compared with this
  repository's history for the *Matching* layer.
