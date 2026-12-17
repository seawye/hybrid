//! The target triple of the build, known without a build script.

/// The target triple this crate is compiled for, e.g. `x86_64-unknown-linux-gnu`: plugins report
/// it in [`crate::PluginInfo::target`], hosts compare it with their own and look for a package's
/// library in `native/<target>/`. Targets outside the common ones below report `unknown`; there
/// the operating system refuses a library built for another architecture when it loads it.
pub const TARGET: &str = triple();

/// The triple of the common targets, `unknown` for the others.
const fn triple() -> &'static str {
    macro_rules! table {
        ($($triple:literal: $arch:literal, $os:literal, $env:literal;)*) => {
            $(
                if cfg!(all(target_arch = $arch, target_os = $os, target_env = $env)) {
                    return $triple;
                }
            )*
            "unknown"
        };
    }
    table! {
        "x86_64-unknown-linux-gnu": "x86_64", "linux", "gnu";
        "x86_64-unknown-linux-musl": "x86_64", "linux", "musl";
        "aarch64-unknown-linux-gnu": "aarch64", "linux", "gnu";
        "aarch64-unknown-linux-musl": "aarch64", "linux", "musl";
        "riscv64gc-unknown-linux-gnu": "riscv64", "linux", "gnu";
        "x86_64-apple-darwin": "x86_64", "macos", "";
        "aarch64-apple-darwin": "aarch64", "macos", "";
        "x86_64-pc-windows-msvc": "x86_64", "windows", "msvc";
        "aarch64-pc-windows-msvc": "aarch64", "windows", "msvc";
        "x86_64-pc-windows-gnu": "x86_64", "windows", "gnu";
        "x86_64-unknown-freebsd": "x86_64", "freebsd", "";
    }
}
