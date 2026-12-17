//! Extracts the pinned Vanilla data (cached per machine) and generates the tables into
//! `OUT_DIR`; see `hybrid_datagen::build`.

fn main() {
    hybrid_datagen::build::multiversion();
}
