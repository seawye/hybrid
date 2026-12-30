package stolby;

import org.bukkit.Material;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.PotionMeta;
import org.bukkit.potion.PotionType;
import java.util.*;
import java.util.concurrent.ThreadLocalRandom;

final class Loot {
    private record Entry(Material type, int count, int threshold, PotionType potion) {}
    private final List<Entry> entries = new ArrayList<>();
    private int total;

    Loot(List<String> lines) {
        for (String line : lines) {
            String[] fields = line.trim().split("\\s+");
            if (fields.length < 3 || fields.length > 4) throw new IllegalArgumentException(line);
            Material type = Material.valueOf(fields[0]);
            int count = Integer.parseInt(fields[1]), weight = Integer.parseInt(fields[2]);
            if (!type.isItem() || count < 1 || count > type.getMaxStackSize() || weight <= 0)
                throw new IllegalArgumentException(line);
            PotionType potion = fields.length == 4 ? PotionType.valueOf(fields[3]) : null;
            if ((type == Material.POTION || type == Material.SPLASH_POTION) != (potion != null))
                throw new IllegalArgumentException(line);
            total = Math.addExact(total, weight);
            entries.add(new Entry(type, count, total, potion));
        }
        if (entries.isEmpty()) throw new IllegalArgumentException("Empty items list");
    }

    ItemStack pick() {
        int draw = ThreadLocalRandom.current().nextInt(total);
        for (var entry : entries) {
            if (draw >= entry.threshold) continue;
            ItemStack item = new ItemStack(entry.type, entry.count);
            if (entry.potion != null) {
                var meta = (PotionMeta)item.getItemMeta();
                meta.setBasePotionType(entry.potion);
                item.setItemMeta(meta);
            }
            return item;
        }
        throw new AssertionError();
    }
}
