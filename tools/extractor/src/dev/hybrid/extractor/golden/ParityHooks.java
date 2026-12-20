// Copyright Hannes Thöne. Licensed under the Apache License, Version 2.0.
package dev.hybrid.extractor.golden;

import java.lang.reflect.Field;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.TimeUnit;
import net.minecraft.core.Holder;
import net.minecraft.core.UUIDUtil;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.util.Mth;
import net.minecraft.util.RandomSource;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.EntitySpawnReason;
import net.minecraft.world.entity.EntitySpawnRequest;
import net.minecraft.world.entity.ai.village.poi.PoiType;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.chunk.storage.EntityStorage;
import net.minecraft.world.level.storage.ValueInput;

/**
 * The seeds {@link ParityAgent} puts into Vanilla.
 *
 * <p>Entity seeds (the contract Hybrid's scenario world follows, see
 * {@code crates/hybrid-test/src/scenario.rs}):
 *
 * <ul>
 *   <li>a scenario entity is created with its own {@code seed};
 *   <li>every entity created while the scenario runs (arrows, items, experience orbs, babies,
 *       naturally spawned mobs) takes the next {@code nextLong()} of a legacy random seeded with
 *       the scenario's {@code entity_seed}, in creation order;
 *   <li>an entity loaded from storage (a chunk's entities, with their passengers) takes the low
 *       64 bits of its stored UUID xor the level's game time, and no seed of the stream: Vanilla
 *       deserializes chunk entities in the order their IO completes, so a stream seed would
 *       depend on timing;
 *   <li>the seed replaces the entity's random at the end of the {@code Entity} constructor.
 * </ul>
 */
public final class ParityHooks {
  /**
   * The seed of every shuffled behaviour list's random (and the wandering trader spawner's)
   * while a scenario runs.
   */
  static final long SHUFFLE_SEED = 0x5348_5546L;

  private static long unique;
  private static boolean scenario;
  private static RandomSource stream;
  private static boolean seedLoads;
  private static Long next;
  private static List<Entity> unseeded;
  private static final ThreadLocal<Long> LOAD_SEED = new ThreadLocal<>();
  private static boolean deferLoads;
  private static boolean pinLoads;
  private static boolean flushing;
  private static final List<DeferredLoad> deferred = new ArrayList<>();
  private static final java.util.ArrayDeque<Long> spawnSeeds = new java.util.ArrayDeque<>();

  private record DeferredLoad(
      EntityStorage storage, ChunkPos pos, CompletableFuture<Object> future) {}

  private static boolean deferTicking;
  private static final List<DeferredTicking> deferredTicking = new ArrayList<>();

  private record DeferredTicking(int x, int z, Runnable task) {}

  private ParityHooks() {}

  /** Replaces {@code RandomSupport.generateUniqueSeed()}: the same sequence on every run. */
  public static synchronized long uniqueSeed() {
    unique++;
    return unique * 0x9E3779B97F4A7C15L;
  }

  /** The unique seeds taken so far. */
  static synchronized long uniqueCount() {
    return unique;
  }

  /** Sets the unique seeds taken so far (work outside the scenario took some). */
  static synchronized void uniqueCount(long count) {
    unique = count;
  }

  /**
   * Replaces {@code RandomSource.create()} in the {@code ShufflingList} and {@code
   * WanderingTraderSpawner} constructors: while a scenario runs, every such random starts from
   * {@link #SHUFFLE_SEED}, so the shuffles of gate behaviours do not depend on the order the
   * lists were created in. The unique seed is still taken, so the seeds of all other randoms
   * stay the same.
   */
  public static synchronized RandomSource shuffleRandom() {
    long seed = uniqueSeed();
    return RandomSource.create(scenario ? SHUFFLE_SEED : seed);
  }

  /**
   * PlayerSpawnFinder uses thread-local randomness outside the unique seed stream: in a
   * scenario, the next of {@link #spawnSeeds}, then {@link #SHUFFLE_SEED}.
   */
  public static synchronized RandomSource spawnRandom() {
    if (!scenario) {
      return RandomSource.createThreadLocalInstance();
    }
    Long seed = spawnSeeds.poll();
    return RandomSource.create(seed != null ? seed : SHUFFLE_SEED);
  }

  /** The seeds of the next spawn searches' randoms, in order ({@code world.spawn_seeds}). */
  public static synchronized void spawnSeeds(List<Long> seeds) {
    spawnSeeds.clear();
    spawnSeeds.addAll(seeds);
  }

  /**
   * Replaces {@code RandomSource.create()} in the {@code Raid} constructors: once the entity seed
   * stream runs, a raid's random is seeded with its next value (Hybrid's {@code Raid::new}
   * takes the next entity seed). The unique seed is still taken, so the seeds of all other
   * randoms stay the same.
   */
  public static synchronized RandomSource raidRandom() {
    long seed = uniqueSeed();
    return RandomSource.create(stream != null ? stream.nextLong() : seed);
  }

  /**
   * Replaces {@code Collections.shuffle(list)}, which draws from an unseeded JVM wide random:
   * while a scenario runs, every such shuffle uses a new {@code java.util.Random} seeded with
   * {@link #SHUFFLE_SEED}, as Hybrid's scenario world does.
   */
  public static synchronized void shuffle(java.util.List<?> list) {
    if (scenario) {
      java.util.Collections.shuffle(list, new java.util.Random(SHUFFLE_SEED));
    } else {
      java.util.Collections.shuffle(list);
    }
  }

  /**
   * Replaces {@code Collectors.toSet()} where Vanilla collects {@code Pair<Holder<PoiType>,
   * BlockPos>}: a set in the stream's order instead of the identity hash order of the holders.
   */
  public static <T> java.util.stream.Collector<T, ?, java.util.Set<T>> orderedSet() {
    return java.util.stream.Collectors.toCollection(java.util.LinkedHashSet::new);
  }

  /**
   * Replaces {@code Maps.newHashMap()} for {@code PoiSection.byType}: a map that visits its
   * {@code Holder<PoiType>} keys in registry order instead of their identity hash order.
   */
  @SuppressWarnings("unchecked")
  /**
   * A set of chunk holders visited by x, then z: those whose changes the chunk cache broadcasts
   * and those whose ticket level changed ({@code DistanceManager.chunksToUpdateFutures}).
   * Vanilla's sets visit them in identity hash order, which changes from JVM run to JVM run.
   */
  public static <T> java.util.Set<T> holderSet(java.util.Set<T> vanilla) {
    return new java.util.TreeSet<>(
        Comparator.comparingInt(
                (T h) -> ((net.minecraft.server.level.ChunkHolder) h).getPos().x())
            .thenComparingInt(h -> ((net.minecraft.server.level.ChunkHolder) h).getPos().z()));
  }

  public static <K, V> java.util.Map<K, V> poiTypeMap() {
    return new java.util.TreeMap<>(
        Comparator.comparingInt(
            k ->
                BuiltInRegistries.POINT_OF_INTEREST_TYPE.getId(
                    ((Holder<PoiType>) k).value())));
  }

  /**
   * Replaces the {@code activeEffects} map of a new {@code LivingEntity}: its effects in
   * registry order, as Hybrid keeps them, instead of their holders' identity hash order.
   */
  @SuppressWarnings("unchecked")
  public static <K, V> java.util.Map<K, V> effectMap(java.util.Map<K, V> map) {
    java.util.Map<K, V> sorted =
        new java.util.TreeMap<>(
            Comparator.comparingInt(
                k ->
                    BuiltInRegistries.MOB_EFFECT.getId(
                        ((Holder<net.minecraft.world.effect.MobEffect>) k).value())));
    sorted.putAll(map);
    return sorted;
  }

  /** Starts a scenario: unique seeds from the start, no entity stream yet. */
  public static synchronized void reset() {
    scenario = true;
    unique = 0;
    stream = null;
    seedLoads = false;
    next = null;
    pinLoads = false;
    spawnSeeds.clear();
    unseeded = null;
  }

  /**
   * From now on, entities loaded from storage are seeded from their UUID and the game time even
   * before the entity stream starts: the snapshot's own entities ({@code world.entities}) load
   * while its chunks load.
   */
  public static synchronized void seedLoads() {
    seedLoads = true;
  }

  /**
   * From now on, collects the entities created with a unique seed (not loaded, no stream seed)
   * for {@link #takeUnseeded}: what the setup of a snapshot's world spawns (Hybrid's {@code
   * ParitySeeds::collect_unseeded}).
   */
  public static synchronized void collectUnseeded() {
    unseeded = new ArrayList<>();
  }

  /** The entities collected since {@link #collectUnseeded}; the collection stops. */
  public static synchronized List<Entity> takeUnseeded() {
    List<Entity> taken = unseeded != null ? unseeded : List.of();
    unseeded = null;
    return taken;
  }

  /** The seed of the next entity created (a scenario entity). */
  public static synchronized void seedNext(long seed) {
    next = seed;
  }

  /** From now on, new entities take their seeds from a stream seeded with {@code seed}. */
  public static synchronized void startStream(long seed) {
    stream = RandomSource.create(seed);
  }

  public static synchronized void stopStream() {
    stream = null;
  }

  /**
   * Called at the start of {@code EntityType.create(ValueInput, Level, EntitySpawnRequest)}: in a
   * scenario, an entity loaded from storage is seeded from its UUID and the game time.
   */
  public static synchronized void loading(Object input, Object level, Object request) {
    LOAD_SEED.remove();
    if ((stream == null && !seedLoads)
        || ((EntitySpawnRequest) request).reason() != EntitySpawnReason.LOAD) {
      return;
    }
    long uuid =
        ((ValueInput) input).read("UUID", UUIDUtil.CODEC).map(UUID::getLeastSignificantBits).orElse(0L);
    LOAD_SEED.set(uuid ^ ((Level) level).getGameTime());
  }

  /** Called when {@code EntityType.create(ValueInput, Level, EntitySpawnRequest)} returns. */
  public static void loaded() {
    LOAD_SEED.remove();
  }

  /**
   * Holds back every chunk entity load ({@code EntityStorage.loadEntities}) from now on until
   * {@link #flushEntityLoads}, or lets them through again.
   */
  public static synchronized void deferEntityLoads(boolean defer) {
    deferLoads = defer;
  }

  /**
   * While the scenario ticks: holds back every chunk entity load until the server goes idle
   * after the tick ({@link #runPinnedEntityLoads}), or lets them through again (and runs the held
   * back ones).
   *
   * <p>Vanilla asks for a chunk's entities when the chunk becomes accessible, reads them on its
   * IO worker and deserializes them on the server's task queue; the next entity management adds
   * them. When that happens depends on the IO timing: a chunk a tick loads (a liquid that reads
   * the chunk beside it, a player's new chunks) has its entities from the next tick on, or from a
   * later one. Pinned, they always come with the next tick, as on a server whose IO keeps up.
   */
  public static void pinEntityLoads(boolean pin) {
    synchronized (ParityHooks.class) {
      pinLoads = pin;
    }
    if (!pin) {
      loadHeldBack();
    }
  }

  /**
   * Called by {@link ParityServer#step} once the tick and the tasks after it ran: with pinned
   * loads (outside a settle), deserializes the entities of the held back loads into the entity
   * managers' inboxes, which the next tick adds.
   */
  public static void runPinnedEntityLoads() {
    synchronized (ParityHooks.class) {
      if (!pinLoads || deferLoads) {
        return;
      }
    }
    loadHeldBack();
  }

  /**
   * Runs the held back entity loads on this thread, the server thread, in chunk order, and hands
   * each chunk's entities to the manager's inbox.
   *
   * <p>{@code EntityStorage.loadEntities} reads the chunk on the IO worker and deserializes its
   * entities on the server's own task queue (its {@code entityDeserializerQueue} runs on the
   * server), so waiting for its future here would wait for this thread. The read still runs on
   * the IO worker; the deserialization (the method that turns the read tag into the chunk's
   * entities, found by its parameters) runs here, on the thread
   * where Vanilla runs it too. Outside the lock: the IO worker and the entity hooks take it.
   */
  private static void loadHeldBack() {
    List<DeferredLoad> loads;
    synchronized (ParityHooks.class) {
      if (deferred.isEmpty()) {
        return;
      }
      loads = new ArrayList<>(deferred);
      deferred.clear();
    }
    loads.sort(
        Comparator.comparingInt((DeferredLoad l) -> l.pos().x()).thenComparingInt(l -> l.pos().z()));
    for (DeferredLoad load : loads) {
      try {
        load.future().complete(loadNow(load.storage(), load.pos()));
      } catch (ReflectiveOperationException | java.util.concurrent.TimeoutException e) {
        throw new IllegalStateException("pinned entity load of " + load.pos() + ": " + e, e);
      } catch (java.util.concurrent.ExecutionException e) {
        // As Vanilla's failed load: the manager reports it and marks the chunk failed.
        load.future().completeExceptionally(e.getCause());
      } catch (InterruptedException e) {
        Thread.currentThread().interrupt();
        throw new IllegalStateException("pinned entity load interrupted", e);
      }
    }
  }

  /** {@code EntityStorage.loadEntities(pos)} with the deserialization on this thread. */
  private static Object loadNow(EntityStorage storage, ChunkPos pos)
      throws ReflectiveOperationException,
          InterruptedException,
          java.util.concurrent.ExecutionException,
          java.util.concurrent.TimeoutException {
    Field emptyChunks = EntityStorage.class.getDeclaredField("emptyChunks");
    emptyChunks.setAccessible(true);
    if (((it.unimi.dsi.fastutil.longs.LongSet) emptyChunks.get(storage)).contains(pos.pack())) {
      Method empty = EntityStorage.class.getDeclaredMethod("emptyChunk", ChunkPos.class);
      empty.setAccessible(true);
      return empty.invoke(null, pos);
    }
    Field regions = EntityStorage.class.getDeclaredField("simpleRegionStorage");
    regions.setAccessible(true);
    Object tag =
        ((net.minecraft.world.level.chunk.storage.SimpleRegionStorage) regions.get(storage))
            .read(pos)
            .get(60, TimeUnit.SECONDS);
    Method deserialize = null;
    for (Method m : EntityStorage.class.getDeclaredMethods()) {
      Class<?>[] params = m.getParameterTypes();
      if (params.length == 2
          && params[0] == ChunkPos.class
          && params[1] == java.util.Optional.class) {
        deserialize = m;
      }
    }
    if (deserialize == null) {
      throw new NoSuchMethodException("EntityStorage: no (ChunkPos, Optional) deserializer");
    }
    deserialize.setAccessible(true);
    try {
      return deserialize.invoke(storage, pos, tag);
    } catch (java.lang.reflect.InvocationTargetException e) {
      throw new java.util.concurrent.ExecutionException(e.getCause());
    }
  }

  /** Whether entity loads wait for {@link #flushEntityLoads}. */
  public static synchronized boolean hasDeferredEntityLoads() {
    return !deferred.isEmpty();
  }

  /** Whether the entity load of chunk {@code pos} is held back for {@link #flushEntityLoads}. */
  public static synchronized boolean isEntityLoadDeferred(int x, int z) {
    for (DeferredLoad load : deferred) {
      if (load.pos().x() == x && load.pos().z() == z) {
        return true;
      }
    }
    return false;
  }

  /**
   * Called at the start of {@code EntityStorage.loadEntities}: while loads are deferred, the
   * load is held back and its future returned, otherwise {@code null} (the load runs).
   */
  public static synchronized CompletableFuture<Object> deferEntityLoad(Object storage, Object pos) {
    if ((!deferLoads && !pinLoads) || flushing) {
      return null;
    }
    CompletableFuture<Object> future = new CompletableFuture<>();
    deferred.add(new DeferredLoad((EntityStorage) storage, (ChunkPos) pos, future));
    return future;
  }

  /**
   * Runs the held back entity loads one after the other, ordered by chunk position: each starts
   * once the one before it has deserialized its entities, so the entities are created (and take
   * their entity ids) in the same order on every run, whatever order the IO completes in.
   */
  public static synchronized void flushEntityLoads() {
    List<DeferredLoad> loads = new ArrayList<>(deferred);
    deferred.clear();
    loads.sort(
        Comparator.comparingInt((DeferredLoad l) -> l.pos().x()).thenComparingInt(l -> l.pos().z()));
    CompletableFuture<?> chain = CompletableFuture.completedFuture(null);
    for (DeferredLoad load : loads) {
      chain =
          chain.thenCompose(
              v -> {
                CompletableFuture<?> started;
                synchronized (ParityHooks.class) {
                  flushing = true;
                  try {
                    started = load.storage().loadEntities(load.pos());
                  } finally {
                    flushing = false;
                  }
                }
                return started.whenComplete(
                    (entities, error) -> {
                      if (error != null) {
                        load.future().completeExceptionally(error);
                      } else {
                        load.future().complete(entities);
                      }
                    });
              });
    }
  }

  /** Mixed into a stream seed for the entity's UUID (Hybrid's {@code UUID_SALT}). */
  private static final long UUID_SALT = 0x5555555555555555L;

  /** Called at the end of the {@code Entity} constructor. */
  public static synchronized void entityCreated(Object entity) {
    Entity e = (Entity) entity;
    Long load = LOAD_SEED.get();
    if (load != null) {
      LOAD_SEED.remove();
      e.getRandom().setSeed(load);
    } else if (next != null) {
      e.getRandom().setSeed(next);
      next = null;
    } else if (stream != null) {
      long seed = stream.nextLong();
      e.getRandom().setSeed(seed);
      // The UUID came from a unique seed; since 26.4 it seeds what orbs and fishing hooks
      // draw (setSynchronizedRandomSeed). Hybrid derives it from the stream seed the same
      // way.
      e.setUUID(Mth.createInsecureUUID(RandomSource.create(seed ^ UUID_SALT)));
    } else if (unseeded != null) {
      unseeded.add(e);
    }
  }


  /**
   * Replaces the main thread executor of {@code ChunkMap.prepareTickingChunk}: while {@link
   * #deferTicking} is on, the task that post-processes a chunk's generation and unpacks its
   * stored ticks ({@code postProcessGeneration}, {@code startTickingChunk}) waits for {@link
   * #flushTicking}, which runs the waiting ones by x, then z. Vanilla runs them in the order its
   * loading threads complete the chunks' neighbours; the order decides the sub-tick order of
   * the ticks they schedule and so which of two neighbouring leaves updates first.
   */
  public static java.util.concurrent.Executor tickingExecutor(
      java.util.concurrent.Executor vanilla, Object holder) {
    ChunkPos pos = ((net.minecraft.server.level.ChunkHolder) holder).getPos();
    return task -> {
      synchronized (ParityHooks.class) {
        if (deferTicking) {
          deferredTicking.add(new DeferredTicking(pos.x(), pos.z(), task));
          return;
        }
      }
      vanilla.execute(task);
    };
  }

  /** Whether chunks that become ticking wait for {@link #flushTicking}. */
  public static synchronized void deferTicking(boolean defer) {
    deferTicking = defer;
  }

  /** Whether chunks wait to start ticking. */
  public static synchronized boolean hasDeferredTicking() {
    return !deferredTicking.isEmpty();
  }

  /** Starts the waiting chunks ticking, by x, then z (on the main thread). */
  public static void flushTicking() {
    List<DeferredTicking> tasks;
    synchronized (ParityHooks.class) {
      tasks = new ArrayList<>(deferredTicking);
      deferredTicking.clear();
    }
    tasks.sort(Comparator.comparingInt(DeferredTicking::x).thenComparingInt(DeferredTicking::z));
    for (DeferredTicking t : tasks) {
      t.task().run();
    }
  }
}
