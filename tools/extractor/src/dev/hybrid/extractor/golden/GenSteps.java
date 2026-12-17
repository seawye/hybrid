package dev.hybrid.extractor.golden;

import java.lang.reflect.Method;
import java.util.Map;
import java.util.Set;
import net.minecraft.core.Holder;
import net.minecraft.server.level.WorldGenRegion;
import net.minecraft.util.context.ContextMap;
import net.minecraft.world.level.ChunkPos;
import net.minecraft.world.level.LevelHeightAccessor;
import net.minecraft.world.level.biome.Biome;
import net.minecraft.world.level.biome.NoiseBiomeChunk;
import net.minecraft.world.level.biome.NoiseBiomeResolver;
import net.minecraft.world.level.chunk.CarvingMask;
import net.minecraft.world.level.chunk.ChunkAccess;
import net.minecraft.world.level.chunk.ChunkGenerator;
import net.minecraft.world.level.chunk.PalettedContainerFactory;
import net.minecraft.world.level.chunk.ProtoChunk;
import net.minecraft.world.level.chunk.status.ChunkStatus;
import net.minecraft.world.level.levelgen.Beardifier;
import net.minecraft.world.level.levelgen.ChunkTerrainBuilder;
import net.minecraft.world.level.levelgen.Heightmap;
import net.minecraft.world.level.levelgen.NoiseBasedChunkGenerator;
import net.minecraft.world.level.levelgen.NoiseChunk;
import net.minecraft.world.level.levelgen.NoiseGeneratorSettings;
import net.minecraft.world.level.levelgen.NoiseSettings;
import net.minecraft.world.level.levelgen.RandomState;
import net.minecraft.world.level.levelgen.blending.Blender;
import net.minecraft.world.level.levelgen.densityfunction.DensityVolume;

/**
 * The 26.4 chunk pipeline up to {@code terrain}, as {@code ChunkStatusTasks} runs it, for chunks
 * the harness owns (no level, no region): {@code noise_biomes} (4x4x4 noise biomes from the
 * climate), {@code biomes} (per-block biomes upscaled from the noise biomes of the chunk and its
 * neighbours) and {@code terrain} (noise, material rules and the carving mask in one pass, then
 * the final heightmaps primed and copied into the worldgen ones).
 */
final class GenSteps {
  private GenSteps() {}

  /** Status {@code noise_biomes}. */
  static void noiseBiomes(ChunkGenerator generator, RandomState randomState, ProtoChunk chunk,
      PalettedContainerFactory factory) {
    generator.createNoiseBiomes(randomState, Blender.empty(), chunk, factory).join();
    chunk.setPersistedStatus(ChunkStatus.NOISE_BIOMES);
  }

  /**
   * The noise biomes of {@code chunks} (keyed by packed position) as {@code makeNoiseBiomeResolver}
   * reads them: a chunk's own noise biomes while it has them, else its per-block biomes.
   */
  static NoiseBiomeResolver noiseBiomes(Map<Long, ? extends ChunkAccess> chunks) {
    return (qx, qy, qz) -> {
      ChunkAccess chunk = chunks.get(ChunkPos.pack(qx >> 2, qz >> 2));
      if (chunk instanceof ProtoChunk proto) {
        NoiseBiomeChunk noise = proto.getNoiseBiomeChunk();
        if (noise != null) {
          return noise.getNoiseBiome(qx, qy, qz);
        }
      }
      return chunk.getBiome(qx << 2, qy << 2, qz << 2);
    };
  }

  /** Status {@code biomes}: needs the noise biomes of the chunk and its eight neighbours. */
  static void biomes(ChunkGenerator generator, RandomState randomState, ProtoChunk chunk,
      Map<Long, ? extends ChunkAccess> chunks) {
    generator.createBiomes(noiseBiomes(chunks), randomState, chunk).join();
    chunk.setPersistedStatus(ChunkStatus.BIOMES);
  }

  /**
   * Status {@code terrain} without a region (no blending, carver biomes from the noise):
   * {@code NoiseBasedChunkGenerator.buildTerrain} with {@code beardifier} as the structure
   * terrain adaptation, then the heightmaps like {@code ChunkStatusTasks.buildTerrain}.
   * {@code carve} false leaves the carving mask out (the terrain before carvers).
   */
  static void terrain(NoiseBasedChunkGenerator generator, RandomState randomState, ProtoChunk chunk,
      Beardifier beardifier, Set<Holder<Biome>> possibleBiomes, boolean carve) throws Exception {
    NoiseGeneratorSettings settings = generator.generatorSettings().value();
    NoiseSettings noiseSettings =
        settings.noiseSettings().clampToHeightAccessor(chunk.getHeightAccessorForGeneration());
    if (noiseSettings.height() > 0) {
      ChunkPos pos = chunk.getPos();
      DensityVolume volume = new DensityVolume(16, noiseSettings.height(), 16,
          pos.getMinBlockX(), noiseSettings.minY(), pos.getMinBlockZ());
      ContextMap fields = ContextMap.builder().set(Beardifier.CONTEXT_KEY, beardifier).build();
      try (NoiseChunk noiseChunk = (NoiseChunk) CREATE_NOISE_CHUNK.invoke(generator, randomState, volume, fields)) {
        CarvingMask mask = null;
        if (carve) {
          NoiseBiomeResolver resolver = generator.getBiomeSource().createResolver(
              settings.noiseRouter().createClimateSampler(noiseChunk.cachingSamplers()));
          mask = (CarvingMask) CARVING_MASK.invoke(generator, chunk, Blender.empty(), randomState, null,
              resolver, chunk.getHeightAccessorForGeneration(), randomState.verticalAnchors());
        }
        new ChunkTerrainBuilder(randomState, noiseChunk.cachingSamplers(), noiseChunk.volumeWithBlocks(),
            settings.materialRule().value(), chunk, possibleBiomes)
            .fillChunk(chunk, noiseChunk, mask);
      }
    }
    Heightmap.primeHeightmaps(chunk, ChunkStatus.FINAL_HEIGHTMAPS);
    Heightmap.copyHeightmap(chunk, Heightmap.Types.WORLD_SURFACE, Heightmap.Types.WORLD_SURFACE_WG);
    Heightmap.copyHeightmap(chunk, Heightmap.Types.OCEAN_FLOOR, Heightmap.Types.OCEAN_FLOOR_WG);
    chunk.setPersistedStatus(ChunkStatus.TERRAIN);
  }

  private static final Method CREATE_NOISE_CHUNK = method("createNoiseChunk",
      RandomState.class, DensityVolume.class, ContextMap.class);
  private static final Method CARVING_MASK = method("generateCarvingMask", ChunkAccess.class,
      Blender.class, RandomState.class, WorldGenRegion.class, NoiseBiomeResolver.class,
      LevelHeightAccessor.class, net.minecraft.world.level.levelgen.VerticalAnchor.Context.class);

  private static Method method(String name, Class<?>... types) {
    try {
      Method m = NoiseBasedChunkGenerator.class.getDeclaredMethod(name, types);
      m.setAccessible(true);
      return m;
    } catch (NoSuchMethodException e) {
      throw new IllegalStateException(e);
    }
  }

  /** A {@code PalettedContainerFactory} without codecs; biome ids from {@code ids}. */
  static PalettedContainerFactory factory(
      net.minecraft.core.IdMap<Holder<Biome>> ids, Holder<Biome> plains) {
    return new PalettedContainerFactory(
        net.minecraft.world.level.chunk.Strategy.createForBlockStates(
            net.minecraft.world.level.block.Block.BLOCK_STATE_REGISTRY),
        net.minecraft.world.level.block.Blocks.AIR.defaultBlockState(), null, plains,
        net.minecraft.world.level.chunk.Strategy.createForNoiseBiomes(ids), null,
        net.minecraft.world.level.chunk.Strategy.createForBiomes(ids), null);
  }
}
