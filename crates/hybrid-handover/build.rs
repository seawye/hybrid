//! Declares the `loom` configuration of the model-checked build (`src/lend.rs`).

fn main() {
    println!("cargo::rustc-check-cfg=cfg(loom)");
}
