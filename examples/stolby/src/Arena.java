package stolby;

import org.bukkit.*;
import org.bukkit.block.Block;
import org.bukkit.entity.*;
import java.util.*;
import java.nio.file.*;
import java.io.IOException;

final class Arena {
    private static final int LOW = 242, HIGH = 278, EDGE = 32, WIDTH = EDGE*2+1;
    private static final int VOLUME = WIDTH*WIDTH*(HIGH-LOW+1);
    private final World world;
    private final Path marker;
    private final Set<Location> changes = new LinkedHashSet<>();
    private int cursor;
    private int center = 256;
    private boolean planned;
    private final Deque<Runnable> lobbyBlocks = new ArrayDeque<>();

    Arena(World world, Path marker) {
        this.world = world;
        this.marker = marker;
        cursor = Files.exists(marker) ? 0 : VOLUME;
        if (cursor == 0) {
            try {
                int saved = Integer.parseInt(Files.readString(marker).trim());
                if (saved == 256 || saved == 512 || saved == 768) center = saved;
            } catch (IOException | NumberFormatException ignored) {
                // An interrupted marker write precedes the first block placement.
            }
        }
    }

    Location lobby() { return new Location(world, 0.5, 212, 0.5); }
    Location watch() { return new Location(world, center + 0.5, 268, 0.5, 0, 36); }

    private void write(int x, int y, int z, Material type) {
        Block b = world.getBlockAt(x, y, z);
        if (type == Material.CHERRY_LEAVES || type == Material.AZALEA_LEAVES) {
            var leaves = (org.bukkit.block.data.type.Leaves) type.createBlockData();
            leaves.setPersistent(true);
            b.setBlockData(leaves, false);
        } else if (b.getType() != type) b.setType(type, false);
    }

    private void set(int x, int y, int z, Material type) {
        lobbyBlocks.add(() -> write(x,y,z,type));
    }

    boolean prepare() {
        if (!planned) {
            planned = true;
            Lobby.build(this::set);
            for (var style : MapStyle.values()) buildScenery(style);
        }
        long start = System.nanoTime();
        for (int i = 0; i < 640 && !lobbyBlocks.isEmpty(); i++) {
            lobbyBlocks.remove().run();
            if (i % 16 == 0 && System.nanoTime() - start > 14_000_000L) break;
        }
        if (!lobbyBlocks.isEmpty()) return false;
        world.setSpawnLocation(0, 212, 0);
        return true;
    }

    // The islands frame the arena beyond its playable boundary.
    private void buildScenery(MapStyle style) {
        int origin = (style.ordinal()+1)*256;
        for (int i = 0; i < 8; i++) {
            double angle = Math.PI * i / 4;
            int x = origin + (int)Math.round(55*Math.cos(angle));
            int z = (int)Math.round(55*Math.sin(angle));
            int y = 251 + (i%3)*5;
            boolean large = i%2==0;
            int radius = large ? 4 : 3;
            for (int dx=-radius; dx<=radius; dx++) for (int dz=-radius; dz<=radius; dz++) {
                int r = dx*dx+dz*dz;
                if (r>radius*radius+1) continue;
                int depth = (int)((radius-Math.sqrt(r))*1.65);
                set(x+dx,y,z+dz,r>=radius*radius-2 ? style.trim : style.body);
                for (int h=1;h<=depth;h++) set(x+dx,y-h,z+dz,h==depth ? style.trim : style.body);
            }
            set(x,y-2*radius,z,style.lamp);
            for (int d : new int[]{-1,1}) {
                for (int h=1;h<=(large?6:3);h++) {
                    set(x+d*2,y+h,z, h%3==0 ? style.lamp : style.trim);
                    if (large) set(x,y+h,z+d*2, h%3==0 ? style.lamp : style.trim);
                }
            }
            int top=y+(large?9:6);
            Material gem = switch(style) {
                case REEF -> Material.CYAN_STAINED_GLASS;
                case FORGE -> Material.ORANGE_STAINED_GLASS;
                case AURORA -> Material.MAGENTA_STAINED_GLASS;
            };
            for(int a=-2;a<=2;a++) for(int b=-2;b<=2;b++) for(int c=-2;c<=2;c++) {
                int dist=Math.abs(a)+Math.abs(b)+Math.abs(c);
                if(dist<=2) set(x+a,top+b,z+c,dist==2 ? gem : style.lamp);
            }
        }
    }

    void warm(MapStyle style) {
        int middle = (style.ordinal()+1)*16;
        for(int x=-1;x<=0;x++) for(int z=-1;z<=0;z++)
            world.getChunkAt(middle+x,z).load();
    }

    boolean inside(Location p) {
        return world.equals(p.getWorld()) && Math.abs(p.getBlockX()-center) <= EDGE &&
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
        center = (style.ordinal()+1)*256;
        Files.writeString(marker, Integer.toString(center));
        var result = new ArrayList<Location>();
        Material[] colors = {Material.CYAN_CONCRETE, Material.ORANGE_CONCRETE,
            Material.PURPLE_CONCRETE, Material.LIME_CONCRETE, Material.RED_CONCRETE,
            Material.BLUE_CONCRETE, Material.YELLOW_CONCRETE, Material.PINK_CONCRETE};
        for (var point : Round.pillars(count, style.radius)) {
            int x = center + point.x(), z = point.z();
            for (int y = LOW; y < 260; y++) {
                var b = world.getBlockAt(x, y, z);
                record(b);
                b.setType(y == 258 || y == LOW ? style.lamp :
                    y == 259 || y % 4 == 0 ? colors[result.size()%colors.length] :
                    y % 4 == 1 ? style.trim : style.body, false);
            }
            var spawn = new Location(world, x+0.5, 260, z+0.5);
            spawn.setYaw((float)Math.toDegrees(Math.atan2(x-center, -z)));
            result.add(spawn);
        }
        return result;
    }

    // A crash can lose the in-memory change set. Sweep only the bounded play area then.
    boolean clean(int budget) {
        while (cursor < VOLUME && budget-- > 0) {
            int x = cursor % WIDTH - EDGE, z = cursor / WIDTH % WIDTH - EDGE;
            int y = LOW + cursor / (WIDTH*WIDTH);
            if (y == LOW && (x == -EDGE || x % 16 == 0) && (z == -EDGE || z % 16 == 0))
                world.getChunkAt((center+x) >> 4, z >> 4).load();
            write(center+x, y, z, Material.AIR);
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
