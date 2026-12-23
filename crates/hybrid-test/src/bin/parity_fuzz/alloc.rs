//! The allocator: glibc's malloc keeps freed memory in one arena per thread, and a game-systems
//! shard (a server world per scenario, two at a time) grew to 1.2 GiB and helped run the nightly
//! host out of memory (#1990). mimalloc returns freed pages, as for the parity tests (#6483).

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
