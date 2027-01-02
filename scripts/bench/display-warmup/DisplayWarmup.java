import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.entity.BlockDisplay;
import org.bukkit.plugin.java.JavaPlugin;

/** Optional startup prelink for Hybrid Open Bukkit 0.1.46 with entities 1.23. */
public final class DisplayWarmup extends JavaPlugin {
    @Override public void onEnable() {
        if (Bukkit.getWorlds().isEmpty()) return;
        long start = System.nanoTime();
        var loader = Bukkit.getServer().getClass().getClassLoader();
        try {
            Class.forName("org.openbukkit.VEntityKinds", true, loader);
            for (String name : new String[]{"SoulEntities$H_spawn_binary", "SoulEntities$H_get",
                    "SoulPlayers$H_set_entity_hidden", "SoulBlocks$H_parse_state"}) {
                Class.forName("org.openbukkit.abi." + name, true, loader);
            }
        } catch (ClassNotFoundException | LinkageError e) {
            getLogger().warning("Open Bukkit display bindings unavailable. Skipping warmup. " + e);
            return;
        }
        // Resolve the wrapper and setters without adding an entity or sending any packets.
        var world = Bukkit.getWorlds().getFirst();
        var draft = world.createEntity(new Location(world, 0, 80, 0), BlockDisplay.class);
        draft.setVisibleByDefault(false);
        draft.setGravity(false);
        draft.setPersistent(false);
        draft.setTeleportDuration(4);
        draft.setBlock(Material.STONE.createBlockData());
        getLogger().info("Display bindings ready in " + (System.nanoTime() - start) / 1_000_000 + " ms");
    }
}
