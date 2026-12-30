package stolby;

import java.util.LinkedHashMap;
import java.util.Map;
import org.bukkit.Material;
import static org.bukkit.Material.*;

/** Four open tea houses and a cherry garden around a compass courtyard. */
final class Lobby {
    @FunctionalInterface
    interface Placer {
        void set(int x, int y, int z, Material m);
    }

    private record Point(int x, int y, int z) {}

    static void build(Placer output) {
        // Collapse overlapping layers before crossing the native block interface.
        Map<Point, Material> blocks = new LinkedHashMap<>();
        Placer b = (x,y,z,m) -> blocks.put(new Point(x,y+211,z), m);
        island(b);
        // Explicitly erase the previous glass railing, quartz columns and beams.
        for (int x=-8; x<=8; x++) for (int z=-8; z<=8; z++) {
            int r = x*x+z*z;
            if (r>=56 && r<=68) b.set(x,1,z,AIR);
            int u = Math.min(Math.abs(x), Math.abs(z));
            int v = Math.max(Math.abs(x), Math.abs(z));
            if (v==7 && u==2) for (int y=1; y<=5; y++) b.set(x,y,z,AIR);
            if (v==7 && u<=2) b.set(x,6,z,AIR);
        }
        for (int side=0; side<4; side++) {
            int dx = new int[]{1,0,-1,0}[side];
            int dz = new int[]{0,1,0,-1}[side];
            Placer facing = (x,y,z,m) -> b.set(dx*x-dz*z,y,dz*x+dx*z,m);
            garden(facing);
            cherry(facing);
            pavilion(facing);
        }
        blocks.forEach((p,m) -> output.set(p.x,p.y,p.z,m));
    }

    private static int noise(int x, int y, int z) {
        int n = x*3179 + y*571 + z*9473;
        return ((n*n*73 + n*199) >>> 5) & 255;
    }

    private static void island(Placer b) {
        for (int x=-18; x<=18; x++) for (int z=-18; z<=18; z++) {
            int a = Math.min(Math.abs(x), Math.abs(z));
            int d = Math.max(Math.abs(x), Math.abs(z));
            double r = Math.hypot(x,z);
            double rim = 17.5 + 0.7*Math.cos(8*Math.atan2(z,x));
            if (r>rim) continue;
            int depth = 2 + (int)(7*Math.pow(1-r/19,2)) + noise(x,0,z)%2;
            for (int y=1-depth; y<0; y++) {
                int seed = noise(x,y,z);
                Material m = seed<62 ? ANDESITE : seed<100 ? TUFF : STONE;
                if (y<=-4) m = seed<70 ? AMETHYST_BLOCK : DEEPSLATE;
                else if (r>rim-2 && y==-1) m = seed<106 ? MOSS_BLOCK : ROOTED_DIRT;
                b.set(x,y,z,m);
            }
            Material tile = noise(x,1,z)%4==0 ? MOSS_BLOCK : GRASS_BLOCK;
            if (r<=6.5) {
                tile = r>=5.7 ? DARK_PRISMARINE : SMOOTH_QUARTZ;
                if (a==d && d<=4) tile = WARPED_PLANKS;
                if (d+2*a<=5) tile = PRISMARINE_BRICKS;
                if (a==0) tile = d==5 ? SEA_LANTERN : OXIDIZED_CUT_COPPER;
                if (a==1 && d==1) tile = GOLD_BLOCK;
                if (d==0) tile = SEA_LANTERN;
            } else if (a<=2) {
                tile = a==2 ? DARK_PRISMARINE : a==0 ? BIRCH_PLANKS : CHERRY_PLANKS;
            }
            b.set(x,0,z,tile);
            if (r>rim-1.2 && a>4) b.set(x,1,z,AZALEA_LEAVES);
            if (r>rim-1.1 && noise(x,-2,z)<37) {
                int length=3+noise(x,4,z)%5;
                for (int i=2;i<=length;i++)
                    b.set(x,-i,z,i==length ? AMETHYST_BLOCK : MOSS_BLOCK);
            }
        }
        for (int y=-9; y>=-13; y--) b.set(0,y,0,y==-12 ? SEA_LANTERN : AMETHYST_BLOCK);
    }

    private static void garden(Placer b) {
        // A recessed, glass-covered pool with luminous stepping stones.
        for (int x=4; x<=13; x++) for (int z=4; z<=13; z++) {
            double pond = Math.hypot(x-7.5,z-7.5);
            if (pond<2.4) {
                b.set(x,-1,z,(x+z)%3==0 ? SEA_LANTERN : PRISMARINE_BRICKS);
                b.set(x,0,z,x==z ? SMOOTH_QUARTZ : LIGHT_BLUE_STAINED_GLASS);
            } else if (pond<3.35) {
                b.set(x,0,z,x==z ? CHERRY_PLANKS : DARK_PRISMARINE);
            } else if (Math.hypot(x,z)>7 && Math.hypot(x,z)<15.8) {
                int seed=noise(x,1,z);
                if (seed<45) b.set(x,1,z,FLOWERING_AZALEA);
                else if (seed<70) b.set(x,1,z,PINK_TULIP);
                else if (seed<88) b.set(x,1,z,ALLIUM);
                else if (seed<125) b.set(x,1,z,FERN);
            }
        }
        for (int side : new int[]{-1,1}) {
            for (int z=6; z<=10; z++) {
                int x=side*3;
                b.set(x,1,z,z==6 || z==10 ? POLISHED_BLACKSTONE_BRICKS : CHERRY_LEAVES);
                if (z==6 || z==10) {
                    b.set(x,2,z,SEA_LANTERN);
                    b.set(x,3,z,DARK_PRISMARINE_SLAB);
                }
            }
        }
    }

    private static void cherry(Placer b) {
        for (int y=1;y<=6;y++) b.set(y>3?12:11,y,10,CHERRY_LOG);
        b.set(12,3,10,CHERRY_LOG);
        for (int i=1;i<=3;i++) {
            b.set(11-i,3+i/2,10,CHERRY_LOG);
            b.set(12,4+i/2,10-i,CHERRY_LOG);
            b.set(12,4+i/2,10+i,CHERRY_LOG);
        }
        for (int[] branch : new int[][]{{8,5,10},{12,6,7},{12,6,13},{12,8,10}}) {
            int cx=branch[0], cy=branch[1], cz=branch[2];
            for (int x=-3;x<=3;x++) for (int z=-3;z<=3;z++) {
                int seed=noise(cx+x,cy,cz+z);
                if (x*x+z*z>7+seed%5) continue;
                b.set(cx+x,cy,cz+z,CHERRY_LEAVES);
                if (x*x+z*z<=4) b.set(cx+x,cy+1,cz+z,CHERRY_LEAVES);
                if (seed<42) b.set(cx+x,cy-1,cz+z,CHERRY_LEAVES);
            }
            b.set(cx,cy-1,cz,CHERRY_LOG);
            b.set(cx,cy,cz,CHERRY_LOG);
        }
        b.set(12,6,10,CHERRY_LOG);
        b.set(8,3,10,SHROOMLIGHT);
    }

    private static void pavilion(Placer b) {
        // Raised veranda, terraced approach and a parapet facing the void.
        for (int z=10;z<=18;z++) {
            int width = z<=11 ? 2 : 4;
            int h = z<=11 ? 1 : 2;
            for (int x=-width;x<=width;x++) {
                for (int y=0;y<h;y++) b.set(x,y,z,y==0 ? DARK_PRISMARINE : QUARTZ_BRICKS);
                Material m = Math.abs(x)==width ? DARK_PRISMARINE :
                    z==10 || z==12 ? SMOOTH_QUARTZ : x==0 ? BIRCH_PLANKS : CHERRY_PLANKS;
                b.set(x,h,z,m);
                if (z==18 || Math.abs(x)==4) b.set(x,h+1,z,WARPED_FENCE);
            }
        }
        for (int x : new int[]{-3,3}) for (int z : new int[]{13,17}) {
            for (int y=3;y<=7;y++) b.set(x,y,z,
                y==3 ? POLISHED_BLACKSTONE_BRICKS : y==7 ? GOLD_BLOCK : STRIPPED_CRIMSON_STEM);
            b.set(x,8,z,CHERRY_LOG);
            b.set(x,6,z-1,SHROOMLIGHT);
            b.set(x,7,z-1,DARK_PRISMARINE);
            for (int y=-1;y>=-4;y--) b.set(x,y,z,y==-4 ? SEA_LANTERN : PRISMARINE_BRICKS);
        }
        for (int x=-4;x<=4;x++) {
            b.set(x,8,13,STRIPPED_CRIMSON_STEM);
            b.set(x,8,17,STRIPPED_CRIMSON_STEM);
        }
        b.set(0,7,13,GOLD_BLOCK);
        b.set(0,6,13,SEA_LANTERN);
        // Flared eaves, staggered tiles and gilded ridge ends.
        for (int x=-5;x<=5;x++) for (int z=11;z<=19;z++) {
            int edge=Math.max(Math.abs(x)-1,Math.abs(z-15));
            int y=9+(4-edge)/2;
            boolean corner=Math.abs(x)==5 && Math.abs(z-15)==4;
            if (corner) y++;
            b.set(x,y,z,corner ? GOLD_BLOCK : edge%2==0 ? DARK_PRISMARINE : OXIDIZED_CUT_COPPER);
            if (edge==4 && !corner) b.set(x,y-1,z,WARPED_SLAB);
        }
        for (int x=-2;x<=2;x++) b.set(x,12,15,Math.abs(x)==2 ? GOLD_BLOCK : DARK_PRISMARINE);
    }
}
