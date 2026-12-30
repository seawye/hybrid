# HybridProbe

Run only on a disposable local instance. The command generates terrain and
does synchronous work on the main thread. It can stall a live server.

1. Run `./build.ps1` with a JDK 25 on PATH. The build shares the pinned API
   with the Stolby example. Install only `build/Probe.jar` in plugins.
2. Use a fresh normal world for each server with seed 641095, structures on,
   view distance 4, simulation distance 3, and no players. Bind to 127.0.0.1.
3. Wait for startup, run `hybench` once in the console, then wait for
   `BENCH_DONE`. Check for exceptions and verify both PASS lines and three
   READS lines. Do not reuse the world for a cold pass.
4. Compare the 16 SAMPLE rows and hashes before interpreting timings. PASS 0
   includes synchronous generation, loading and logging. PASS 1 repeats the
   same work on resident chunks without logging samples. Each READS pass
   looks up 10,000 blocks at Y=60. This does not test all biomes, structures,
   lighting, entity simulation, client delivery or asynchronous throughput.

The optional `lean.toml` is a fragment for Hybrid's performance profile.
Merge it into hybrid.toml without duplicating tables. Pair it with this
plugins/openbukkit/config.toml for a small dedicated minigame.

```toml
[jvm]
max-heap = 192
class-cache = false
gc = "serial"
options = "-XX:TieredStopAtLevel=1 -XX:ReservedCodeCacheSize=48m -Xms16m"
```

The memory budget is advisory. Heap excludes native memory, code, libraries
and Rust allocations. The JVM settings trade peak JIT performance for a
smaller footprint. Keep a separate profile for heavy plugins and measure
peak process memory during play before choosing a hosting limit.
