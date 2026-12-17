// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.extractor;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.mojang.serialization.Dynamic;
import it.unimi.dsi.fastutil.objects.Object2IntMap;
import java.lang.reflect.Field;
import java.util.IdentityHashMap;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import net.minecraft.nbt.CompoundTag;
import net.minecraft.nbt.StringTag;
import net.minecraft.nbt.Tag;
import net.minecraft.util.datafix.fixes.BlockStateData;
import net.minecraft.util.datafix.fixes.EntityBlockStateFix;
import net.minecraft.util.datafix.fixes.ItemStackTheFlatteningFix;

/**
 * The large tables of Vanilla's fixer classes that the upgrade of 1.12 to 1.19 worlds needs
 * ({@code hybrid_data::datafix}): {@code BlockStateData} (after {@code finalizeMaps}), the
 * maps of {@code ItemStackTheFlatteningFix} and {@code EntityBlockStateFix}. Read from their
 * private static fields.
 *
 * <p>The flattening's palette tells states apart by identity, not by value, so the block states
 * are listed once per object ({@code states}) and the tables refer to them by index.
 */
final class DataFixTables {
  private DataFixTables() {}

  static JsonObject extract() throws ReflectiveOperationException {
    Dynamic<?>[] map = field(BlockStateData.class, "MAP");
    Dynamic<?>[] defaults = field(BlockStateData.class, "BLOCK_DEFAULTS");
    Object2IntMap<Dynamic<?>> idByOld = field(BlockStateData.class, "ID_BY_OLD");
    Object2IntMap<String> idByOldName = field(BlockStateData.class, "ID_BY_OLD_NAME");

    IdentityHashMap<Dynamic<?>, Integer> index = new IdentityHashMap<>();
    JsonArray states = new JsonArray();
    JsonArray ids = new JsonArray();
    for (Dynamic<?> state : map) {
      ids.add(stateIndex(state, index, states));
    }
    JsonArray blockDefaults = new JsonArray();
    for (Dynamic<?> state : defaults) {
      blockDefaults.add(stateIndex(state, index, states));
    }

    JsonArray oldStates = new JsonArray();
    for (Object2IntMap.Entry<Dynamic<?>> e : idByOld.object2IntEntrySet()) {
      JsonObject o = state(e.getKey());
      o.addProperty("id", e.getIntValue());
      oldStates.add(o);
    }
    JsonObject oldNames = new JsonObject();
    for (Map.Entry<String, Integer> e : new TreeMap<>(idByOldName).entrySet()) {
      oldNames.addProperty(e.getKey(), e.getValue());
    }

    JsonObject root = new JsonObject();
    root.add("block_states", states);
    root.add("block_state_by_id", ids);
    root.add("block_defaults", blockDefaults);
    root.add("id_by_old", oldStates);
    root.add("id_by_old_name", oldNames);
    root.add("item_flattening", strings(field(ItemStackTheFlatteningFix.class, "MAP")));
    root.add("item_flattening_ids", sorted(field(ItemStackTheFlatteningFix.class, "IDS")));
    root.add("damage_ids", sorted(field(ItemStackTheFlatteningFix.class, "DAMAGE_IDS")));
    Map<String, Integer> entityBlocks = field(EntityBlockStateFix.class, "MAP");
    JsonObject blockIds = new JsonObject();
    for (Map.Entry<String, Integer> e : new TreeMap<>(entityBlocks).entrySet()) {
      blockIds.addProperty(e.getKey(), e.getValue());
    }
    root.add("entity_block_ids", blockIds);
    return root;
  }

  /** The index of a state object in {@code states} (added if new), -1 for none. */
  private static int stateIndex(
      Dynamic<?> state, IdentityHashMap<Dynamic<?>, Integer> index, JsonArray states) {
    if (state == null) {
      return -1;
    }
    Integer known = index.get(state);
    if (known != null) {
      return known;
    }
    int i = states.size();
    index.put(state, i);
    states.add(state(state));
    return i;
  }

  /**
   * {@code {"name", "properties": {sorted}}}; {@code properties} only if the tag has them. Fails
   * on anything else (other keys, other tag types, empty properties), which the Rust side does not
   * model.
   */
  private static JsonObject state(Dynamic<?> state) {
    if (!(state.getValue() instanceof CompoundTag tag)) {
      throw new IllegalStateException("block state is not a compound: " + state.getValue());
    }
    JsonObject o = new JsonObject();
    for (String key : tag.keySet()) {
      if (!key.equals("Name") && !key.equals("Properties")) {
        throw new IllegalStateException("unexpected key " + key + " in " + tag);
      }
    }
    if (!(tag.get("Name") instanceof StringTag(String name))) {
      throw new IllegalStateException("block state without a string name: " + tag);
    }
    o.addProperty("name", name);
    Tag properties = tag.get("Properties");
    if (properties != null) {
      if (!(properties instanceof CompoundTag compound) || compound.isEmpty()) {
        throw new IllegalStateException("unexpected properties in " + tag);
      }
      JsonObject p = new JsonObject();
      for (String key : new TreeSet<>(compound.keySet())) {
        if (!(compound.get(key) instanceof StringTag(String value))) {
          throw new IllegalStateException("property " + key + " is not a string in " + tag);
        }
        p.addProperty(key, value);
      }
      o.add("properties", p);
    }
    return o;
  }

  private static JsonObject strings(Map<String, String> map) {
    JsonObject o = new JsonObject();
    for (Map.Entry<String, String> e : new TreeMap<>(map).entrySet()) {
      o.addProperty(e.getKey(), e.getValue());
    }
    return o;
  }

  private static JsonArray sorted(Set<String> set) {
    JsonArray a = new JsonArray();
    for (String s : new TreeSet<>(set)) {
      a.add(s);
    }
    return a;
  }

  @SuppressWarnings("unchecked")
  private static <T> T field(Class<?> owner, String name) throws ReflectiveOperationException {
    Field f = owner.getDeclaredField(name);
    f.setAccessible(true);
    return (T) f.get(null);
  }
}
