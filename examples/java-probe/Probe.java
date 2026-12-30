import java.util.*;
import org.bukkit.*;
import org.bukkit.command.*;
import org.bukkit.plugin.java.JavaPlugin;
public final class Probe extends JavaPlugin {
    @Override public boolean onCommand(CommandSender s,Command c,String l,String[] args) {
        var world=Bukkit.getWorlds().getFirst();
        Bukkit.getScheduler().runTask(this,()->{
            try {
                for(int pass=0;pass<2;pass++){
                    long start=System.nanoTime(),hash=1;
                    for (int i=0;i<16;i++){
                        int x=113+i%4, z=159+i/4;
                        Chunk chunk=world.getChunkAt(x,z);
                        int y=world.getHighestBlockYAt(x*16+7,z*16+7);
                        hash=31*hash+y;
                        hash=31*hash+world.getBlockAt(x*16+7,y,z*16+7).getType().name().hashCode();
                        if(pass==0)getLogger().info("SAMPLE "+x+" "+z+" "+y+" "+world.getBlockAt(x*16+7,y,z*16+7).getType());
                    }
                    getLogger().info("PASS "+pass+" ms="+(System.nanoTime()-start)/1000000.0+" hash="+hash);
                }
                for(int pass=0;pass<3;pass++){
                    long start=System.nanoTime(),hash=1;
                    for(int i=0;i<10000;i++){
                        int x=1808+(i&63),z=2544+((i>>>6)&63);
                        hash=hash*31+world.getBlockAt(x,60,z).getType().name().hashCode();
                    }
                    getLogger().info("READS "+pass+" ms="+(System.nanoTime()-start)/1000000.0+" hash="+hash);
                }
            } catch(Throwable failure){failure.printStackTrace();}
            finally{getLogger().info("BENCH_DONE");}
        });
        return true;
    }
}
