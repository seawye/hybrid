# Embedding the server

Build with `cargo build --release -p hybrid-embed`. The library uses the system
allocator and unwinding. Release archives contain the [C header](../../crates/hybrid-abi/include/hybrid_embed.h)
and a Linux shared object (x86-64 or arm64, glibc 2.28), Windows x64 DLL and import
library, or universal macOS library. Load it once per process and keep it loaded.
Native plugins, the Java plugin layer and the Bedrock frontend are disabled.

## Ownership and lifetime

The host obtains EULA acceptance. It supplies a dedicated server directory and
optionally a cache directory shared by several saves and a matching server jar.
With no jar the first run downloads the pinned version. The host can pass
configuration overrides by environment variable name. By default the configuration
ignores process overrides. Explicit values take precedence. CPU workers and the
memory budget are configurable. The budget guides caches and cannot cap the
host's heap. The server leaves the current directory and process signals alone.

The library exports `hybrid_embed_abi`. Check the returned pointer, size and
version, then request each area by name, exact major and minimum minor. Tables
and root strings are read-only and permanent. Within a major, fields and functions
may only be appended. Zero initialize input records and set their byte sizes.
Every nonempty pointer range must be aligned for its type and valid throughout
the call. Outputs require exclusive access. Strings are UTF-8 byte ranges.
All buffers remain with their allocator. On failure call `last_error` on the same
thread, retrying with the reported length if necessary.

The registry in `hybrid-embed` issues nonrepeating 64-bit handles. It allows
one instance from start through release. The server thread owns the server and
the session guard. The guard drains helper threads and retires pack snapshots
and mounted files even when startup fails. Ordinary executable builds retain
single-install tables. Stop requests a save and joins the server. Retry on
timeout. Release also joins a terminated thread. A watchdog hang reports a crash
without sampling host threads or exiting. A stuck thread may prevent release
and restart indefinitely. A caught panic produces a status or a crash event.
Abort, allocation failure, stack overflow and native faults may kill the host.

Keep callback functions and opaque user data alive until release returns, including
after a failed start. Callbacks can run concurrently, including synchronously during
an ABI call. They must only enqueue work, never block, unwind or reenter. Without a
log callback the server writes logs/latest.log. A successful start always needs
cleanup, including on readiness failure.

## Local connection

Use `open` only for authenticated local players. The host vouches for the UUID,
name and signed profile properties. Optional TCP uses the configured authentication
policy. The memory stream starts with a Java handshake using the root protocol.
Send complete frames (VarInt length, packet ID, fields) without compression or
encryption. Batch frames and retry the suffix after the accepted byte count.
A full channel returns WOULD_BLOCK. Read until WOULD_BLOCK, growing the buffer
on BUFFER_TOO_SMALL. The wake callback schedules another drain and also signals
end of stream. Close invalidates the handle. Saving and disconnect processing
stay in the normal server loop.

## Host examples

The [C conformance host](../../crates/hybrid-abi/conformance/embed_host.c)
shows loading, negotiation, login and teardown. Run
`scripts/release/embed-smoke.sh target/release/libhybrid.so` after building.
The Linux memory check compares resident memory after two and five cycles,
allowing allocator retention. The ABI declarations in `hybrid-abi/src/embed`
generate the header, C cases and three snapshots. Record compatible extensions
with `HYBRID_BLESS=1 cargo test -p hybrid-abi`.

A Java host can map the C structures and function pointers with JNA. This sketch
assumes local wrappers for the tables that check status and retain callbacks.
Keep the library in a static field. Use native-size lengths and direct buffers.

```java
interface LibraryApi extends Library {
    Pointer hybrid_embed_abi(short major);
}
static final LibraryApi LIB = Native.load("hybrid", LibraryApi.class);

void play(StartOptions options) {
    Root root = new Root(LIB.hybrid_embed_abi((short) 1));
    Server api = root.server("hybrid.embed.server", 1, 0);
    Connections io = root.connections("hybrid.embed.connections", 1, 0);
    long server = api.start(options);
    try {
        api.waitReady(server, 180000);
        long stream = io.open(server, profile);
        try {
            io.setWakeup(stream, () -> executor.execute(this::drain));
            runClient(stream);
        } finally {
            io.close(stream, "Disconnected");
        }
    } finally {
        api.stopAndJoin(server);
        api.release(server);
    }
}
```
