// Copyright Hannes Thöne. Licensed under the Apache License, Version 2.0.
package dev.hybrid.extractor.golden;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import io.netty.buffer.Unpooled;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;
import java.util.stream.Stream;
import net.minecraft.SharedConstants;
import net.minecraft.commands.arguments.blocks.BlockStateParser;
import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.level.ChunkLevel;
import net.minecraft.server.level.ChunkMap;
import net.minecraft.server.level.FullChunkStatus;
import net.minecraft.server.level.ServerChunkCache;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ThreadedLevelLightEngine;
import net.minecraft.tags.BlockTags;
import net.minecraft.util.ProblemReporter;
import net.minecraft.world.DifficultyInstance;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntityProcessor;
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LightningBolt;
import net.minecraft.world.entity.animal.equine.SkeletonHorse;
import net.minecraft.world.entity.boss.enderdragon.EndCrystal;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.entity.vehicle.ContainerEntity;
import net.minecraft.world.item.BoneMealItem;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LightLayer;
import net.minecraft.world.level.block.Block;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.block.state.properties.Property;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.dimension.end.EnderDragonFight;
import net.minecraft.world.level.entity.EntityTypeTest;
import net.minecraft.world.level.entity.PersistentEntitySectionManager;
import net.minecraft.world.level.gamerules.GameRules;
import net.minecraft.world.level.storage.TagValueInput;
import net.minecraft.world.level.storage.TagValueOutput;
import net.minecraft.world.level.storage.ValueInput;
import net.minecraft.world.phys.Vec3;
import net.minecraft.world.ticks.LevelChunkTicks;
import net.minecraft.world.ticks.LevelTicks;
import net.minecraft.world.ticks.ScheduledTick;

/**
 * Records parity scenarios on Vanilla, tick by tick.
 *
 * <p>Each scenario (JSON, format in {@code crates/hybrid-test/src/scenario.rs}) runs in a
 * fresh {@link ParityServer}: its chunks are loaded and ticking, the setup is applied without
 * updates, frame 0 is recorded, then every tick applies the actions of that tick, runs one server
 * tick and records a frame: the block states of the region (frame 0 in full, later frames as
 * changes), the pending block and fluid ticks in drain order, the entities in the region and, for
 * scenarios with {@code "light": true}, the settled sky and block light of the region.
 * Positions in chunks that are not accessible are recorded as {@link #UNLOADED}.
 *
 * <p>The action {@code command} runs a command line as the server at the origin of the
 * overworld. With {@code "feedback": true} each frame holds the command lines of its tick, the
 * messages their source got (as their network JSON) and their results.
 *
 * <p>The actions {@code force} and {@code unforce} add or remove forced tickets of chunks and then
 * run the chunk system and the entity manager without a game tick until every chunk around the
 * scenario is loaded or unloaded, with its entities, as its ticket level says. The action {@code
 * restart} stops the server, which saves the world, and starts a new one on the saved world: its
 * saved chunk tickets come back and their chunks load before the next tick ({@code
 * prepareLevels}); the rules, time and difficulty are set again and the level random starts from
 * the seed. The action {@code bonemeal} uses bone meal on a block ({@code
 * BoneMealItem.growCrop}).
 *
 * <p>The Nether and the End default to flat terrain. Scenarios with {@code "dimensions":
 * true} run with all three dimensions and players that load chunks; their region lies in {@code
 * dimension}, the entities of their {@code views} (regions of other dimensions) join the frames
 * with their {@code dim}, and block operations work in their {@code dimension}. Before every
 * tick the chunk system runs without a game tick until the chunks around every player are loaded,
 * promoted and with their entities as their ticket levels say ({@link #settlePlayers}): a joined,
 * respawned or teleported player has the same loaded chunks (and spawn candidates) in every recording.
 *
 * <p>Usage: {@code java -cp ... dev.hybrid.extractor.golden.ScenarioRecorder (<scenario.json>
 * <trace.json>)...}
 *
 * <p>{@code --stream <scenario.json> [<ticks>]} (soak runs, {@code cargo xtask parity soak}): the
 * trace goes to standard output while it is recorded, one JSON line per frame after a header line
 * {@code {"format":1,"region":[...]}}; a frame carries the palette entries it adds first as {@code
 * "palette":[...]}. {@code <ticks>} records only that many ticks of the scenario.
 */
public final class ScenarioRecorder {
  /** Trace format version; the Rust reader rejects other versions. */
  private static final int FORMAT = 1;

  /** The traced state of a position in a chunk that is not accessible. */
  static final String UNLOADED = "<unloaded>";

  /** Timing of the scenario {@code --serve} records ({@code @@time}). */
  private static long recordStart;

  private static long setupNanos;
  private static long observeNanos;

  /** {@code Trace.section} of a chunk that is not accessible. */
  private static final Object UNLOADED_SECTION = new Object();

  /** Chunks around the forced ones whose state a settle waits for. */
  private static final int SETTLE_MARGIN = 3;

  /** Game rules every scenario starts with; a scenario's {@code rules} override them. */
  private static final String[][] DEFAULT_RULES = {
    {"random_tick_speed", "0"},
    {"spawn_mobs", "false"},
    {"advance_time", "false"},
    {"advance_weather", "false"},
  };

  /** View and simulation distance of scenarios across dimensions. */
  private static final int VIEW_DISTANCE = 2;

  /** The chunks around the origin a settle waits for in the End: the dragon ticket's full ones. */
  private static final int DRAGON_ARENA = 10;
  /** The server's view distance of the scenario ({@code "view_distance"}, default 2). */
  private static int viewDistance = VIEW_DISTANCE;

  private static final String NETHER = "minecraft:the_nether";
  private static final String OVERWORLD = "minecraft:overworld";

  private ScenarioRecorder() {}

  /** An extra region of a scenario across dimensions whose entities the trace holds. */
  private record View(String dimension, BlockPos min, BlockPos max) {}

  /** The level a block operation works in: its {@code dimension}, default the overworld. */
  private static ServerLevel levelOf(ParityServer server, JsonObject op) {
    return server.level(op.has("dimension") ? op.get("dimension").getAsString() : OVERWORLD);
  }

  /**
   * The level random (and with {@code randValue} the LCG of random tick positions) of the
   * region's level, or of every level across dimensions, starts from the world seed.
   */
  private static void seedLevels(
      ParityServer server, ServerLevel level, long seed, boolean dimensions, boolean randValue)
      throws Exception {
    Field field = net.minecraft.world.level.Level.class.getDeclaredField("randValue");
    field.setAccessible(true);
    for (ServerLevel l : dimensions ? server.getAllLevels() : List.of(level)) {
      l.getRandom().setSeed(seed);
      if (randValue) {
        field.setInt(l, (int) seed);
      }
    }
  }

  /**
   * The dragon fight's player scan counter is as after the first tick of a new fight (which
   * scans at once): the warm-up ticks (as many as the chunks need to load) moved it, so the scan
   * every 20 ticks (and with a player in the End the dragon it creates from the level random)
   * came at a wall-time-dependent tick. Hybrid's scenario world settles its chunks in one
   * step, so its fight scans at scenario tick 20 too.
   */
  private static void freshDragonFights(ParityServer server) throws Exception {
    Field scan = EnderDragonFight.class.getDeclaredField("ticksSinceLastPlayerScan");
    scan.setAccessible(true);
    for (ServerLevel l : server.getAllLevels()) {
      if (l.getDragonFight() != null) {
        scan.setInt(l.getDragonFight(), 0);
      }
    }
  }

  /**
   * Gives the generated End's loaded entities (its ten crystals) the ids 1, 2, ... in a fixed
   * order, like Hybrid's new End, whose chunk loads create them first. In Vanilla each crystal
   * is created twice before the scenario starts: by {@code EndSpikeFeature} on the worldgen
   * threads, and again when its chunk's entities load. Both take ids from the shared counter, so
   * the ids the loaded crystals hold depend on thread timing, and new entities skip ids in use
   * ({@code ServerLevel.getNextEntityId}): mobs would choose goals on ticks of a run-dependent
   * parity of {@code tickCount + id}. With the counter at 0 ({@link ScenarioEntities}), the
   * crystals are saved and discarded, then loaded again in block position order, so they take
   * ids 1 to 10 and the next entity takes 11.
   */
  private static void renumberEndCrystals(ParityServer server) {
    record Saved(ServerLevel level, BlockPos pos, CompoundTag tag) {}
    List<Saved> saved = new ArrayList<>();
    for (ServerLevel l : server.getAllLevels()) {
      for (Entity e : l.getAllEntities()) {
        if (!(e instanceof EndCrystal)) {
          throw new IllegalStateException("unexpected entity before the scenario: " + e);
        }
        TagValueOutput out =
            TagValueOutput.createWithContext(ProblemReporter.DISCARDING, l.registryAccess());
        if (!e.save(out)) {
          throw new IllegalStateException("cannot save " + e);
        }
        saved.add(new Saved(l, e.blockPosition(), out.buildResult()));
      }
    }
    for (ServerLevel l : server.getAllLevels()) {
      for (Entity e : collect(l)) {
        e.discard();
      }
    }
    saved.sort(
        Comparator.comparingInt((Saved s) -> s.pos().getX())
            .thenComparingInt(s -> s.pos().getZ())
            .thenComparingInt(s -> s.pos().getY()));
    for (Saved s : saved) {
      ValueInput in =
          TagValueInput.create(ProblemReporter.DISCARDING, s.level().registryAccess(), s.tag());
      Entity e =
          EntityType.loadEntityRecursive(
              in, s.level(), EntitySpawnReason.LOAD, EntityProcessor.NOP);
      if (e == null || !s.level().addFreshEntity(e)) {
        throw new IllegalStateException("cannot load the crystal at " + s.pos() + " again");
      }
    }
  }

  private static List<Entity> collect(ServerLevel level) {
    List<Entity> all = new ArrayList<>();
    for (Entity e : level.getAllEntities()) {
      all.add(e);
    }
    return all;
  }

  public static void main(String[] args) throws Exception {
    if (args.length == 1 && args[0].equals("--serve")) {
      serve();
      return;
    }
    if ((args.length == 2 || args.length == 3) && args[0].equals("--stream")) {
      stream(Path.of(args[1]), args.length == 3 ? Integer.parseInt(args[2]) : -1);
      return;
    }
    if (args.length == 0 || args.length % 2 != 0) {
      System.err.println("usage: ScenarioRecorder (<scenario.json> <trace.json>)... | --serve");
      System.exit(2);
    }
    StaticGuard.start();
    SharedConstants.tryDetectVersion();
    Bootstrap.bootStrap();
    for (int i = 0; i < args.length; i += 2) {
      Path scenario = Path.of(args[i]);
      Path out = Path.of(args[i + 1]);
      long start = System.nanoTime();
      String trace =
          record(
              JsonParser.parseString(Files.readString(scenario)).getAsJsonObject(),
              scenario.toAbsolutePath().getParent());
      Files.createDirectories(out.toAbsolutePath().getParent());
      Files.writeString(out, trace, StandardCharsets.UTF_8);
      String changed = StaticGuard.check();
      if (changed != null) {
        System.err.println(scenario + ": " + changed);
        System.exit(1);
      }
      System.out.printf(
          "scenario: %s -> %s (%d ms)%n", scenario, out, (System.nanoTime() - start) / 1_000_000);
    }
    // The server leaves worker threads behind; the recording is complete.
    System.exit(0);
  }

  /**
   * {@code --serve} (random scenarios, {@code cargo xtask parity fuzz}): one JVM records many
   * scenarios. Each input line is {@code <scenario.json>\t<trace.json>}; a failure goes to
   * {@code <trace.json>.error}, as does a change of the state {@link StaticGuard} guards; every
   * scenario is answered with {@code @@time <total> <setup> <observe>} (milliseconds: all, up
   * to frame 0, recording the frames) and {@code @@done <trace.json>}.
   */
  /**
   * A rejection's text: the exception, and for one without a message (a bare {@code
   * ClosedChannelException}) where it was thrown and its causes, so the reason is not lost.
   */
  static String describe(Throwable e) {
    StringBuilder sb = new StringBuilder(String.valueOf(e));
    for (Throwable t = e; t != null; t = t.getCause()) {
      if (t != e) {
        sb.append(" caused by ").append(t);
      }
      if (t.getMessage() == null) {
        StackTraceElement[] frames = t.getStackTrace();
        for (int i = 0; i < Math.min(frames.length, 12); i++) {
          sb.append(i == 0 ? " at " : " < ").append(frames[i]);
        }
      }
    }
    return sb.toString();
  }

  private static void serve() throws Exception {
    // The bootstrap sends System.out to the log; the replies go to the real output.
    java.io.PrintStream reply = System.out;
    StaticGuard.start();
    SharedConstants.tryDetectVersion();
    Bootstrap.bootStrap();
    java.io.BufferedReader in =
        new java.io.BufferedReader(new java.io.InputStreamReader(System.in, StandardCharsets.UTF_8));
    String line;
    while ((line = in.readLine()) != null) {
      String[] parts = line.split("\t");
      if (parts.length != 2) {
        continue;
      }
      Path out = Path.of(parts[1]);
      recordStart = System.nanoTime();
      setupNanos = 0;
      observeNanos = 0;
      try {
        String trace =
            record(JsonParser.parseString(Files.readString(Path.of(parts[0]))).getAsJsonObject());
        Files.writeString(out, trace, StandardCharsets.UTF_8);
      } catch (Exception | AssertionError e) {
        Files.writeString(Path.of(out + ".error"), describe(e), StandardCharsets.UTF_8);
      }
      String changed = StaticGuard.check();
      if (changed != null) {
        Files.writeString(Path.of(out + ".error"), changed, StandardCharsets.UTF_8);
      }
      reply.println(
          "@@time "
              + (System.nanoTime() - recordStart) / 1_000_000
              + " "
              + setupNanos / 1_000_000
              + " "
              + observeNanos / 1_000_000);
      reply.println("@@done " + out);
      reply.flush();
    }
    System.exit(0);
  }

  /** {@code --stream}: the trace of one scenario to standard output, frame by frame. */
  private static void stream(Path scenarioFile, int ticks) throws Exception {
    // The bootstrap sends System.out to the log; the trace goes to the real output.
    java.io.PrintStream out =
        new java.io.PrintStream(
            new java.io.BufferedOutputStream(new java.io.FileOutputStream(java.io.FileDescriptor.out), 1 << 16),
            false,
            StandardCharsets.UTF_8);
    // Logging that writes to the standard output (the console appender) goes to the error
    // output instead.
    System.setOut(System.err);
    SharedConstants.tryDetectVersion();
    Bootstrap.bootStrap();
    JsonObject scenario = JsonParser.parseString(Files.readString(scenarioFile)).getAsJsonObject();
    if (ticks >= 0) {
      scenario.addProperty("ticks", ticks);
    }
    int status = 0;
    try {
      record(scenario, scenarioFile.toAbsolutePath().getParent(), out);
    } catch (Exception | AssertionError e) {
      e.printStackTrace();
      status = 1;
    }
    out.flush();
    // The server leaves worker threads behind.
    System.exit(out.checkError() ? 1 : status);
  }

  static String record(JsonObject scenario) throws Exception {
    return record(scenario, null);
  }

  /** The saved data of a world that command logic keeps ({@code world.level}, #352). */
  private static final List<String> LEVEL_DATA =
      List.of("scoreboard.dat", "custom_boss_events.dat", "game_rules.dat", "scheduled_events.dat");

  /**
   * Copies the data packs and the command saved data (scoreboard, boss bars, game rules,
   * scheduled functions, every namespace's command storage) of the world folder {@code level}
   * into the scenario world {@code to} before the server starts.
   */
  private static void installLevel(Path level, Path to) throws IOException {
    Path packs = level.resolve("datapacks");
    if (Files.isDirectory(packs)) {
      try (Stream<Path> files = Files.walk(packs)) {
        for (Path from : files.toList()) {
          Path target = to.resolve("datapacks").resolve(packs.relativize(from).toString());
          if (Files.isDirectory(from)) {
            Files.createDirectories(target);
          } else {
            Files.copy(from, target);
          }
        }
      }
    }
    Path data = level.resolve("data");
    if (!Files.isDirectory(data)) {
      return;
    }
    try (var namespaces = Files.list(data)) {
      for (Path ns : (Iterable<Path>) namespaces::iterator) {
        List<String> files = new ArrayList<>(List.of("command_storage.dat"));
        if (ns.getFileName().toString().equals("minecraft")) {
          files.addAll(LEVEL_DATA);
        }
        for (String f : files) {
          Path from = ns.resolve(f);
          if (Files.isRegularFile(from)) {
            Path target = to.resolve("data").resolve(ns.getFileName().toString()).resolve(f);
            Files.createDirectories(target.getParent());
            Files.copy(from, target);
          }
        }
      }
    }
  }

  static String record(JsonObject scenario, Path scenarioDir) throws Exception {
    return record(scenario, scenarioDir, null);
  }

  /**
   * Records a scenario; its {@code datapack} is {@code ../datapacks/<name>} of {@code
   * scenarioDir}. With {@code stream} the frames go there as they are recorded (see {@code
   * --stream}) and the result is empty.
   */
  static String record(JsonObject scenario, Path scenarioDir, java.io.PrintStream stream)
      throws Exception {
    JsonObject world = scenario.has("world") ? scenario.getAsJsonObject("world") : new JsonObject();
    long seed = world.has("seed") ? world.get("seed").getAsLong() : 0;
    String biome = world.has("biome") ? world.get("biome").getAsString() : "minecraft:plains";
    // A session replay (#152): the recorded world's chunks instead of flat layers; missing
    // chunks come from the normal generator.
    // A relative path is next to the scenario (repository scenarios).
    Path snapshot = world.has("snapshot") ? Path.of(world.get("snapshot").getAsString()) : null;
    if (snapshot != null && !snapshot.isAbsolute() && scenarioDir != null) {
      snapshot = scenarioDir.resolve(snapshot);
    }
    boolean snapshotEntities = world.has("entities") && world.get("entities").getAsBoolean();
    orderedTicking = snapshot != null;
    List<ParityServer.Layer> layers = snapshot != null ? null : new ArrayList<>();
    if (snapshot != null) {
      // No layers.
    } else if (world.has("layers")) {
      for (JsonElement l : world.getAsJsonArray("layers")) {
        JsonArray a = l.getAsJsonArray();
        layers.add(new ParityServer.Layer(a.get(0).getAsString(), a.get(1).getAsInt()));
      }
    } else {
      layers.add(new ParityServer.Layer("minecraft:bedrock", 1));
      layers.add(new ParityServer.Layer("minecraft:dirt", 2));
      layers.add(new ParityServer.Layer("minecraft:grass_block", 1));
    }

    ParityHooks.reset();
    if (world.has("spawn_seeds")) {
      List<Long> spawnSeeds = new ArrayList<>();
      world.getAsJsonArray("spawn_seeds").forEach(e -> spawnSeeds.add(e.getAsLong()));
      ParityHooks.spawnSeeds(spawnSeeds);
    }
    Path dir = Files.createTempDirectory("hybrid-parity");
    // Across dimensions, players load chunks.
    boolean dimensions = scenario.has("dimensions") && scenario.get("dimensions").getAsBoolean();
    // `world.dimensions` (#1124): the snapshots of other dimensions, by dimension key.
    Map<String, Path> snapshots = new java.util.LinkedHashMap<>();
    if (snapshot != null) {
      snapshots.put(OVERWORLD, snapshot);
    }
    if (world.has("dimensions")) {
      if (snapshot == null || !scenario.has("dimensions")) {
        throw new IllegalArgumentException("world.dimensions needs \"dimensions\" and world.snapshot");
      }
      for (Map.Entry<String, JsonElement> e : world.getAsJsonObject("dimensions").entrySet()) {
        Path p = Path.of(e.getValue().getAsString());
        snapshots.put(e.getKey(), !p.isAbsolute() && scenarioDir != null ? scenarioDir.resolve(p) : p);
      }
    }
    for (Map.Entry<String, Path> e : snapshots.entrySet()) {
      net.minecraft.resources.Identifier key = net.minecraft.resources.Identifier.parse(e.getKey());
      Path target =
          dir.resolve("world").resolve("dimensions").resolve(key.getNamespace()).resolve(key.getPath());
      for (String folder : new String[] {"region", "poi", "entities"}) {
        // `world.entities` (#244): the snapshot's entities load with its chunks.
        if (!folder.equals("entities") || snapshotEntities) {
          copyTree(e.getValue().resolve(folder), target.resolve(folder));
        }
      }
      // A session snapshot's saved data of the dimension (the dragon fight, the border...).
      copySnapshotData(e.getValue().resolve("data"), target.resolve("data"));
    }
    if (world.has("level")) {
      // `world.level` (#352): the snapshot world's data packs and command saved data.
      if (!dimensions) {
        throw new IllegalArgumentException("world.level needs \"dimensions\"");
      }
      installLevel(Path.of(world.get("level").getAsString()), dir.resolve("world"));
    }
    Path datapack = null;
    if (scenario.has("datapack")) {
      if (!dimensions || scenarioDir == null) {
        throw new IllegalArgumentException("a data pack needs \"dimensions\"");
      }
      datapack =
          scenarioDir.getParent().resolve("datapacks").resolve(scenario.get("datapack").getAsString());
    }
    // `"end": "normal"`: the End generates like a new Vanilla world (spikes, crystals, the
    // dragon fight).
    boolean normalEnd = scenario.has("end") && scenario.get("end").getAsString().equals("normal");
    if (normalEnd && !dimensions) {
      throw new IllegalArgumentException("\"end\" needs \"dimensions\"");
    }
    boolean normalNether = snapshots.containsKey(NETHER);
    boolean freshNether = false;
    if (normalNether) {
      try (Stream<Path> regions = Files.list(snapshots.get(NETHER).resolve("region"))) {
        freshNether = regions.noneMatch(path -> path.toString().endsWith(".mca"));
      }
    }
    // `features`: experimental feature flags of the world (not with "dimensions").
    List<String> features = new ArrayList<>();
    if (scenario.has("features") && !scenario.getAsJsonArray("features").isEmpty()) {
      if (dimensions) {
        throw new IllegalArgumentException("\"features\" cannot be used with \"dimensions\"");
      }
      for (JsonElement f : scenario.getAsJsonArray("features")) {
        features.add(f.getAsString());
      }
    }
    // `"hardcore": true`: a hardcore world (hard difficulty, a death respawns as a spectator).
    boolean hardcore = scenario.has("hardcore") && scenario.get("hardcore").getAsBoolean();
    if (hardcore && !dimensions) {
      throw new IllegalArgumentException("\"hardcore\" needs \"dimensions\"");
    }
    // `"server"` (session replays): the recorded server's settings (`ParityServer`).
    ParityServer.NEXT_SETTINGS.set(
        scenario.has("server") && scenario.get("server").isJsonObject()
            ? scenario.getAsJsonObject("server")
            : null);
    ParityServer server =
        ParityServer.start(
            dir, seed, layers, biome, !normalNether, datapack, normalEnd, features, hardcore);
    ScenarioEntities entities = null;
    // The checkpoint (#392), written once the server has stopped and saved its world.
    Path checkpointTo = null;
    JsonObject checkpointState = null;
    try {
      rules(server, scenario);
      viewDistance =
          scenario.has("view_distance") ? scenario.get("view_distance").getAsInt() : VIEW_DISTANCE;
      if (dimensions) {
        server.getPlayerList().setViewDistance(viewDistance);
        server.getPlayerList().setSimulationDistance(VIEW_DISTANCE);
      }

      String dimension =
          scenario.has("dimension") ? scenario.get("dimension").getAsString() : OVERWORLD;
      if (!dimensions && !dimension.equals(OVERWORLD)) {
        throw new IllegalArgumentException("a region in another dimension needs \"dimensions\"");
      }
      ServerLevel level = server.level(dimension);
      JsonArray region = scenario.getAsJsonArray("region");
      BlockPos min = pos(region.get(0));
      BlockPos max = pos(region.get(1));
      // A soak run (`stream`) loads without warm-up ticks (see `loadRegion`); the scenario
      // goldens keep the warm-up they were recorded with, which Hybrid's scenario world
      // matches (its first ticks have no draws of the custom spawners).
      boolean warmUp = dimensions || stream == null;
      long gameTime = world.has("game_time") ? world.get("game_time").getAsLong() : 0;
      if (snapshot != null) {
        // Load scheduled ticks relative to the same clock that AI cooldowns will read.
        server.getWorldData().overworldData().setGameTime(gameTime);
        Area loading = new Area(min, max);
        if (snapshotEntities) {
          // Snapshot items already use their ids in the first tick. Start their ids at 1
          // even when a previous scenario ran in this JVM.
          ScenarioEntities.continueIds(0);
          ParityHooks.seedLoads();
          ParityHooks.collectUnseeded();
        }
        // `setChunkForced` loads the chunk at once (`getChunk`), which already promotes chunks
        // and asks for their entities: those loads and the chunks' start of ticking wait for the
        // settle's flushes too. A chunk that started ticking here would unpack its stored ticks
        // in the order the workers finish, and that insertion order decides how
        // `LevelTicks.nextTickForContainer` iterates, so which chunk's ticks run first among
        // ticks of the same sub-tick order.
        ParityHooks.deferEntityLoads(true);
        deferTicking(level);
        // Missing chunks of the overworld come from the normal generator (Hybrid's scenario
        // world decorates them in this order too).
        if (level.dimension() == net.minecraft.world.level.Level.OVERWORLD) {
          predecorate(level, loading);
        }
        forceAndSettle(server, level, loading);
      } else {
        loadRegion(server, level, min, max, warmUp);
      }
      if (snapshot != null && !snapshotEntities) {
        // What chunk generation spawned: entity randoms and ids cannot match Hybrid's.
        List<Entity> spawned = new ArrayList<>();
        level.getAllEntities().forEach(spawned::add);
        for (Entity e : spawned) {
          // A discarded chest minecart drops its loot: the items would stay (frozen in the
          // chunks around the region) and hold ids that the scenario's entities skip.
          if (e instanceof ContainerEntity container) {
            container.setContainerLootTable(null);
            container.clearItemStacks();
          }
          e.discard();
        }
        server.drainEveryTask();
      }
      List<View> views = new ArrayList<>();
      List<Area> pendingNether = new ArrayList<>();
      if (scenario.has("views")) {
        if (!dimensions) {
          throw new IllegalArgumentException("views need \"dimensions\"");
        }
        for (JsonElement v : scenario.getAsJsonArray("views")) {
          JsonObject view = v.getAsJsonObject();
          JsonArray r = view.getAsJsonArray("region");
          View w = new View(view.get("dimension").getAsString(), pos(r.get(0)), pos(r.get(1)));
          ServerLevel viewLevel = server.level(w.dimension);
          if (snapshot != null) {
            // Like the region of a snapshot: without game ticks.
            Area loading = new Area(w.min, w.max);
            // Before the first visit, ticking generated lava can spawn drops that consume
            // entity seeds in the overworld. Keep observing the view from frame zero.
            if (freshNether && w.dimension.equals(NETHER)) {
              // Decorate before the first portal loads its exit. Neighbouring features
              // change which plants lava breaks, hence the ids of later item entities.
              predecorate(viewLevel, loading);
              pendingNether.add(loading);
              views.add(w);
              continue;
            }
            ParityHooks.deferEntityLoads(true);
            deferTicking(viewLevel);
            forceAndSettle(server, viewLevel, loading);
          } else {
            loadRegion(server, viewLevel, w.min, w.max, warmUp);
          }
          views.add(w);
        }
      }
      // What the setup of a snapshot's world with its entities dropped (leaf litter that cannot
      // stay in a chunk the snapshot lacks): unique entity seeds and a level random the scenario
      // has not seeded yet, so motion and position cannot match Hybrid's, which discards
      // them too.
      boolean dropped = false;
      for (Entity e : ParityHooks.takeUnseeded()) {
        if (e instanceof net.minecraft.world.entity.item.ItemEntity && !e.isRemoved()) {
          e.discard();
          dropped = true;
        }
      }
      if (dropped) {
        server.drainEveryTask();
      }
      // Discard warm-up time before the scenario starts.
      server.getWorldData().overworldData().setGameTime(gameTime);
      if (dimensions) {
        freshDragonFights(server);
      }
      Area area = new Area(min, max);

      // The setup may draw from the level random (blocks that schedule a random delay when
      // placed): it starts from the world seed, like Hybrid's new level.
      seedLevels(server, level, seed, dimensions, false);
      entities = new ScenarioEntities(server, server.overworld());
      entities.viewDistance = viewDistance;
      if (dimensions && snapshot != null && snapshotEntities) {
        // The snapshot's entities took the first ids while their chunks loaded: new entities
        // count on from the highest, like the server's level (an id taken twice would hide
        // one of the two from the level's entity lookup).
        int highest = 0;
        for (ServerLevel l : server.getAllLevels()) {
          for (Entity e : l.getAllEntities()) {
            highest = Math.max(highest, e.getId());
          }
        }
        ScenarioEntities.continueIds(highest);
      }
      // Drops from block updates during setup need their own stream, disjoint from tick UUIDs.
      ParityHooks.startStream(~seed);
      if (scenario.has("setup")) {
        for (JsonElement op : scenario.getAsJsonArray("setup")) {
          apply(levelOf(server, op.getAsJsonObject()), op.getAsJsonObject(), false);
        }
      }
      ParityHooks.stopStream();
      // Light is settled whenever a tick starts (see `ParityServer.settleLight`): after the
      // setup, the entities, the actions of a tick and the tick. Not across dimensions: chunks
      // generate there meanwhile, and waiting for their light would let more of them load.
      boolean settleLight = !dimensions;
      if (settleLight) {
        server.settleLight();
      }

      timeAndDifficulty(server, level, scenario);
      if (dimensions && normalEnd) {
        renumberEndCrystals(server);
      }
      entities.loadingPlayers = dimensions;
      entities.clientTickEnd =
          !scenario.has("client_tick_end") || scenario.get("client_tick_end").getAsBoolean();
      entities.playerState =
          scenario.has("player_state") && scenario.get("player_state").getAsBoolean();
      entities.sleepState =
          scenario.has("sleep_state") && scenario.get("sleep_state").getAsBoolean();
      entities.playerRng =
          scenario.has("player_rng") && scenario.get("player_rng").getAsBoolean();
      entities.progressState =
          scenario.has("progress_state") && scenario.get("progress_state").getAsBoolean();
      JsonArray specs = scenario.has("entities") ? scenario.getAsJsonArray("entities") : new JsonArray();
      // Players join first; then the level random starts from the world seed and the mobs come.
      for (int i = 0; i < specs.size(); i++) {
        JsonObject spec = specs.get(i).getAsJsonObject();
        if (spec.get("type").getAsString().equals("minecraft:player") && !spec.has("join")) {
          entities.player(spec, i);
        }
      }
      // The LCG of random tick positions starts from the seed too (Vanilla seeds it from a
      // thread-local random).
      seedLevels(server, level, seed, dimensions, true);
      if (world.has("overworld_random_state")) {
        server.overworld().getRandom().setSeed(world.get("overworld_random_state").getAsLong() ^ 0x5DEECE66DL);
      }
      for (int i = 0; i < specs.size(); i++) {
        JsonObject spec = specs.get(i).getAsJsonObject();
        if (!spec.get("type").getAsString().equals("minecraft:player")) {
          entities.mob(spec, i);
        }
      }
      if (settleLight) {
        server.settleLight();
      }
      ParityHooks.startStream(scenario.has("entity_seed") ? scenario.get("entity_seed").getAsLong() : seed);

      boolean light = scenario.has("light") && scenario.get("light").getAsBoolean();
      boolean levelRng = scenario.has("level_rng") && scenario.get("level_rng").getAsBoolean();
      // "client_view": true, or "events" (the Rust side also compares level and entity events).
      boolean clientView =
          scenario.has("client_view")
              && (scenario.get("client_view").getAsJsonPrimitive().isBoolean()
                  ? scenario.get("client_view").getAsBoolean()
                  : "events".equals(scenario.get("client_view").getAsString()));
      if (clientView && !dimensions) {
        throw new IllegalArgumentException("\"client_view\" needs \"dimensions\"");
      }
      // "client_classes": the packet classes the Rust side compares (packet_class.rs).
      java.util.Set<String> classPackets = new java.util.HashSet<>();
      if (scenario.has("client_classes")) {
        for (com.google.gson.JsonElement c : scenario.getAsJsonArray("client_classes")) {
          java.util.Set<String> packets = ScenarioEntities.CLASS_PACKETS.get(c.getAsString());
          if (packets == null) {
            throw new IllegalArgumentException("unknown client class " + c.getAsString());
          }
          classPackets.addAll(packets);
        }
      }
      if (!classPackets.isEmpty() && !dimensions) {
        throw new IllegalArgumentException("\"client_classes\" need \"dimensions\"");
      }
      entities.clientView = clientView;
      entities.classPackets = classPackets;
      Trace trace = new Trace(min, max, entities, light, levelRng, dimension, views, stream);
      trace.clientView = clientView || !classPackets.isEmpty();
      // Ticks the Rust side compares as sets: in a fixed order, not in the run-dependent order
      // they were scheduled in (decoration of neighbouring chunks).
      JsonObject worldSpec = scenario.has("world") ? scenario.getAsJsonObject("world") : null;
      trace.unorderedTicks =
          worldSpec != null
              && java.util.stream.Stream.of("generated", "unordered_ticks")
                  .anyMatch(k -> worldSpec.has(k) && worldSpec.get(k).getAsBoolean());
      trace.blockEntities =
          scenario.has("block_entities") && scenario.get("block_entities").getAsBoolean();
      trace.scores = scenario.has("scores") && scenario.get("scores").getAsBoolean();
      boolean feedback = scenario.has("feedback") && scenario.get("feedback").getAsBoolean();
      entities.clientAttributes =
          scenario.has("client_attributes") && scenario.get("client_attributes").getAsBoolean();
      entities.clientCombat =
          scenario.has("client_combat") && scenario.get("client_combat").getAsBoolean();
      entities.clientEffects =
          scenario.has("client_effects") && scenario.get("client_effects").getAsBoolean();
      entities.clientRecipes =
          scenario.has("client_recipes") && scenario.get("client_recipes").getAsBoolean();
      entities.clientParticles =
          scenario.has("client_particles") && scenario.get("client_particles").getAsBoolean();
      entities.clientWaypoints =
          scenario.has("client_waypoints") && scenario.get("client_waypoints").getAsBoolean();
      entities.clientPackets =
          scenario.has("client_packets") && scenario.get("client_packets").getAsBoolean();
      if (entities.clientPackets) {
        // The server's tick count is 0 at frame 0, as in Hybrid's scenario world: the game
        // time sync every 20 ticks (and all else it times) comes in the same ticks.
        Field tickCount = net.minecraft.server.MinecraftServer.class.getDeclaredField("tickCount");
        tickCount.setAccessible(true);
        tickCount.setInt(server, 0);
      }
      trace.frame(level, 0, true);
      int ticks = scenario.get("ticks").getAsInt();
      // `"checkpoint": {"tick": t, "dir": d}` (the resync of a session replay, #392): Vanilla's
      // state after tick t goes to d.
      JsonObject checkpoint =
          scenario.has("checkpoint") ? scenario.getAsJsonObject("checkpoint") : null;
      Map<ServerLevel, Area> playerAreas = new java.util.IdentityHashMap<>();
      JsonArray actions = scenario.has("actions") ? scenario.getAsJsonArray("actions") : null;
      // The actions by tick, in their order (a long session has thousands).
      Map<Integer, List<JsonObject>> actionsAt = new HashMap<>();
      if (actions != null) {
        for (JsonElement a : actions) {
          JsonObject action = a.getAsJsonObject();
          actionsAt.computeIfAbsent(action.get("tick").getAsInt(), t -> new ArrayList<>()).add(action);
        }
      }
      // `fresh_spawners`: a scenario of the custom spawners starts them fresh like a soak run.
      boolean freshSpawners =
          scenario.has("fresh_spawners") && scenario.get("fresh_spawners").getAsBoolean();
      if ((stream != null || freshSpawners) && warmUp) {
        freshCustomSpawners(server);
      }
      // Chunks the ticks load get their entities in the tick that asks for them.
      ParityHooks.pinEntityLoads(true);
      for (int tick = 1; tick <= ticks; tick++) {
        for (int i = 0; i < specs.size(); i++) {
          JsonObject spec = specs.get(i).getAsJsonObject();
          if (spec.has("join") && spec.get("join").getAsInt() == tick) {
            entities.player(spec, i);
          }
          if (spec.has("left") && spec.get("left").getAsInt() == tick) {
            entities.leave(spec.get("name").getAsString());
          }
        }
        entities.tick = tick;
        entities.clientBegin();
        if (actions != null) {
          boolean acted = false;
          for (JsonObject action : actionsAt.getOrDefault(tick, List.of())) {
            acted = true;
            String op = action.get("op").getAsString();
            if (op.equals("force") || op.equals("unforce")) {
              deferTicking(level);
              for (JsonElement c : action.getAsJsonArray("chunks")) {
                JsonArray xz = c.getAsJsonArray();
                area.add(xz.get(0).getAsInt(), xz.get(1).getAsInt());
                level.setChunkForced(xz.get(0).getAsInt(), xz.get(1).getAsInt(), op.equals("force"));
              }
              settle(server, level, area);
            } else if (op.equals("restart")) {
              if (dimensions) {
                throw new IllegalStateException("scenarios across dimensions cannot restart");
              }
              if (!specs.isEmpty()) {
                throw new IllegalStateException("scenarios with entities cannot restart");
              }
              // `stopServer` saves every level with its chunks and chunk tickets; the new
              // server loads them, and `prepareLevels` loads the chunks of the saved tickets.
              ParityHooks.pinEntityLoads(false);
              server.shutdown();
              server =
                  ParityServer.start(dir, seed, layers, biome, true, null, false, features);
              rules(server, scenario);
              level = server.level();
              timeAndDifficulty(server, level, scenario);
              level.getRandom().setSeed(seed);
              untilTicking(server, level, area);
              ParityHooks.pinEntityLoads(true);
            } else if (op.equals("bonemeal")) {
              // Bone meal used on the block (`BoneMealItem.growCrop`).
              BoneMealItem.growCrop(new ItemStack(Items.BONE_MEAL), level, pos(action.get("pos")));
            } else if (op.equals("hurt")) {
              entities.hurt(action);
            } else if (op.equals("use_item")
                || op.equals("interact")
                || op.equals("release_item")
                || op.equals("stab")
                || op.equals("attack_entity")) {
              entities.useItem(action, op);
            } else if (op.equals("lightning")) {
              strike(level, pos(action.get("pos")));
            } else if (op.equals("effect")) {
              entities.effect(action);
            } else if (op.equals("command")) {
              // As the server, at the origin of the overworld.
              net.minecraft.commands.CommandSourceStack source =
                  server.createCommandSourceStack().withPosition(Vec3.ZERO);
              String line = action.get("command").getAsString();
              if (feedback) {
                // `"feedback"`: what the source got (messages as their JSON) and its results.
                List<String> out = trace.feedback;
                out.add("/" + line);
                source =
                    source
                        .withSource(new Feedback(server, level, out))
                        .withCallback((success, result) -> out.add("result " + success + " " + result));
              }
              server.getCommands().performPrefixedCommand(source, line);
            } else if (op.equals("throw_potion")) {
              entities.throwPotion(action);
            } else if (op.equals("use") || op.equals("attack")) {
              entities.use(action, op.equals("attack"));
            } else if (op.equals("packet")) {
              entities.packet(action);
            } else {
              apply(levelOf(server, action), action, true);
            }
          }
          if (acted && settleLight) {
            server.settleLight();
          }
        }
        entities.clientEnd();
        if (dimensions) {
          if (!pendingNether.isEmpty() && !server.level(NETHER).players().isEmpty()) {
            ServerLevel nether = server.level(NETHER);
            for (Area loading : pendingNether) {
              ParityHooks.deferEntityLoads(true);
              deferTicking(nether);
              forceAndSettle(server, nether, loading);
            }
            pendingNether.clear();
          }
          settlePlayers(server, playerAreas);
        }
        server.step();
        if (settleLight) {
          server.settleLight();
        } else {
          server.settleChangedLight();
        }
        // The connection tick of the players (`ServerGamePacketListenerImpl.tick`), which the
        // server runs after the levels.
        entities.tickPlayers();
        trace.frame(level, tick, false);
        if (checkpoint != null && checkpoint.get("tick").getAsInt() == tick) {
          checkpointTo = Path.of(checkpoint.get("dir").getAsString());
          checkpointState = checkpointState(level, entities, tick);
        }
      }
      return trace.finish();
    } finally {
      ParityHooks.pinEntityLoads(false);
      if (entities != null) {
        entities.release();
      }
      server.shutdown();
      if (checkpointTo != null) {
        writeCheckpoint(dir, checkpointTo, checkpointState);
      }
      deleteTree(dir);
    }
  }

  /**
   * Vanilla's state after scenario tick {@code tick} as a session recording's checkpoint holds it
   * besides its world (#392): {@code scenario_tick}, {@code day_time}, {@code weather}, {@code
   * players}.
   */
  private static JsonObject checkpointState(ServerLevel level, ScenarioEntities entities, int tick) {
    JsonObject state = new JsonObject();
    state.addProperty("scenario_tick", tick);
    state.addProperty("day_time", level.getOverworldClockTime());
    state.addProperty(
        "weather", level.isThundering() ? "thunder" : level.isRaining() ? "rain" : "clear");
    state.add("players", entities.clientStates());
    return state;
  }

  /**
   * Writes a checkpoint into {@code to} from the stopped server's world in {@code dir}: {@code
   * world/} with the overworld's region, entity and POI files (Anvil, every chunk the replay
   * loaded; saved when the server stopped, which ran no further tick) and {@code state.json}.
   */
  private static void writeCheckpoint(Path dir, Path to, JsonObject state) throws IOException {
    Path dimensions = dir.resolve("world").resolve("dimensions");
    if (Files.exists(to)) {
      deleteTree(to);
    }
    // Like a session's checkpoint: the overworld in `world/`, the others in
    // `dimensions/<namespace>/<path>/` (#1124).
    try (Stream<Path> found = Files.walk(dimensions, 2)) {
      for (Path d : found.filter(p -> dimensions.relativize(p).getNameCount() == 2).toList()) {
        Path rel = dimensions.relativize(d);
        Path target =
            rel.toString().equals("minecraft/overworld")
                ? to.resolve("world")
                : to.resolve("dimensions").resolve(rel);
        for (String folder : new String[] {"region", "poi", "entities"}) {
          copyTree(d.resolve(folder), target.resolve(folder));
        }
      }
    }
    Files.writeString(to.resolve("state.json"), state + "\n");
  }

  /** The default game rules and the scenario's on top. */
  private static void rules(ParityServer server, JsonObject scenario) {
    Map<String, String> rules = new java.util.LinkedHashMap<>();
    for (String[] rule : DEFAULT_RULES) {
      rules.put(rule[0], rule[1]);
    }
    if (scenario.has("rules")) {
      for (Map.Entry<String, JsonElement> e : scenario.getAsJsonObject("rules").entrySet()) {
        rules.put(e.getKey(), e.getValue().getAsString());
      }
    }
    for (Map.Entry<String, String> rule : rules.entrySet()) {
      server.command("gamerule " + rule.getKey() + " " + rule.getValue());
    }
  }

  /** The scenario's time of day and difficulty. */
  private static void timeAndDifficulty(
      ParityServer server, ServerLevel level, JsonObject scenario) {
    // Always: with `advance_weather` the timers ran (and drew from the level random) during the
    // warm-up, whose length depends on wall time. Clear starts the cycle of a new world.
    String weather = scenario.has("weather") ? scenario.get("weather").getAsString() : "clear";
    boolean thunder = weather.equals("thunder");
    if (!thunder && !weather.equals("rain") && !weather.equals("clear")) {
      throw new IllegalArgumentException("unknown weather " + weather);
    }
    boolean rain = !weather.equals("clear");
    // Full rain (and thunder) at once instead of the client fade of 0.01 per tick.
    server.setWeatherParameters(0, rain ? 1_000_000 : 0, rain, thunder);
    level.setRainLevel(rain ? 1.0F : 0.0F);
    level.setThunderLevel(thunder ? 1.0F : 0.0F);
    if (scenario.has("time")) {
      server.command("time set " + scenario.get("time").getAsLong());
    }
    server.command(
        "difficulty "
            + (scenario.has("difficulty") ? scenario.get("difficulty").getAsString() : "normal"));
  }

  /**
   * The overworld's custom spawners (phantoms, patrols, cats, wandering traders) as before their
   * first tick: the warm-up ticks of a soak run with dimensions ran them a number of times that
   * depends on how fast the machine loads the chunks (#373); Hybrid's start fresh with the
   * scenario.
   */
  private static void freshCustomSpawners(ParityServer server) throws Exception {
    java.lang.reflect.Field list = ServerLevel.class.getDeclaredField("customSpawners");
    list.setAccessible(true);
    for (Object spawner : (List<?>) list.get(server.overworld())) {
      String counter =
          spawner instanceof net.minecraft.world.entity.npc.wanderingtrader.WanderingTraderSpawner
              ? "tickDelay"
              : "nextTick";
      java.lang.reflect.Field f;
      try {
        f = spawner.getClass().getDeclaredField(counter);
      } catch (NoSuchFieldException e) {
        // `VillageSiege` keeps no counter across days.
        continue;
      }
      f.setAccessible(true);
      f.setInt(spawner, counter.equals("tickDelay") ? 1200 : 0);
    }
  }

  /**
   * Decorates every chunk that forcing {@code area} decorates, one at a time in x, then z
   * order, before the forcing (#499): Vanilla runs the features steps of a snapshot's missing
   * chunks in the order its worker threads finish their terrain, which varies from run to run
   * (#388), and features write into the neighbours. Their terrain comes first, all at once (it
   * does not depend on the order). Hybrid's harness does the same ({@code
   * server_world::predecorate}). The tickets expire with the settle's first purge.
   */
  private static void predecorate(ServerLevel level, Area area) throws Exception {
    int ring = ChunkLevel.byStatus(ChunkStatus.FEATURES) - ChunkMap.FORCED_TICKET_LEVEL;
    Method future =
        ServerChunkCache.class.getDeclaredMethod(
            "getChunkFutureMainThread", int.class, int.class, ChunkStatus.class, boolean.class);
    future.setAccessible(true);
    List<CompletableFuture<?>> terrain = new ArrayList<>();
    for (int cx = area.minX - ring - 1; cx <= area.maxX + ring + 1; cx++) {
      for (int cz = area.minZ - ring - 1; cz <= area.maxZ + ring + 1; cz++) {
        terrain.add(
            (CompletableFuture<?>)
                future.invoke(level.getChunkSource(), cx, cz, ChunkStatus.TERRAIN, true));
      }
    }
    level.getServer().managedBlock(() -> terrain.stream().allMatch(CompletableFuture::isDone));
    for (int cx = area.minX - ring; cx <= area.maxX + ring; cx++) {
      for (int cz = area.minZ - ring; cz <= area.maxZ + ring; cz++) {
        level.getChunkSource().getChunk(cx, cz, ChunkStatus.FEATURES, true);
      }
    }
  }

  /**
   * Loads the region's chunks and their neighbours until they all tick. With {@code ticks} the
   * server steps meanwhile (warm-up ticks); otherwise only the chunk system and the entity
   * manager run ({@link #runChunkSystem}) and no game tick comes before the scenario. Over a
   * soak run's tens of thousands of ticks the warm-up's count would show: it moves Vanilla's
   * tick counters (autosave, the custom spawners, weather) by a number that depends on how fast
   * the machine loads the chunks.
   */
  private static void loadRegion(
      ParityServer server, ServerLevel level, BlockPos min, BlockPos max, boolean ticks)
      throws Exception {
    List<Long> chunks = new ArrayList<>();
    for (int cx = (min.getX() >> 4) - 1; cx <= (max.getX() >> 4) + 1; cx++) {
      for (int cz = (min.getZ() >> 4) - 1; cz <= (max.getZ() >> 4) + 1; cz++) {
        level.setChunkForced(cx, cz, true);
        level.getChunk(cx, cz);
        chunks.add(ChunkPos.pack(cx, cz));
      }
    }
    // Entities load asynchronously on the IO worker, which can be slow on a busy machine: wait
    // by wall time.
    long deadline = System.nanoTime() + 60_000_000_000L;
    while (true) {
      if (!ticks) {
        runChunkSystem(server, level);
      }
      if (chunks.stream().allMatch(c -> level.shouldTickBlocksAt(c) && level.areEntitiesLoaded(c))) {
        return;
      }
      if (System.nanoTime() > deadline) {
        throw new IllegalStateException("the scenario region does not become ticking");
      }
      if (ticks) {
        server.step();
      }
      Thread.sleep(1);
    }
  }

  /**
   * One round of the chunk system (distance manager, loads, unloads and saves), the entity
   * manager and every queued task, without a game tick.
   */
  private static void runChunkSystem(ParityServer server, ServerLevel level) throws Exception {
    level.getChunkSource().tick(() -> true, false);
    entityManager(level).tick();
    server.drainEveryTask();
  }

  private static PersistentEntitySectionManager<?> entityManager(ServerLevel level)
      throws ReflectiveOperationException {
    Field managerField = ServerLevel.class.getDeclaredField("entityManager");
    managerField.setAccessible(true);
    return (PersistentEntitySectionManager<?>) managerField.get(level);
  }

  private static void forceAndSettle(ParityServer server, ServerLevel level, Area loading)
      throws Exception {
    for (int cx = loading.minX; cx <= loading.maxX; cx++) {
      for (int cz = loading.minZ; cz <= loading.maxZ; cz++) {
        level.setChunkForced(cx, cz, true);
      }
    }
    settle(server, level, loading);
  }

  /** The chunks a settle checks: around every chunk a scenario forced or unforced. */
  private static final class Area {
    private int minX;
    private int minZ;
    private int maxX;
    private int maxZ;

    Area(BlockPos min, BlockPos max) {
      minX = (min.getX() >> 4) - 1;
      minZ = (min.getZ() >> 4) - 1;
      maxX = (max.getX() >> 4) + 1;
      maxZ = (max.getZ() >> 4) + 1;
    }

    Area(int x, int z) {
      minX = maxX = x;
      minZ = maxZ = z;
    }

    void add(int x, int z) {
      minX = Math.min(minX, x);
      minZ = Math.min(minZ, z);
      maxX = Math.max(maxX, x);
      maxZ = Math.max(maxZ, z);
    }
  }

  /**
   * Settles the chunks around every player of every level ({@link #settle}): the player tickets
   * go through a throttled dispatcher and the chunks generate on worker threads, so without it a
   * player's chunks become full (and spawn candidates, whose shuffle draws from the level random)
   * at a wall-time-dependent tick. The areas grow with every chunk a player stood in, so chunks a
   * player left unload before the tick too.
   */
  private static void settlePlayers(ParityServer server, Map<ServerLevel, Area> areas)
      throws Exception {
    int radius = viewDistance + 1;
    for (ServerLevel level : server.getAllLevels()) {
      for (net.minecraft.server.level.ServerPlayer p : level.players()) {
        int cx = p.getBlockX() >> 4;
        int cz = p.getBlockZ() >> 4;
        Area area = areas.computeIfAbsent(level, l -> new Area(cx, cz));
        area.add(cx - radius, cz - radius);
        area.add(cx + radius, cz + radius);
      }
      // The dragon fight's ticket (radius 9 around the origin while players are in the End):
      // its chunks would otherwise load in the background and tick from a wall-time-dependent
      // tick on. Hybrid's scenario world settles them in one step.
      if (level.getDragonFight() != null && !level.players().isEmpty()) {
        Area area = areas.computeIfAbsent(level, l -> new Area(0, 0));
        area.add(-DRAGON_ARENA, -DRAGON_ARENA);
        area.add(DRAGON_ARENA, DRAGON_ARENA);
      }
    }
    for (ServerLevel level : server.getAllLevels()) {
      Area area = areas.get(level);
      if (area != null) {
        settle(server, level, area);
      }
    }
  }

  /**
   * Runs the chunk system (distance manager, loads, unloads and saves) and the entity manager
   * without a game tick until every chunk of the area is as its ticket level says: full and with
   * its entities loaded up to full level, otherwise not accessible and without entities, and
   * dropped above the highest loaded level.
   */
  /**
   * Whether the settles start the chunks ticking by x, then z once everything is loaded
   * ({@link ParityHooks#tickingExecutor}): in a snapshot, whose chunks' generation left
   * post-processing and stored ticks behind. Hybrid's scenario world does the same.
   */
  private static boolean orderedTicking;

  private static void settle(ParityServer server, ServerLevel level, Area area) throws Exception {
    Method holder = ChunkMap.class.getDeclaredMethod("getVisibleChunkIfPresent", long.class);
    holder.setAccessible(true);
    ServerChunkCache source = level.getChunkSource();
    PersistentEntitySectionManager<?> manager = entityManager(level);
    long deadline = System.nanoTime() + 20_000_000_000L;
    // Chunk entity loads wait until every chunk is loaded or unloaded, then run in chunk order:
    // the entities take their ids (which `ItemEntity.tick` reads) in the same order every run.
    ParityHooks.deferEntityLoads(true);
    deferTicking(level);
    try {
      while (true) {
        runChunkSystem(server, level);
        if (ParityHooks.hasDeferredEntityLoads() && chunksSettled(level, source, area)) {
          ParityHooks.flushEntityLoads();
          continue;
        }
        // Not waiting for the entities: a chunk whose ticking promotion waits holds back the
        // status change that asks for its entities.
        if (ParityHooks.hasDeferredTicking()
            && chunksLoaded(level, source, area, false)
            && !ticketsPending(source)) {
          ParityHooks.flushTicking();
          continue;
        }
        String reason = unsettled(level, source, holder, area, manager);
        if (reason == null && ticketsPending(source)) {
          reason = "player tickets pending";
        }
        if (reason == null
            && !ParityHooks.hasDeferredEntityLoads()
            && !ParityHooks.hasDeferredTicking()) {
          return;
        }
        if (System.nanoTime() > deadline) {
          throw new IllegalStateException("the chunk system does not settle: " + reason);
        }
        Thread.sleep(1);
      }
    } finally {
      ParityHooks.deferEntityLoads(false);
      ParityHooks.flushEntityLoads();
      ParityHooks.deferTicking(false);
      ParityHooks.flushTicking();
      orderNewTickers(level);
    }
  }

  /**
   * The size of each level's {@code blockEntityTickers} when its chunks were last held back
   * from ticking ({@link #deferTicking}): the tickers after it were added by the chunks that
   * became full since.
   */
  private static final Map<ServerLevel, Integer> tickerMarks = new java.util.IdentityHashMap<>();

  /**
   * Holds back the start of ticking of the chunks that load from now on ({@link
   * ParityHooks#deferTicking}) and, in a snapshot, marks where the block entity tickers of
   * {@code level} stand.
   */
  private static void deferTicking(ServerLevel level) throws ReflectiveOperationException {
    ParityHooks.deferTicking(orderedTicking);
    if (orderedTicking) {
      tickerMarks.putIfAbsent(level, blockEntityTickers(level).size());
    }
  }

  /**
   * Puts the block entity tickers that chunks added since {@link #deferTicking} in the order of
   * their chunks, by x, then z (stable: a chunk's own tickers keep their order). Vanilla adds a
   * chunk's tickers when the chunk becomes full ({@code registerAllBlockEntitiesAfterLevelLoad}
   * in the main thread task of {@code ChunkStatusTasks.full}), in the order the loading threads
   * complete the chunks; the order decides which hopper of two chunks moves its items first and
   * so the sub-tick order of the comparator ticks they schedule. Hybrid's scenario world
   * does the same ({@code Level::order_new_tickers}).
   */
  private static void orderNewTickers(ServerLevel level) throws ReflectiveOperationException {
    Integer mark = tickerMarks.remove(level);
    if (mark == null) {
      return;
    }
    List<net.minecraft.world.level.block.entity.TickingBlockEntity> tickers =
        blockEntityTickers(level);
    tickers
        .subList(Math.min(mark, tickers.size()), tickers.size())
        .sort(
            Comparator.comparingInt(
                    (net.minecraft.world.level.block.entity.TickingBlockEntity t) ->
                        SectionPos.blockToSectionCoord(t.getPos().getX()))
                .thenComparingInt(t -> SectionPos.blockToSectionCoord(t.getPos().getZ())));
  }

  /** {@code Level.blockEntityTickers}. */
  @SuppressWarnings("unchecked")
  private static List<net.minecraft.world.level.block.entity.TickingBlockEntity>
      blockEntityTickers(ServerLevel level) throws ReflectiveOperationException {
    Field field = net.minecraft.world.level.Level.class.getDeclaredField("blockEntityTickers");
    field.setAccessible(true);
    return (List<net.minecraft.world.level.block.entity.TickingBlockEntity>) field.get(level);
  }

  /**
   * Runs the main thread's queued tasks until every chunk of {@code area} with a block ticking
   * ticket level ticks. {@code prepareLevels} only waits until the saved tickets' chunks are
   * full: their promotion to ticking, which unpacks their saved scheduled ticks at the game time
   * ({@code ServerLevel.startTickingChunk}), can still wait in the queue when it ends and then
   * runs in the first tick, after the game time advanced (every saved delay one tick longer).
   * Only tasks run, not the entity manager: the chunks' entities still load in the first tick.
   */
  private static void untilTicking(ParityServer server, ServerLevel level, Area area)
      throws Exception {
    ServerChunkCache source = level.getChunkSource();
    int ticking = ChunkLevel.byStatus(FullChunkStatus.BLOCK_TICKING);
    long deadline = System.nanoTime() + 20_000_000_000L;
    while (true) {
      server.drainTasks();
      boolean all = true;
      for (int x = area.minX; x <= area.maxX && all; x++) {
        for (int z = area.minZ; z <= area.maxZ && all; z++) {
          long pos = ChunkPos.pack(x, z);
          all =
              source.chunkMap.getDistanceManager().getChunkLevel(pos, false) > ticking
                  || level.shouldTickBlocksAt(pos);
        }
      }
      if (all) {
        return;
      }
      if (System.nanoTime() > deadline) {
        throw new IllegalStateException("the restarted level's forced chunks do not tick");
      }
      Thread.sleep(1);
    }
  }

  /** The fields of {@code ServerChunkCache}'s cache of the last chunks read. */
  private static final String[] CHUNK_CACHE = {"lastChunkPos", "lastChunkStatus", "lastChunk"};

  /** A copy of the chunk cache of {@code source} for {@link #restoreChunkCache}. */
  private static Object[] saveChunkCache(ServerChunkCache source) throws Exception {
    Object[] saved = new Object[CHUNK_CACHE.length];
    for (int i = 0; i < CHUNK_CACHE.length; i++) {
      Field f = ServerChunkCache.class.getDeclaredField(CHUNK_CACHE[i]);
      f.setAccessible(true);
      Object array = f.get(source);
      saved[i] = array instanceof long[] longs ? longs.clone() : ((Object[]) array).clone();
    }
    return saved;
  }

  /** Puts back the chunk cache {@link #saveChunkCache} copied. */
  private static void restoreChunkCache(ServerChunkCache source, Object[] saved) throws Exception {
    for (int i = 0; i < CHUNK_CACHE.length; i++) {
      Field f = ServerChunkCache.class.getDeclaredField(CHUNK_CACHE[i]);
      f.setAccessible(true);
      System.arraycopy(saved[i], 0, f.get(source), 0, java.lang.reflect.Array.getLength(saved[i]));
    }
  }

  /**
   * Whether every chunk of the area is accessible exactly when its ticket level is full, and
   * every accessible chunk has asked for its entities. A chunk is accessible once its full
   * future completes on a worker thread, but asks for its entities only when the main thread
   * runs the promotion task queued then: a flush before that would load its entities after
   * the others, and the entity ids would depend on the worker timing.
   */
  private static boolean chunksSettled(ServerLevel level, ServerChunkCache source, Area area) {
    return chunksLoaded(level, source, area, true);
  }

  /**
   * Whether every chunk around the area is accessible as its ticket level says, and with {@code
   * entities} also has its entities loaded (or held back) up to full level.
   */
  private static boolean chunksLoaded(
      ServerLevel level, ServerChunkCache source, Area area, boolean entities) {
    int margin = SETTLE_MARGIN;
    for (int x = area.minX - margin; x <= area.maxX + margin; x++) {
      for (int z = area.minZ - margin; z <= area.maxZ + margin; z++) {
        int ticketLevel = source.chunkMap.getDistanceManager().getChunkLevel(ChunkPos.pack(x, z), false);
        boolean full = ticketLevel <= ChunkLevel.byStatus(FullChunkStatus.FULL);
        if ((source.getChunkNow(x, z) != null) != full) {
          return false;
        }
        if (entities
            && full
            && !level.areEntitiesLoaded(ChunkPos.pack(x, z))
            && !ParityHooks.isEntityLoadDeferred(x, z)) {
          return false;
        }
      }
    }
    return true;
  }

  /**
   * Whether the throttled dispatcher of the player tickets still holds ticket changes that have
   * not reached the ticket storage.
   */
  private static boolean ticketsPending(ServerChunkCache source) throws Exception {
    Field f = net.minecraft.server.level.DistanceManager.class.getDeclaredField("ticketDispatcher");
    f.setAccessible(true);
    net.minecraft.server.level.ThrottlingChunkTaskDispatcher dispatcher =
        (net.minecraft.server.level.ThrottlingChunkTaskDispatcher)
            f.get(source.chunkMap.getDistanceManager());
    // hasWork() requires the executor to be running AND its queue to be nonempty. Between
    // tasks it sleeps briefly even with tickets queued, and the last task can still be
    // handing a ticket change to the main thread after it has left the queue.
    Field executor =
        net.minecraft.server.level.ChunkTaskDispatcher.class.getDeclaredField("dispatcher");
    executor.setAccessible(true);
    var worker = (net.minecraft.util.thread.PriorityConsecutiveExecutor) executor.get(dispatcher);
    Method active =
        net.minecraft.util.thread.AbstractConsecutiveExecutor.class.getDeclaredMethod("isRunning");
    active.setAccessible(true);
    if (worker.size() != 0 || (boolean) active.invoke(worker) || source.getPendingTasksCount() != 0) {
      return true;
    }
    Field running =
        net.minecraft.server.level.ThrottlingChunkTaskDispatcher.class.getDeclaredField(
            "chunkPositionsInExecution");
    running.setAccessible(true);
    return dispatcher.hasWork() || !((java.util.Collection<?>) running.get(dispatcher)).isEmpty();
  }

  /** Why the area is not settled yet, {@code null} once it is. */
  private static String unsettled(
      ServerLevel level, ServerChunkCache source, Method holder, Area area,
      PersistentEntitySectionManager<?> manager) throws Exception {
    int margin = SETTLE_MARGIN;
    for (int x = area.minX - margin; x <= area.maxX + margin; x++) {
      for (int z = area.minZ - margin; z <= area.maxZ + margin; z++) {
        long key = ChunkPos.pack(x, z);
        int ticketLevel = source.chunkMap.getDistanceManager().getChunkLevel(key, false);
        boolean full = ticketLevel <= ChunkLevel.byStatus(FullChunkStatus.FULL);
        boolean accessible = source.getChunkNow(x, z) != null;
        boolean entities = level.areEntitiesLoaded(key);
        Object h = holder.invoke(source.chunkMap, key);
        boolean dropped = ticketLevel <= ChunkLevel.MAX_LEVEL || h == null;
        boolean promoted =
            h == null || promoted(manager, (net.minecraft.server.level.ChunkHolder) h, ticketLevel);
        if (accessible != full || entities != full || !dropped || !promoted) {
          return String.format(
              "chunk %d, %d: level %d, accessible %b, entities %b, dropped %b, promoted %b",
              x, z, ticketLevel, accessible, entities, dropped, promoted);
        }
      }
    }
    return null;
  }

  /**
   * Whether the chunk is promoted (ticking, entity ticking) or demoted as its ticket level says.
   * {@code ChunkHolder.getFullStatus} only reads the ticket level: the promotions themselves
   * complete on worker threads and then run on the main thread, so on a busy host a chunk could
   * start the first tick without being ticking, and the shuffle of the spawn candidates
   * ({@code ServerChunkCache.tickChunks}, from the level random) drew fewer values. Demotions
   * take effect at once.
   */
  private static boolean promoted(
      PersistentEntitySectionManager<?> manager,
      net.minecraft.server.level.ChunkHolder holder,
      int ticketLevel) {
    FullChunkStatus status = ChunkLevel.fullStatus(ticketLevel);
    boolean ticking = holder.getTickingChunk() != null;
    boolean entityTicking =
        holder.getEntityTickingChunkFuture().getNow(null) instanceof
                net.minecraft.server.level.ChunkResult<?> r
            && r.isSuccess();
    // The status change (`ChunkMap.onFullChunkStatusChange`) runs on the main thread after the
    // future. Check its effect directly: ServerLevel.isPositionEntityTicking also requires
    // simulation range, which can be smaller than the view covered by loading tickets.
    boolean entitiesTick = manager.canPositionTick(holder.getPos().getWorldPosition());
    boolean wantEntities = status.isOrAfter(FullChunkStatus.ENTITY_TICKING);
    return ticking == status.isOrAfter(FullChunkStatus.BLOCK_TICKING)
        && entityTicking == wantEntities
        && entitiesTick == wantEntities;
  }

  /**
   * The {@code lightning} action: the strike of {@code ServerLevel.tickThunder} in the column of
   * {@code column}, without its chance roll and the random column.
   */
  private static void strike(ServerLevel level, BlockPos column) throws Exception {
    Method find = ServerLevel.class.getDeclaredMethod("findLightningTargetAround", BlockPos.class);
    find.setAccessible(true);
    BlockPos pos = (BlockPos) find.invoke(level, column);
    if (!level.isRainingAt(pos)) {
      return;
    }
    DifficultyInstance difficulty = level.getCurrentDifficultyAt(pos);
    boolean isTrap =
        level.getGameRules().get(GameRules.SPAWN_MOBS)
            && level.getRandom().nextDouble() < difficulty.getEffectiveDifficulty() * 0.01
            && !level.getBlockState(pos.below()).is(BlockTags.LIGHTNING_RODS);
    if (isTrap) {
      SkeletonHorse horse = EntityTypes.SKELETON_HORSE.create(level, EntitySpawnReason.EVENT);
      if (horse != null) {
        horse.setTrap(true);
        horse.setAge(0);
        horse.setPos(pos.getX(), pos.getY(), pos.getZ());
        level.addFreshEntity(horse);
      }
    }
    LightningBolt bolt = EntityTypes.LIGHTNING_BOLT.create(level, EntitySpawnReason.EVENT);
    if (bolt != null) {
      bolt.snapTo(Vec3.atBottomCenterOf(pos));
      bolt.setVisualOnly(isTrap);
      level.addFreshEntity(bolt);
    }
  }

  private static void apply(ServerLevel level, JsonObject op, boolean action) throws Exception {
    String kind = op.get("op").getAsString();
    BlockState state =
        BlockStateParser.parseForBlock(
                BuiltInRegistries.BLOCK, op.get("block").getAsString(), false)
            .blockState();
    switch (kind) {
      // Setup and `set`: no neighbour or shape updates, like placing a structure.
      case "set" -> level.setBlock(pos(op.get("pos")), state, Block.UPDATE_CLIENTS | Block.UPDATE_KNOWN_SHAPE);
      case "place" -> level.setBlock(pos(op.get("pos")), state, Block.UPDATE_ALL);
      case "fill" -> {
        BlockPos a = pos(op.get("from"));
        BlockPos b = pos(op.get("to"));
        int flags = action ? Block.UPDATE_ALL : Block.UPDATE_CLIENTS | Block.UPDATE_KNOWN_SHAPE;
        for (BlockPos p : BlockPos.betweenClosed(a, b)) {
          level.setBlock(p, state, flags);
        }
      }
      default -> throw new IllegalArgumentException("unknown scenario op " + kind);
    }
  }

  private static BlockPos pos(JsonElement e) {
    JsonArray a = e.getAsJsonArray();
    return new BlockPos(a.get(0).getAsInt(), a.get(1).getAsInt(), a.get(2).getAsInt());
  }

  /** {@code name[key=value,...]} with the properties sorted by name (Hybrid's state names). */
  public static String stateName(BlockState state) {
    String name = BuiltInRegistries.BLOCK.getKey(state.getBlock()).toString();
    List<Property<?>> props = new ArrayList<>(state.getProperties());
    if (props.isEmpty()) {
      return name;
    }
    props.sort(Comparator.comparing(Property::getName));
    StringBuilder sb = new StringBuilder(name).append('[');
    for (int i = 0; i < props.size(); i++) {
      if (i > 0) {
        sb.append(',');
      }
      sb.append(props.get(i).getName()).append('=').append(valueName(state, props.get(i)));
    }
    return sb.append(']').toString();
  }

  private static <T extends Comparable<T>> String valueName(BlockState state, Property<T> p) {
    return p.getName(state.getValue(p));
  }

  private static void copyTree(Path from, Path to) throws IOException {
    Files.createDirectories(to);
    if (!Files.isDirectory(from)) {
      return;
    }
    try (Stream<Path> files = Files.list(from)) {
      for (Path f : files.toList()) {
        if (Files.isRegularFile(f)) {
          Files.copy(f, to.resolve(f.getFileName().toString()));
        }
      }
    }
  }

  /**
   * Copies a snapshot's {@code data} folder {@code from} with its subfolders to {@code to}, all
   * but its chunk tickets ({@code minecraft/chunk_tickets.dat}); a missing {@code from} copies
   * nothing. A scenario's forced chunks are its own ({@code world.forced}, {@code force} and
   * {@code unforce}): the tickets a snapshot was saved with (the {@code /forceload} of a parity
   * world's preparation) would tick chunks the scenario does not hold, and every one of them
   * draws from the level random ({@code ServerLevel.tickChunk}). Hybrid's harness leaves them
   * out too ({@code server_world::folder::copy_snapshot_data}).
   */
  private static void copySnapshotData(Path from, Path to) throws IOException {
    copySnapshotData(from, to, from);
  }

  private static void copySnapshotData(Path from, Path to, Path root) throws IOException {
    if (!Files.isDirectory(from)) {
      return;
    }
    Files.createDirectories(to);
    try (Stream<Path> files = Files.list(from)) {
      for (Path f : files.toList()) {
        Path target = to.resolve(f.getFileName().toString());
        if (Files.isDirectory(f)) {
          copySnapshotData(f, target, root);
        } else if (Files.isRegularFile(f)
            && !root.relativize(f).equals(Path.of("minecraft", "chunk_tickets.dat"))) {
          Files.copy(f, target);
        }
      }
    }
  }

  private static void deleteTree(Path dir) throws IOException {
    try (Stream<Path> paths = Files.walk(dir)) {
      for (Path p : paths.sorted(Comparator.reverseOrder()).toList()) {
        Files.deleteIfExists(p);
      }
    }
  }

  /**
   * The source of a scenario's commands with {@code "feedback"}: like the server's own source
   * (accepts success and failure, informs the admins by {@code broadcast-console-to-ops}), but
   * each message goes into the frame as {@code "msg <json>"} (the component's network JSON).
   */
  private record Feedback(
      net.minecraft.server.MinecraftServer server, ServerLevel level, List<String> out)
      implements net.minecraft.commands.CommandSource {
    @Override
    public void sendSystemMessage(net.minecraft.network.chat.Component message) {
      out.add(
          "msg "
              + net.minecraft.network.chat.ComponentSerialization.CODEC
                  .encodeStart(
                      level.registryAccess().createSerializationContext(com.mojang.serialization.JsonOps.INSTANCE),
                      message)
                  .getOrThrow()
                  .toString());
    }

    @Override
    public boolean acceptsSuccess() {
      return true;
    }

    @Override
    public boolean acceptsFailure() {
      return true;
    }

    @Override
    public boolean shouldInformAdmins() {
      return server.shouldInformAdmins();
    }
  }

  /** The trace being written: palette and one JSON line per frame. */
  private static final class Trace {
    private final BlockPos min;
    private final BlockPos max;
    private final Map<String, Integer> palette = new HashMap<>();
    private final List<String> paletteOrder = new ArrayList<>();
    private final List<String> frames = new ArrayList<>();
    /** Palette index per block state (states are canonical objects). */
    private final Map<BlockState, Integer> stateIndex = new java.util.IdentityHashMap<>();
    /** Streamed traces: where the frames go, and how many palette entries went out. */
    private final java.io.PrintStream stream;
    private int streamedPalette;
    private final boolean light;
    private final boolean levelRng;
    private int[] last;
    /** Per section of the region ({@code SectionPos.asLong}): its {@link #section} at the last frame. */
    private final Map<Long, Object> sections = new HashMap<>();
    private final FriendlyByteBuf sectionBytes = new FriendlyByteBuf(Unpooled.buffer());
    private final ScenarioEntities names;
    /** The dimension of the region. */
    private final String dimension;
    private final List<View> views;
    /** Frames hold the players' packets ({@code "client_view"}, {@code "client_classes"}). */
    boolean clientView;
    boolean unorderedTicks;
    /** Frames hold the block entities of the region ({@code "block_entities"}, #244). */
    boolean blockEntities;
    /** Frames hold the scoreboard and the command storage ({@code "scores"}, #352). */
    boolean scores;
    /** The time before a command block's last output, as the trace writes it. */
    private static final java.util.regex.Pattern LAST_OUTPUT_TIME =
        java.util.regex.Pattern.compile("\"text\":\"\\[\\d\\d:\\d\\d:\\d\\d\\] \"");
    /**
     * An entity's UUID in a command block's last output ({@code show_entity} hover and
     * insertion, e.g. after {@code /summon}): random in Vanilla too, the trace writes
     * {@code "<uuid>"} (#397).
     */
    private static final java.util.regex.Pattern ENTITY_UUID = java.util.regex.Pattern.compile(
        "(\"uuid\":)\\[I;-?\\d+,-?\\d+,-?\\d+,-?\\d+\\]"
            + "|(\"insertion\":)\"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\"");
    /** The feedback of the commands before the frame's tick ({@code "feedback"}). */
    final List<String> feedback = new ArrayList<>();

    Trace(
        BlockPos min,
        BlockPos max,
        ScenarioEntities names,
        boolean light,
        boolean levelRng,
        String dimension,
        List<View> views,
        java.io.PrintStream stream) {
      this.stream = stream;
      this.min = min;
      this.max = max;
      this.names = names;
      this.light = light;
      this.levelRng = levelRng;
      this.dimension = dimension;
      this.views = views;
      if (stream != null) {
        stream.print("{\"format\":" + FORMAT + ",\"region\":");
        stream.println(region() + "}");
      }
    }

    private String region() {
      return "[[" + min.getX() + ',' + min.getY() + ',' + min.getZ() + "],["
          + max.getX() + ',' + max.getY() + ',' + max.getZ() + "]]";
    }

    private int index(BlockState state) {
      Integer i = stateIndex.get(state);
      if (i == null) {
        i = index(stateName(state));
        stateIndex.put(state, i);
      }
      return i;
    }

    private int index(String state) {
      return palette.computeIfAbsent(
          state,
          s -> {
            paletteOrder.add(s);
            return paletteOrder.size() - 1;
          });
    }

    /**
     * What a position reads as: its block state, or {@link #UNLOADED} in a chunk that is not
     * accessible (reading it would load it).
     */
    private static Object read(ServerLevel level, BlockPos p) {
      boolean loaded = level.getChunkSource().getChunkNow(p.getX() >> 4, p.getZ() >> 4) != null;
      return loaded ? level.getBlockState(p) : UNLOADED;
    }

    private int index(Object read) {
      return read instanceof BlockState state ? index(state) : index((String) read);
    }

    /**
     * The block container of section {@code cy} of the chunk at {@code cx, cz} as {@code
     * PalettedContainer.write} serializes it, {@link #UNLOADED_SECTION} if the chunk is not
     * accessible, {@code null} outside its sections. Equal bytes are equal block states, so a
     * section whose bytes did not change since the last frame reads the same everywhere.
     */
    private Object section(ServerLevel level, int cx, int cy, int cz) {
      LevelChunk chunk = level.getChunkSource().getChunkNow(cx, cz);
      if (chunk == null) {
        return UNLOADED_SECTION;
      }
      int index = chunk.getSectionIndexFromSectionY(cy);
      if (index < 0 || index >= chunk.getSections().length) {
        return null;
      }
      sectionBytes.clear();
      chunk.getSection(index).getStates().write(sectionBytes);
      byte[] bytes = new byte[sectionBytes.readableBytes()];
      sectionBytes.getBytes(0, bytes);
      return bytes;
    }

    private static boolean sameSection(Object a, Object b) {
      return a == b || (a instanceof byte[] x && b instanceof byte[] y && Arrays.equals(x, y));
    }

    /** Takes the state of every section of the region as the last frame's ({@link #section}). */
    private void rememberSections(ServerLevel level) {
      sections.clear();
      for (int cz = min.getZ() >> 4; cz <= max.getZ() >> 4; cz++) {
        for (int cx = min.getX() >> 4; cx <= max.getX() >> 4; cx++) {
          for (int cy = min.getY() >> 4; cy <= max.getY() >> 4; cy++) {
            sections.put(SectionPos.asLong(cx, cy, cz), section(level, cx, cy, cz));
          }
        }
      }
    }

    /**
     * Reads again the blocks of the sections that changed since the last frame ({@link
     * #section}) into {@link #last}; returns the indices of the blocks that changed, ascending.
     * New palette entries are added in that order, as a full scan in y, z, x order adds them.
     */
    private int[] rescan(ServerLevel level, int sx, int sz) {
      BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
      List<long[]> pending = new ArrayList<>();
      List<Object> reads = new ArrayList<>();
      for (int cz = min.getZ() >> 4; cz <= max.getZ() >> 4; cz++) {
        for (int cx = min.getX() >> 4; cx <= max.getX() >> 4; cx++) {
          for (int cy = min.getY() >> 4; cy <= max.getY() >> 4; cy++) {
            long key = SectionPos.asLong(cx, cy, cz);
            Object now = section(level, cx, cy, cz);
            if (now != null && sameSection(sections.get(key), now)) {
              continue;
            }
            sections.put(key, now);
            int x0 = Math.max(min.getX(), cx << 4);
            int x1 = Math.min(max.getX(), (cx << 4) + 15);
            int y0 = Math.max(min.getY(), cy << 4);
            int y1 = Math.min(max.getY(), (cy << 4) + 15);
            int z0 = Math.max(min.getZ(), cz << 4);
            int z1 = Math.min(max.getZ(), (cz << 4) + 15);
            for (int y = y0; y <= y1; y++) {
              for (int z = z0; z <= z1; z++) {
                for (int x = x0; x <= x1; x++) {
                  p.set(x, y, z);
                  Object read = read(level, p);
                  int i = ((y - min.getY()) * sz + (z - min.getZ())) * sx + (x - min.getX());
                  Integer known =
                      read instanceof BlockState state ? stateIndex.get(state) : palette.get(read);
                  if (known == null || known != last[i]) {
                    pending.add(new long[] {i, reads.size()});
                    reads.add(read);
                  }
                }
              }
            }
          }
        }
      }
      pending.sort(Comparator.comparingLong(e -> e[0]));
      int[] changed = new int[pending.size()];
      int n = 0;
      for (long[] e : pending) {
        int i = (int) e[0];
        int now = index(reads.get((int) e[1]));
        if (now != last[i]) {
          last[i] = now;
          changed[n++] = i;
        }
      }
      return Arrays.copyOf(changed, n);
    }

    /**
     * Records the frame of {@code tick}. The observation leaves the game as it was: its
     * {@code getChunkNow} reads put chunks into the chunk cache ({@code lastChunkPos}), which
     * decides whether a later {@code getBlockState} resets an {@code unknown} ticket, so the
     * cache is restored afterwards.
     */
    void frame(ServerLevel level, int tick, boolean full) throws Exception {
      long started = System.nanoTime();
      if (full) {
        setupNanos = started - recordStart;
      }
      Object[] cache = saveChunkCache(level.getChunkSource());
      try {
        observe(level, tick, full);
      } finally {
        restoreChunkCache(level.getChunkSource(), cache);
        observeNanos += System.nanoTime() - started;
      }
    }

    private void observe(ServerLevel level, int tick, boolean full) throws Exception {
      int sx = max.getX() - min.getX() + 1;
      int sy = max.getY() - min.getY() + 1;
      int sz = max.getZ() - min.getZ() + 1;
      boolean all = full || last == null;
      int[] blocks = all ? new int[sx * sy * sz] : last;
      int[] changed = all ? null : rescan(level, sx, sz);
      if (all) {
        BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
        int i = 0;
        for (int y = 0; y < sy; y++) {
          for (int z = 0; z < sz; z++) {
            for (int x = 0; x < sx; x++) {
              p.set(min.getX() + x, min.getY() + y, min.getZ() + z);
              blocks[i++] = index(read(level, p));
            }
          }
        }
        rememberSections(level);
      }
      StringBuilder sb = new StringBuilder("{\"tick\":").append(tick);
      if (stream != null && streamedPalette < paletteOrder.size()) {
        sb.append(",\"palette\":[");
        for (int j = streamedPalette; j < paletteOrder.size(); j++) {
          sb.append(j == streamedPalette ? "" : ",").append('"').append(paletteOrder.get(j)).append('"');
        }
        sb.append(']');
        streamedPalette = paletteOrder.size();
      }
      if (full) {
        // Run-length pairs (count, palette index) in y, z, x order.
        sb.append(",\"blocks\":[");
        int run = 0;
        boolean first = true;
        for (int j = 0; j < blocks.length; j++) {
          run++;
          if (j + 1 == blocks.length || blocks[j + 1] != blocks[j]) {
            sb.append(first ? "" : ",").append(run).append(',').append(blocks[j]);
            first = false;
            run = 0;
          }
        }
        sb.append(']');
      } else {
        sb.append(",\"changes\":[");
        boolean first = true;
        for (int j : changed) {
          {
            int x = j % sx;
            int z = j / sx % sz;
            int y = j / (sx * sz);
            sb.append(first ? "" : ",")
                .append('[')
                .append(min.getX() + x)
                .append(',')
                .append(min.getY() + y)
                .append(',')
                .append(min.getZ() + z)
                .append(',')
                .append(blocks[j])
                .append(']');
            first = false;
          }
        }
        sb.append(']');
      }
      last = blocks;
      sb.append(",\"block_ticks\":");
      ticks(sb, level, level.getBlockTicks(), b -> BuiltInRegistries.BLOCK.getKey(b).toString());
      sb.append(",\"fluid_ticks\":");
      ticks(sb, level, level.getFluidTicks(), f -> BuiltInRegistries.FLUID.getKey(f).toString());
      sb.append(",\"entities\":");
      entities(sb, level);
      if (light) {
        light(sb, level);
      }
      if (blockEntities) {
        blockEntities(sb, level);
      }
      if (scores) {
        scores(sb, level.getServer());
      }
      if (names.hasEntities() || levelRng) {
        sb.append(",\"level_rng\":").append(ScenarioEntities.state(level.getRandom()));
      }
      if (clientView) {
        sb.append(names.packets());
      }
      if (!feedback.isEmpty()) {
        sb.append(",\"feedback\":[");
        for (int f = 0; f < feedback.size(); f++) {
          sb.append(f == 0 ? "" : ",").append(new com.google.gson.JsonPrimitive(feedback.get(f)));
        }
        sb.append(']');
        feedback.clear();
      }
      if (stream != null) {
        stream.println(sb.append('}'));
        if (stream.checkError()) {
          throw new IOException("the trace stream is closed");
        }
      } else {
        frames.add(sb.append('}').toString());
      }
    }

    /**
     * The scoreboard and the command storage, sorted: {@code "score <objective> <holder>
     * <value>"} ({@code " unlocked"} for an enabled score; a UUID holder is {@code @uuid}: new
     * entities' UUIDs are random) and {@code "storage <id> <nbt>"} ({@link #canonical}).
     */
    private static void scores(StringBuilder sb, net.minecraft.server.MinecraftServer server) {
      List<String> out = new ArrayList<>();
      net.minecraft.world.scores.Scoreboard board = server.getScoreboard();
      for (net.minecraft.world.scores.ScoreHolder holder : board.getTrackedPlayers()) {
        String name = holder.getScoreboardName();
        if (name.matches("[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")) {
          name = "@uuid";
        }
        for (var e : board.listPlayerScores(holder).object2IntEntrySet()) {
          net.minecraft.world.scores.ReadOnlyScoreInfo info =
              board.getPlayerScoreInfo(holder, e.getKey());
          out.add("score " + e.getKey().getName() + " " + name + " " + e.getIntValue()
              + (info != null && !info.isLocked() ? " unlocked" : ""));
        }
      }
      net.minecraft.world.level.storage.CommandStorage storage = server.getCommandStorage();
      // Vanilla loads a namespace's storage when a command first reads it: every saved one is
      // listed, like Hybrid's (all loaded with the world).
      Path data = server.getWorldPath(net.minecraft.world.level.storage.LevelResource.ROOT).resolve("data");
      if (Files.isDirectory(data)) {
        try (Stream<Path> namespaces = Files.list(data)) {
          for (Path ns : namespaces.toList()) {
            if (Files.isRegularFile(ns.resolve("command_storage.dat"))) {
              storage.get(net.minecraft.resources.Identifier.fromNamespaceAndPath(
                  ns.getFileName().toString(), "parity"));
            }
          }
        } catch (IOException e) {
          throw new java.io.UncheckedIOException(e);
        }
      }
      storage.keys().forEach(id -> {
        StringBuilder b = new StringBuilder("storage ").append(id).append(' ');
        canonical(b, storage.get(id));
        out.add(b.toString());
      });
      out.sort(null);
      sb.append(",\"scores\":[");
      for (int i = 0; i < out.size(); i++) {
        sb.append(i == 0 ? "" : ",").append(new com.google.gson.JsonPrimitive(out.get(i)));
      }
      sb.append(']');
    }

    /**
     * The block entities of the region, sorted: {@code "x,y,z <nbt>"} with the canonical form
     * of {@code saveWithFullMetadata} ({@link #canonical}).
     */
    private void blockEntities(StringBuilder sb, ServerLevel level) {
      List<String> out = new ArrayList<>();
      for (int cx = min.getX() >> 4; cx <= max.getX() >> 4; cx++) {
        for (int cz = min.getZ() >> 4; cz <= max.getZ() >> 4; cz++) {
          net.minecraft.world.level.chunk.LevelChunk chunk =
              level.getChunkSource().getChunkNow(cx, cz);
          if (chunk == null) {
            continue;
          }
          for (var e : chunk.getBlockEntities().entrySet()) {
            BlockPos p = e.getKey();
            if (p.getX() < min.getX() || p.getY() < min.getY() || p.getZ() < min.getZ()
                || p.getX() > max.getX() || p.getY() > max.getY() || p.getZ() > max.getZ()) {
              continue;
            }
            StringBuilder b = new StringBuilder();
            b.append(p.getX()).append(',').append(p.getY()).append(',').append(p.getZ()).append(' ');
            canonical(b, e.getValue().saveWithFullMetadata(level.registryAccess()));
            // A command block's last output starts with the wall clock time (#352).
            String be = LAST_OUTPUT_TIME.matcher(b).replaceAll("\"text\":\"[time] \"");
            out.add(ENTITY_UUID.matcher(be).replaceAll(m -> java.util.regex.Matcher.quoteReplacement(
                (m.group(1) != null ? m.group(1) : m.group(2)) + "\"<uuid>\"")));
          }
        }
      }
      out.sort(null);
      sb.append(",\"block_entities\":[");
      for (int i = 0; i < out.size(); i++) {
        sb.append(i == 0 ? "" : ",").append(new com.google.gson.JsonPrimitive(out.get(i)));
      }
      sb.append(']');
    }

    /**
     * The canonical text of a tag, the same as {@code trace::canonical_nbt} on the Rust side:
     * compound keys sorted, {@code attributes} lists sorted by {@code id}, typed numbers ({@code 1b 2s 3 4L}), floats and doubles as
     * {@code 1.0f}/{@code 1.0d} when integral and small, else as their bit pattern
     * ({@code f:3fc00000}, {@code d:...}), strings quoted with {@code \\} and {@code "}
     * escaped.
     */
    static void canonical(StringBuilder sb, net.minecraft.nbt.Tag tag) {
      switch (tag) {
        case net.minecraft.nbt.CompoundTag c -> {
          List<String> keys = new ArrayList<>(c.keySet());
          keys.sort(null);
          sb.append('{');
          for (int i = 0; i < keys.size(); i++) {
            sb.append(i == 0 ? "" : ",");
            quote(sb, keys.get(i));
            sb.append(':');
            net.minecraft.nbt.Tag v = c.get(keys.get(i));
            if (keys.get(i).equals("attributes") && v instanceof net.minecraft.nbt.ListTag l) {
              // AttributeMap.pack lists the instances in identity-hash order: sorted by id.
              List<net.minecraft.nbt.Tag> sorted = new ArrayList<>(l);
              sorted.sort(java.util.Comparator.comparing(t -> t instanceof net.minecraft.nbt.CompoundTag ct
                  ? ct.getStringOr("id", "") : ""));
              net.minecraft.nbt.ListTag copy = new net.minecraft.nbt.ListTag();
              copy.addAll(sorted);
              v = copy;
            }
            canonical(sb, v);
          }
          sb.append('}');
        }
        case net.minecraft.nbt.ListTag l -> {
          sb.append('[');
          for (int i = 0; i < l.size(); i++) {
            sb.append(i == 0 ? "" : ",");
            canonical(sb, l.get(i));
          }
          sb.append(']');
        }
        case net.minecraft.nbt.ByteArrayTag a -> {
          sb.append("[B;");
          byte[] v = a.getAsByteArray();
          for (int i = 0; i < v.length; i++) {
            sb.append(i == 0 ? "" : ",").append(v[i]);
          }
          sb.append(']');
        }
        case net.minecraft.nbt.IntArrayTag a -> {
          sb.append("[I;");
          int[] v = a.getAsIntArray();
          for (int i = 0; i < v.length; i++) {
            sb.append(i == 0 ? "" : ",").append(v[i]);
          }
          sb.append(']');
        }
        case net.minecraft.nbt.LongArrayTag a -> {
          sb.append("[L;");
          long[] v = a.getAsLongArray();
          for (int i = 0; i < v.length; i++) {
            sb.append(i == 0 ? "" : ",").append(v[i]);
          }
          sb.append(']');
        }
        case net.minecraft.nbt.ByteTag b -> sb.append(b.value()).append('b');
        case net.minecraft.nbt.ShortTag s -> sb.append(s.value()).append('s');
        case net.minecraft.nbt.IntTag i -> sb.append(i.value());
        case net.minecraft.nbt.LongTag l -> sb.append(l.value()).append('L');
        case net.minecraft.nbt.FloatTag f -> {
          float v = f.value();
          if (v == Math.rint(v) && Math.abs(v) < 1.0e6f && Float.floatToRawIntBits(v) != 0x80000000) {
            sb.append((long) v).append(".0f");
          } else {
            sb.append("f:").append(Integer.toHexString(Float.floatToRawIntBits(v)));
          }
        }
        case net.minecraft.nbt.DoubleTag d -> {
          double v = d.value();
          if (v == Math.rint(v) && Math.abs(v) < 1.0e6 && Double.doubleToRawLongBits(v) != 0x8000000000000000L) {
            sb.append((long) v).append(".0d");
          } else {
            sb.append("d:").append(Long.toHexString(Double.doubleToRawLongBits(v)));
          }
        }
        case net.minecraft.nbt.StringTag s -> quote(sb, s.value());
        default -> sb.append(tag);
      }
    }

    private static void quote(StringBuilder sb, String s) {
      sb.append('"');
      for (int i = 0; i < s.length(); i++) {
        char c = s.charAt(i);
        if (c == '"' || c == '\\') {
          sb.append('\\');
        }
        sb.append(c);
      }
      sb.append('"');
    }

    /**
     * The settled light of the region as run-length pairs of {@code sky << 4 | block} in y, z, x
     * order: the light engine first runs until no task around the region is left.
     */
    private void light(StringBuilder sb, ServerLevel level) throws InterruptedException {
      ThreadedLevelLightEngine engine = level.getChunkSource().getLightEngine();
      while (true) {
        List<CompletableFuture<?>> pending = new ArrayList<>();
        for (int cx = (min.getX() >> 4) - 1; cx <= (max.getX() >> 4) + 1; cx++) {
          for (int cz = (min.getZ() >> 4) - 1; cz <= (max.getZ() >> 4) + 1; cz++) {
            pending.add(engine.waitForPendingTasks(cx, cz));
          }
        }
        while (!pending.stream().allMatch(CompletableFuture::isDone)) {
          engine.tryScheduleUpdate();
          Thread.sleep(1);
        }
        if (!engine.hasLightWork()) {
          break;
        }
      }
      sb.append(",\"light\":[");
      BlockPos.MutableBlockPos p = new BlockPos.MutableBlockPos();
      int previous = -1;
      int run = 0;
      boolean first = true;
      for (int y = min.getY(); y <= max.getY(); y++) {
        for (int z = min.getZ(); z <= max.getZ(); z++) {
          for (int x = min.getX(); x <= max.getX(); x++) {
            p.set(x, y, z);
            int level16 =
                level.getBrightness(LightLayer.SKY, p) << 4
                    | level.getBrightness(LightLayer.BLOCK, p);
            if (level16 != previous && run > 0) {
              sb.append(first ? "" : ",").append(run).append(',').append(previous);
              first = false;
              run = 0;
            }
            previous = level16;
            run++;
          }
        }
      }
      if (run > 0) {
        sb.append(first ? "" : ",").append(run).append(',').append(previous);
      }
      sb.append(']');
    }

    private boolean inside(BlockPos p) {
      return inside(p, min, max);
    }

    private static boolean inside(BlockPos p, BlockPos min, BlockPos max) {
      return p.getX() >= min.getX()
          && p.getY() >= min.getY()
          && p.getZ() >= min.getZ()
          && p.getX() <= max.getX()
          && p.getY() <= max.getY()
          && p.getZ() <= max.getZ();
    }

    /** Pending ticks in the region in drain order: [x, y, z, type, delay, priority]. */
    @SuppressWarnings("unchecked")
    private <T> void ticks(
        StringBuilder sb,
        ServerLevel level,
        LevelTicks<T> ticks,
        java.util.function.Function<T, String> name)
        throws Exception {
      Field f = LevelTicks.class.getDeclaredField("allContainers");
      f.setAccessible(true);
      Map<Long, LevelChunkTicks<T>> containers = (Map<Long, LevelChunkTicks<T>>) f.get(ticks);
      List<ScheduledTick<T>> all = new ArrayList<>();
      for (int cx = min.getX() >> 4; cx <= max.getX() >> 4; cx++) {
        for (int cz = min.getZ() >> 4; cz <= max.getZ() >> 4; cz++) {
          LevelChunkTicks<T> c = containers.get(ChunkPos.pack(cx, cz));
          if (c != null) {
            c.getAll().filter(t -> inside(t.pos())).forEach(all::add);
          }
        }
      }
      if (unorderedTicks) {
        all.sort(
            Comparator.<ScheduledTick<T>>comparingLong(ScheduledTick::triggerTick)
                .thenComparing(ScheduledTick::priority)
                .thenComparingLong(t -> t.pos().asLong())
                .thenComparing(t -> name.apply(t.type())));
      } else {
        all.sort(ScheduledTick.DRAIN_ORDER);
      }
      long now = level.getGameTime();
      sb.append('[');
      for (int i = 0; i < all.size(); i++) {
        ScheduledTick<T> t = all.get(i);
        sb.append(i == 0 ? "" : ",")
            .append('[')
            .append(t.pos().getX())
            .append(',')
            .append(t.pos().getY())
            .append(',')
            .append(t.pos().getZ())
            .append(",\"")
            .append(name.apply(t.type()))
            .append("\",")
            .append(t.triggerTick() - now)
            .append(',')
            .append(t.priority().getValue())
            .append(']');
      }
      sb.append(']');
    }

    /**
     * Entities in the region and the views: [type, x, y, z, dx, dy, dz] (doubles as bit
     * patterns); those outside the overworld with their {@code dim}.
     */
    private void entities(StringBuilder sb, ServerLevel level) {
      List<String> rows = new ArrayList<>();
      entities(rows, level, dimension, min, max);
      for (View view : views) {
        entities(rows, level.getServer().getLevel(
            net.minecraft.resources.ResourceKey.create(
                net.minecraft.core.registries.Registries.DIMENSION,
                net.minecraft.resources.Identifier.parse(view.dimension))),
            view.dimension, view.min, view.max);
      }
      rows.sort(Comparator.naturalOrder());
      sb.append('[').append(String.join(",", rows)).append(']');
    }

    private void entities(
        List<String> rows, ServerLevel level, String dim, BlockPos min, BlockPos max) {
      List<Entity> list = new ArrayList<>();
      level.getEntities(
          EntityTypeTest.forClass(Entity.class), e -> inside(e.blockPosition(), min, max), list);
      for (Entity e : list) {
        // A player moves by its client: its server-side motion is not part of the trace.
        Vec3 v = e instanceof Player ? Vec3.ZERO : e.getDeltaMovement();
        rows.add(
            "[\""
                + BuiltInRegistries.ENTITY_TYPE.getKey(e.getType())
                + "\","
                + Double.doubleToRawLongBits(e.getX())
                + ','
                + Double.doubleToRawLongBits(e.getY())
                + ','
                + Double.doubleToRawLongBits(e.getZ())
                + ','
                + Double.doubleToRawLongBits(v.x)
                + ','
                + Double.doubleToRawLongBits(v.y)
                + ','
                + Double.doubleToRawLongBits(v.z)
                + withDimension(names.detail(e), dim)
                + ']');
      }
    }

    /** The detail {@code ,{...}} with {@code "dim"} outside the overworld. */
    private static String withDimension(String detail, String dim) {
      if (dim.equals(OVERWORLD)) {
        return detail;
      }
      String d = "\"dim\":\"" + dim + '"';
      return detail.isEmpty() ? ",{" + d + "}" : ",{" + d + ',' + detail.substring(2);
    }

    String finish() {
      StringBuilder sb = new StringBuilder("{\"format\":").append(FORMAT);
      if (stream != null) {
        return "";
      }
      sb.append(",\n\"region\":").append(region()).append(",\n\"palette\":[");
      for (int i = 0; i < paletteOrder.size(); i++) {
        sb.append(i == 0 ? "\n" : ",\n").append('"').append(paletteOrder.get(i)).append('"');
      }
      sb.append("],\n\"frames\":[");
      for (int i = 0; i < frames.size(); i++) {
        sb.append(i == 0 ? "\n" : ",\n").append(frames.get(i));
      }
      return sb.append("]}\n").toString();
    }
  }
}
