package stolby;

import org.bukkit.*;
import org.bukkit.command.*;
import org.bukkit.boss.*;
import org.bukkit.entity.*;
import org.bukkit.event.*;
import org.bukkit.event.block.*;
import org.bukkit.event.entity.*;
import org.bukkit.event.player.*;
import org.bukkit.inventory.ItemStack;
import org.bukkit.plugin.java.JavaPlugin;
import org.bukkit.util.Vector;

import java.io.IOException;
import java.util.*;
import static stolby.Round.Phase.*;

public final class Stolby extends JavaPlugin implements Listener {
    private final Round round = new Round();
    private final Map<UUID, String> names = new HashMap<>();
    private int minimum, countdown, interval, duration, intermission, ticks;
    private Loot loot;
    private double impactDamage, push, lift;
    private long match;
    private List<Arena.MapStyle> maps;
    private int nextMap;
    private Arena arena;
    private Scores scores;
    private boolean cleaning = true;
    private boolean ready;
    private BossBar bar;
    private String mapTitle = "";
    private String label(String key, String fallback) {
        return ChatColor.translateAlternateColorCodes('&', getConfig().getString("ui."+key, fallback));
    }
    private void hud() {
        int players = Bukkit.getOnlinePlayers().size();
        if (players == 0) return;
        double fraction;
        String line;
        switch (round.phase) {
            case WAITING -> {
                fraction = players/(double)minimum;
                line = label("wait", "&bWaiting") + "  &f" + players + " &8/ &f" + minimum;
            }
            case COUNTDOWN -> {
                fraction = round.seconds/(double)countdown;
                line = label("count", "&eReady") + "  &f" + round.seconds;
            }
            case RUNNING -> {
                int drop = interval - round.elapsed % interval;
                fraction = drop/(double)interval;
                line = "&b" + mapTitle + "  &8┃  &f" + round.alive.size() + " " + label("alive","alive")
                    + "  &8┃  &e" + label("drop","Drop") + " " + drop + "  &8┃  &f"
                    + round.seconds/60 + ":" + (round.seconds%60<10?"0":"") + round.seconds%60;
            }
            default -> {
                fraction = round.seconds/(double)intermission;
                line = label("next","&bNext") + "  &f" + round.seconds;
            }
        }
        bar.setTitle(ChatColor.translateAlternateColorCodes('&', line));
        bar.setProgress(Math.max(0.0, Math.min(1.0, fraction)));
    }
    private static final int STEP = 4;

    @Override public void onEnable() {
        saveDefaultConfig();
        impactDamage = Math.clamp(getConfig().getDouble("projectiles.damage", 2), 0, 20);
        push = Math.clamp(getConfig().getDouble("projectiles.horizontal", 0.81), 0, 3);
        lift = Math.clamp(getConfig().getDouble("projectiles.vertical", 0.35), 0, 1);
        minimum = setting("minimum", 3, 50);
        countdown = setting("countdown", 1, 3600);
        interval = setting("give-interval", 1, 3600);
        duration = setting("round-seconds", interval+1, 86400);
        intermission = setting("intermission", 1, 3600);
        maps = getConfig().getStringList("maps").stream()
            .map(name -> Arena.MapStyle.valueOf(name.toUpperCase(Locale.ROOT))).toList();
        if (maps.isEmpty()) maps = List.of(Arena.MapStyle.REEF);
        loot = new Loot(getConfig().getStringList("items"));
        try { scores = new Scores(getDataFolder().toPath().resolve("wins.tsv")); }
        catch (IOException e) { throw new IllegalStateException("Cannot read scores", e); }
        Bukkit.getPluginManager().registerEvents(this, this);
        Bukkit.getScheduler().runTaskTimer(this, this::tick, 1L, STEP);
    }

    private int setting(String key, int min, int max) {
        int n = getConfig().getInt(key);
        if (n < min || n > max) throw new IllegalArgumentException(key + " must be " + min + ".." + max);
        return n;
    }

    @Override public void onDisable() {
        if (bar != null) bar.removeAll();
        if (scores != null) saveScores();
        if (arena != null && round.phase == RUNNING) {
            round.end(intermission);
            for (Player p : Bukkit.getOnlinePlayers()) reset(p, GameMode.ADVENTURE, arena.lobby());
            arena.clean(Integer.MAX_VALUE);
        }
    }

    private void saveScores() {
        try { scores.save(); }
        catch (IOException e) { getLogger().severe("Cannot persist scores: " + e); }
    }

    private String msg(String key, Object... values) {
        String text = getConfig().getString("messages.prefix", "") +
            getConfig().getString("messages."+key, key);
        for (int i = 0; i < values.length; i+=2)
            text = text.replace("{"+values[i]+"}", values[i+1].toString());
        return ChatColor.translateAlternateColorCodes('&', text);
    }

    private void announce(String key, Object... values) {
        String text = msg(key, values);
        for (Player p : Bukkit.getOnlinePlayers()) p.sendMessage(text);
    }

    private void reset(Player p, GameMode mode, Location at) {
        if (p.isDead()) return;
        p.closeInventory();
        p.getInventory().clear();
        for (var effect : p.getActivePotionEffects()) p.removePotionEffect(effect.getType());
        p.setFireTicks(0);
        p.setFallDistance(0);
        p.setVelocity(new Vector());
        p.setFoodLevel(20);
        p.setHealth(20);
        p.setGameMode(mode);
        p.teleport(at);
    }

    private void join(Player p) {
        if (!p.isOnline()) return;
        if (!ready) {
            p.setGameMode(GameMode.SPECTATOR);
            p.teleport(new Location(Bukkit.getWorlds().get(0), 0.5, 228, 0.5, 0, 70));
            return;
        }
        bar.addPlayer(p);
        hud();
        if (round.phase == RUNNING) {
            if (round.alive.contains(p.getUniqueId())) return;
            reset(p, GameMode.SPECTATOR, arena.watch());
            p.sendMessage(msg("watching"));
        } else {
            reset(p, GameMode.ADVENTURE, arena.lobby());
            p.playSound(p.getLocation(), Sound.BLOCK_NOTE_BLOCK_CHIME, 0.45f, 1.3f);
            p.sendTitle(label("title","&bStolby"), label("subtitle","/stolby top"), 8, 55, 12);
        }
    }

    private void tick() {
        if (arena == null) {
            if (Bukkit.getWorlds().isEmpty()) return;
            arena = new Arena(Bukkit.getWorlds().get(0), getDataFolder().toPath().resolve("active"));
        }
        if (!ready) {
            // Distribute cold chunk loads across callbacks before accepting a match.
            if (!arena.prepare()) return;
            bar = Bukkit.createBossBar("", BarColor.BLUE, BarStyle.SOLID);
            ready = true;
            for (Player p : Bukkit.getOnlinePlayers()) join(p);
            getLogger().info("Stolby lobby ready at 0 212 0");
        }
        if (cleaning) {
            cleaning = !arena.clean(1024);
            if (cleaning) return;
        }
        if (round.phase == RUNNING) {
            for (UUID id : List.copyOf(round.alive)) {
                Player p = Bukkit.getPlayer(id);
                if (p == null || p.isDead() || !arena.inside(p.getLocation())) eliminate(id);
            }
            if (round.complete()) { finish(); return; }
        }
        ticks += STEP;
        if (ticks < 20) return;
        ticks = 0;
        try { advance(); } finally { hud(); }
    }

    private void advance() {
        switch (round.phase) {
            case BREAK -> {
                if (--round.seconds == 0) round.phase = WAITING;
                else return;
            }
            case RUNNING -> {
                if (--round.seconds == 0) { finish(); return; }
                if (round.seconds == 30 || round.seconds == 10) announce("warning","time",round.seconds);
                if (++round.elapsed % interval == 0) {
                    for (UUID id : round.alive) {
                        Player p = Bukkit.getPlayer(id);
                        if (p != null) give(p);
                    }
                }
                return;
            }
            default -> {}
        }
        List<Player> ready = new ArrayList<>();
        for (Player p : Bukkit.getOnlinePlayers()) {
            if (p.isDead()) continue;
            Location here = p.getLocation();
            if (here.getY() < 205 || here.getY() > 236 || Math.abs(here.getX()) > 23 ||
                    Math.abs(here.getZ()) > 23) p.teleport(arena.lobby());
            ready.add(p);
        }
        if (ready.size() < minimum) {
            if (round.phase == COUNTDOWN) announce("cancelled");
            round.phase = WAITING;
            return;
        }
        if (round.phase == WAITING) {
            round.phase = COUNTDOWN;
            round.seconds = countdown;
            arena.warm(maps.get(nextMap));
        } else if (--round.seconds == 0) {
            start(ready);
            return;
        }
        if (round.seconds <= 3)
            for (Player p : ready) p.sendTitle(ChatColor.GOLD + Integer.toString(round.seconds), "", 0, 16, 4);
    }

    private void start(List<Player> players) {
        Collections.shuffle(players);
        int count = Math.min(50, players.size());
        List<Location> positions;
        var style = maps.get(nextMap);
        try { positions = arena.build(count, style); }
        catch (IOException e) {
            getLogger().severe("Cannot create arena marker: " + e);
            round.end(intermission);
            return;
        }
        nextMap = (nextMap + 1) % maps.size();
        names.clear();
        for (int i=0; i<count; i++) names.put(players.get(i).getUniqueId(), players.get(i).getName());
        match++;
        round.start(names.keySet(), duration);
        for (int i=0; i<players.size(); i++) {
            if (i < count) reset(players.get(i), GameMode.SURVIVAL, positions.get(i));
            else join(players.get(i));
        }
        mapTitle = getConfig().getString("titles."+style.name(),style.name());
        for (Player p : players) {
            p.sendTitle(ChatColor.AQUA + mapTitle, label("fight","Fight!"), 4, 35, 8);
            p.playSound(p.getLocation(), Sound.ENTITY_ENDER_DRAGON_FLAP, 0.5f, 1.35f);
        }
    }

    private void give(Player p) {
        ItemStack item = loot.pick();
        ItemStack[] items = item.getType() == Material.BOW ?
            new ItemStack[]{item, new ItemStack(Material.ARROW,4)} : new ItemStack[]{item};
        var extra = p.getInventory().addItem(items);
        if (!extra.isEmpty()) {
            for (var stack : extra.values()) p.getWorld().dropItemNaturally(p.getLocation(), stack);
            p.sendMessage(msg("full"));
        }
    }

    private void eliminate(UUID id) {
        if (!round.remove(id)) return;
        announce("out","player",names.get(id),"count",round.alive.size());
        // A damage event can own only the damage transaction on Hybrid. Change
        // inventory, position and game mode on the next scheduler callback.
        Bukkit.getScheduler().runTask(this, () -> {
            if (round.phase != RUNNING || round.alive.contains(id)) return;
            Player p = Bukkit.getPlayer(id);
            if (p != null && !p.isDead()) reset(p, GameMode.SPECTATOR, arena.watch());
        });
    }

    private void finish() {
        UUID winner = round.winner();
        round.end(intermission);
        ticks = 0;
        if (winner == null) announce("draw");
        else {
            scores.win(winner, names.get(winner));
            saveScores();
            announce("winner", "player", names.get(winner), "wins", scores.wins(winner));
        }
        cleaning = true;
        for (Player p : Bukkit.getOnlinePlayers()) reset(p, GameMode.ADVENTURE, arena.lobby());
        for (Player p : Bukkit.getOnlinePlayers())
            p.sendTitle(winner == null ? label("draw","Draw") : label("victory","Winner"),
                        winner == null ? "" : ChatColor.WHITE + names.get(winner), 6, 55, 12);
        hud();
    }

    @EventHandler public void keepLeaves(LeavesDecayEvent e) {
        e.setCancelled(true);
    }

    @EventHandler(ignoreCancelled = true)
    public void onImpact(ProjectileHitEvent e) {
        var shot = e.getEntity();
        if (shot.getType() != EntityType.SNOWBALL && shot.getType() != EntityType.EGG) return;
        if (!(e.getHitEntity() instanceof Player victim) || !round.alive.contains(victim.getUniqueId())) return;
        Vector direction = shot.getVelocity().setY(0);
        if (direction.lengthSquared() < 0.0001)
            direction = victim.getLocation().toVector().subtract(shot.getLocation().toVector()).setY(0);
        if (direction.lengthSquared() < 0.0001) direction = new Vector(1,0,0);
        Vector impulse = direction.normalize().multiply(push).setY(lift);
        UUID id = victim.getUniqueId();
        long current = match;
        Bukkit.getScheduler().runTask(this, () -> {
            if (current != match || !round.alive.contains(id)) return;
            Player p = Bukkit.getPlayer(id);
            if (p == null || p.isDead()) return;
            if (p.getHealth() <= impactDamage) {
                eliminate(id);
                return;
            }
            p.setHealth(p.getHealth() - impactDamage);
            p.setVelocity(impulse);
            p.playSound(p.getLocation(), Sound.ENTITY_PLAYER_HURT, 0.65f, 1.12f);
        });
    }

    @EventHandler public void onMobSpawn(CreatureSpawnEvent e) {
        if (e.getSpawnReason() == CreatureSpawnEvent.SpawnReason.NATURAL || e.getEntityType() == EntityType.CHICKEN) e.setCancelled(true);
    }

    @EventHandler public void onJoin(PlayerJoinEvent e) {
        e.setJoinMessage(null);
        Player p = e.getPlayer();
        Bukkit.getScheduler().runTask(this, () -> join(p));
    }

    @EventHandler public void onQuit(PlayerQuitEvent e) {
        e.setQuitMessage(null);
        UUID id = e.getPlayer().getUniqueId();
        round.remove(id);
    }

    @EventHandler(priority = EventPriority.HIGHEST, ignoreCancelled = true)
    public void onDamage(EntityDamageEvent e) {
        if (!(e.getEntity() instanceof Player p)) return;
        if (e instanceof EntityDamageByEntityEvent projectile &&
                (projectile.getDamager().getType() == EntityType.SNOWBALL ||
                 projectile.getDamager().getType() == EntityType.EGG)) {
            e.setCancelled(true);
            return;
        }
        if (e instanceof EntityDamageByEntityEvent hit && hit.getDamager() instanceof Player attacker
                && !round.alive.contains(attacker.getUniqueId())) {
            e.setCancelled(true);
            return;
        }
        if (!round.alive.contains(p.getUniqueId())) e.setCancelled(true);
        else if (e.getFinalDamage() >= p.getHealth()) {
            e.setCancelled(true);
            eliminate(p.getUniqueId());
        }
    }

    @EventHandler public void onDeath(PlayerDeathEvent e) {
        e.setDeathMessage(null);
        e.getDrops().clear();
        e.setDroppedExp(0);
        eliminate(e.getEntity().getUniqueId());
    }

    @EventHandler public void onRespawn(PlayerRespawnEvent e) {
        if (arena != null) e.setRespawnLocation(round.phase == RUNNING ? arena.watch() : arena.lobby());
        Player p = e.getPlayer();
        Bukkit.getScheduler().runTask(this, () -> join(p));
    }

    @EventHandler(ignoreCancelled=true) public void onBreak(BlockBreakEvent e) {
        if (!round.alive.contains(e.getPlayer().getUniqueId()) || !arena.inside(e.getBlock().getLocation()))
            e.setCancelled(true);
        else e.setDropItems(false);
    }

    @EventHandler(ignoreCancelled=true) public void onPlace(BlockPlaceEvent e) {
        var b = e.getBlockPlaced();
        if (!round.alive.contains(e.getPlayer().getUniqueId()) || !arena.inside(b.getLocation())
                || e instanceof BlockMultiPlaceEvent) {
            e.setCancelled(true);
            return;
        }
        arena.record(b);
        if (b.getType() == Material.TNT) {
            Location at = b.getLocation();
            Bukkit.getScheduler().runTask(this, () -> {
                if (round.phase != RUNNING || at.getBlock().getType() != Material.TNT) return;
                at.getBlock().setType(Material.AIR, false);
                at.getWorld().spawn(at.add(0.5,0,0.5), TNTPrimed.class).setFuseTicks(60);
            });
        }
    }

    @EventHandler public void onExplosion(EntityExplodeEvent e) {
        if (round.phase != RUNNING) e.setCancelled(true);
        else {
            e.blockList().removeIf(b -> !arena.inside(b.getLocation()));
            e.setYield(0);
        }
    }

    @Override public boolean onCommand(CommandSender sender, Command cmd, String alias, String[] args) {
        if (args.length == 0 && sender instanceof Player p)
            p.sendMessage(msg("stats", "wins",scores.wins(p.getUniqueId())));
        else if (args.length == 0 || args.length == 1 && args[0].equalsIgnoreCase("top")) {
            sender.sendMessage(msg("leaderboard"));
            int i = 0;
            for (var score : scores.top())
                sender.sendMessage(msg("row","rank",++i,"player",score.name(),"wins",score.wins()));
            if (i == 0) sender.sendMessage(msg("empty"));
        } else sender.sendMessage(msg("invalid"));
        return true;
    }
}
