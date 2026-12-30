package stolby;

import org.bukkit.*;
import org.bukkit.block.Block;
import org.bukkit.entity.*;
import java.util.*;
import java.nio.file.*;
import java.io.IOException;

final class Arena {
    private static final int LOW = 242, HIGH = 278, EDGE = 24, WIDTH = EDGE*2+1;
    private static final int VOLUME = WIDTH*WIDTH*(HIGH-LOW+1);
    private final World world;
    private final Path marker;
    private final Set<Location> changes = new LinkedHashSet<>();
    private int cursor;
    private int prepared;
    private final Deque<Runnable> lobbyBlocks = new ArrayDeque<>();

    Arena(World world, Path marker) {
        this.world = world;
        this.marker = marker;
        cursor = Files.exists(marker) ? 0 : VOLUME;
    }

    Location lobby() { return new Location(world, 0.5, 212, 0.5); }
    Location watch() { return new Location(world, 0.5, 268, 0.5, 0, 36); }

    private void write(int x, int y, int z, Material type) {
        Block b = world.getBlockAt(x, y, z);
        if (b.getType() != type) b.setType(type, false);
    }

    private void set(int x, int y, int z, Material type) {
        lobbyBlocks.add(() -> write(x,y,z,type));
    }

    boolean prepare() {
        if (prepared < 4) {
            world.getChunkAt((prepared & 1)-1, (prepared >> 1)-1).load();
            if (++prepared == 4) buildLobby();
            return false;
        }
        for (int i = 0; i < 96 && !lobbyBlocks.isEmpty(); i++) lobbyBlocks.remove().run();
        if (!lobbyBlocks.isEmpty()) return false;
        world.setSpawnLocation(0, 212, 0);
        return true;
    }

    // Compass rose with a luminous rim and four suspended gateways.
    void buildLobby() {
        for (int x = -8; x <= 8; x++) for (int z = -8; z <= 8; z++) {
            int r = x*x + z*z;
            if (r > 68) continue;
            int a = Math.min(Math.abs(x), Math.abs(z));
            Material m = r >= 56 ? Material.DARK_PRISMARINE :
                r >= 47 ? Material.SEA_LANTERN :
                a == 0 ? Material.WARPED_PLANKS :
                Math.abs(x) == Math.abs(z) ? Material.PRISMARINE_BRICKS :
                Material.SMOOTH_QUARTZ;
            set(x, 211, z, r <= 1 ? Material.GOLD_BLOCK : m);
            if (r >= 56) set(x, 212, z, Material.CYAN_STAINED_GLASS);
            if (r < 34) set(x, 210, z, Material.PRISMARINE_BRICKS);
            if (r < 14) set(x, 209, z, Material.DARK_PRISMARINE);
        }
        for (int dx : new int[]{-1, 1}) for (int dz : new int[]{-1, 1}) {
            for (int y = 208; y <= 216; y++) {
                Material m = y == 208 || y == 216 ? Material.SEA_LANTERN : Material.QUARTZ_PILLAR;
                set(dx * 2, y, dz * 7, m);
                set(dx * 7, y, dz * 2, m);
            }
            for (int i = 0; i <= 2; i++) {
                set(dx*i, 217, dz*7, Material.DARK_PRISMARINE);
                set(dx*7, 217, dz*i, Material.DARK_PRISMARINE);
            }
        }
    }

    boolean inside(Location p) {
        return world.equals(p.getWorld()) && Math.abs(p.getBlockX()) <= EDGE &&
            Math.abs(p.getBlockZ()) <= EDGE && p.getBlockY() >= LOW && p.getBlockY() <= HIGH;
    }

    void record(Block b) { changes.add(b.getLocation()); }

    enum MapStyle {
        REEF(9, Material.SMOOTH_QUARTZ, Material.SEA_LANTERN, Material.PRISMARINE_BRICKS),
        FORGE(11, Material.POLISHED_BLACKSTONE_BRICKS, Material.SHROOMLIGHT, Material.RED_NETHER_BRICKS),
        AURORA(13, Material.PURPUR_PILLAR, Material.SEA_LANTERN, Material.AMETHYST_BLOCK);

        final int radius;
        final Material body, lamp, trim;
        MapStyle(int radius, Material body, Material lamp, Material trim) {
            this.radius = radius;
            this.body = body;
            this.lamp = lamp;
            this.trim = trim;
        }
    }

    List<Location> build(int count, MapStyle style) throws IOException {
        Files.writeString(marker, "Round in progress");
        var result = new ArrayList<Location>();
        Material[] colors = {Material.CYAN_CONCRETE, Material.ORANGE_CONCRETE,
            Material.PURPLE_CONCRETE, Material.LIME_CONCRETE, Material.RED_CONCRETE,
            Material.BLUE_CONCRETE, Material.YELLOW_CONCRETE, Material.PINK_CONCRETE};
        for (var point : Round.pillars(count, style.radius)) {
            int x = point.x(), z = point.z();
            for (int y = LOW; y < 260; y++) {
                var b = world.getBlockAt(x, y, z);
                record(b);
                b.setType(y == 258 || y == LOW ? style.lamp :
                    y == 259 || y % 4 == 0 ? colors[result.size()%colors.length] :
                    y % 4 == 1 ? style.trim : style.body, false);
            }
            var spawn = new Location(world, x+0.5, 260, z+0.5);
            spawn.setYaw((float)Math.toDegrees(Math.atan2(x, -z)));
            result.add(spawn);
        }
        return result;
    }

    // A crash can lose the in-memory change set. Sweep only the bounded play area then.
    boolean clean(int budget) {
        while (cursor < VOLUME && budget-- > 0) {
            int x = cursor % WIDTH - EDGE, z = cursor / WIDTH % WIDTH - EDGE;
            int y = LOW + cursor / (WIDTH*WIDTH);
            if (y == LOW && (x == -EDGE || x % 16 == 0) && (z == -EDGE || z % 16 == 0)) world.getChunkAt(x >> 4, z >> 4).load();
            write(x, y, z, Material.AIR);
            cursor++;
        }
        if (cursor < VOLUME) return false;
        var it = changes.iterator();
        while (it.hasNext() && budget-- > 0) {
            it.next().getBlock().setType(Material.AIR, false);
            it.remove();
        }
        if (!changes.isEmpty()) return false;
        if (Files.exists(marker)) {
            for (Entity e : world.getNearbyEntities(watch(), 64, 65, 64)) {
                if (e instanceof Item || e instanceof Projectile || e instanceof TNTPrimed ||
                    e instanceof ExperienceOrb || e instanceof FallingBlock) e.remove();
            }
            try { Files.deleteIfExists(marker); }
            catch (IOException e) { throw new IllegalStateException("Cannot clear round marker", e); }
        }
        return true;
    }
}
