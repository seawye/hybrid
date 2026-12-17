//! The main thread's stack: wasm's default of 1 MiB is too small for the server's start (the
//! deep JSON trees of the Vanilla data); native main threads have 8 MiB, so the web shell too.
//! The memory may grow to the 4 GiB wasm32 can address (the threads' stacks live in it).

fn main() {
    if std::env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|f| f.split(',').any(|f| f == "wasm")) {
        println!("cargo:rustc-link-arg-bins=-zstack-size={}", 8 << 20);
        println!("cargo:rustc-link-arg-bins=--max-memory={}", 4u64 << 30);
    }
}
