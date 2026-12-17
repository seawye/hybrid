// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.extractor.golden.data;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.mojang.serialization.DynamicOps;
import io.netty.buffer.Unpooled;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.component.TypedDataComponent;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.nbt.TagParser;
import net.minecraft.network.RegistryFriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.resources.Identifier;
import net.minecraft.world.item.Item;

/**
 * Component values on the wire: what the client decodes in item stacks ({@code
 * DataComponentPatch.STREAM_CODEC}, each value with its type's stream codec).
 *
 * <p>{@code defaults}: per component type the count and line hash of {@code "<item> <hex>"} over
 * the default components of every item in registry order, and the distinct values when there
 * are at most {@link #MAX_DISTINCT}. {@code samples}: {@code [type, snbt, hex]} for the sample
 * values of {@link ComponentHashesGoldens} and values the defaults do not reach.
 */
public final class ComponentWireGoldens {
  private ComponentWireGoldens() {}

  private static final int MAX_DISTINCT = 64;

  private static final String[][] SAMPLES = {
    {"tooltip_display", "{}"},
    {"tooltip_display", "{split_lines:0b}"},
    {"tooltip_display", "{hide_tooltip:1b,hidden_components:['minecraft:banner_patterns']}"},
    {
      "consumable",
      "{consume_seconds:2.5f,animation:'drink',has_consume_particles:0b,"
          + "on_consume_effects:[{type:'minecraft:clear_all_effects'},"
          + "{type:'minecraft:teleport_randomly',diameter:8.0f}]}"
    },
    {"consumable", "{sound:'minecraft:entity.generic.drink'}"},
    {"equippable", "{slot:'head'}"},
    {
      "equippable",
      "{slot:'chest',equip_sound:'minecraft:item.armor.equip_iron',asset_id:'minecraft:iron',"
          + "allowed_entities:'minecraft:zombie',dispensable:0b,swappable:0b,damage_on_hurt:0b,"
          + "equip_on_interact:1b,can_be_sheared:1b,shearing_sound:'minecraft:item.shears.snip'}"
    },
    {"banner_patterns", "[{pattern:'minecraft:rhombus',color:'cyan'},{pattern:'minecraft:border',color:'black'}]"},
    {"item_name", "{translate:'block.minecraft.ominous_banner'}"},
    {"intangible_projectile", "{}"},
    {"waxed", "{}"},
    {"tooltip_style", "'minecraft:custom'"},
    {"sulfur_cube_content", "{id:'minecraft:stone',count:2}"},
    {"villager/variant", "'minecraft:desert'"},
    {"wolf/variant", "'minecraft:pale'"},
    {"wolf/sound_variant", "'minecraft:classic'"},
    {"wolf/collar", "'red'"},
    {"fox/variant", "'snow'"},
    {"salmon/size", "'large'"},
    {"parrot/variant", "'blue'"},
    {"tropical_fish/pattern", "'kob'"},
    {"tropical_fish/base_color", "'red'"},
    {"tropical_fish/pattern_color", "'blue'"},
    {"mooshroom/variant", "'brown'"},
    {"rabbit/variant", "'black'"},
    {"pig/variant", "'minecraft:cold'"},
    {"pig/sound_variant", "'minecraft:classic'"},
    {"cow/variant", "'minecraft:warm'"},
    {"cow/sound_variant", "'minecraft:classic'"},
    {"chicken/sound_variant", "'minecraft:classic'"},
    {"zombie_nautilus/variant", "'minecraft:warm'"},
    {"frog/variant", "'minecraft:cold'"},
    {"horse/variant", "'white'"},
    {"painting/variant", "'minecraft:kebab'"},
    {"llama/variant", "'creamy'"},
    {"axolotl/variant", "'lucy'"},
    {"cat/variant", "'minecraft:black'"},
    {"cat/sound_variant", "'minecraft:classic'"},
    {"cat/collar", "'red'"},
    {"sheep/color", "'red'"},
    {"shulker/color", "'red'"},
  };

  public static JsonElement extract() throws Exception {
    RegistryAccess access = DataGoldens.stem().registries().compositeAccess();
    DynamicOps<Tag> nbtOps = access.createSerializationContext(NbtOps.INSTANCE);

    Map<String, List<String>> lines = new TreeMap<>();
    Map<String, TreeSet<String>> distinct = new TreeMap<>();
    for (Item item : BuiltInRegistries.ITEM) {
      String itemName = BuiltInRegistries.ITEM.getKey(item).toString();
      for (TypedDataComponent<?> c : item.components()) {
        if (c.type().isTransient()) {
          continue;
        }
        String type = BuiltInRegistries.DATA_COMPONENT_TYPE.getKey(c.type()).toString();
        String hex = wire(access, c);
        lines.computeIfAbsent(type, k -> new ArrayList<>()).add(itemName + " " + hex);
        distinct.computeIfAbsent(type, k -> new TreeSet<>()).add(hex);
      }
    }
    JsonObject defaults = new JsonObject();
    for (Map.Entry<String, List<String>> e : lines.entrySet()) {
      JsonObject o = new JsonObject();
      o.addProperty("count", e.getValue().size());
      o.addProperty("hash", DataGoldens.hash(e.getValue()));
      TreeSet<String> values = distinct.get(e.getKey());
      if (values.size() <= MAX_DISTINCT) {
        JsonArray a = new JsonArray();
        values.forEach(a::add);
        o.add("values", a);
      }
      defaults.add(e.getKey(), o);
    }

    JsonArray samples = new JsonArray();
    List<String> errors = new ArrayList<>();
    List<String[]> all = new ArrayList<>(List.of(ComponentHashesGoldens.SAMPLES));
    all.addAll(List.of(SAMPLES));
    for (String[] s : all) {
      JsonArray a = new JsonArray();
      a.add("minecraft:" + s[0]);
      a.add(s[1]);
      try {
        a.add(sample(access, nbtOps, s[0], s[1]));
      } catch (Exception e) {
        errors.add(s[0] + " " + s[1] + ": " + e.getMessage());
      }
      samples.add(a);
    }
    if (!errors.isEmpty()) {
      throw new IllegalStateException("bad samples:\n" + String.join("\n", errors));
    }

    JsonObject root = new JsonObject();
    root.add("defaults", defaults);
    root.add("samples", samples);
    return root;
  }

  private static String sample(
      RegistryAccess access, DynamicOps<Tag> nbtOps, String typeName, String snbt)
      throws Exception {
    DataComponentType<?> type =
        BuiltInRegistries.DATA_COMPONENT_TYPE.getValue(Identifier.withDefaultNamespace(typeName));
    if (type == null) {
      throw new IllegalArgumentException("unknown component type " + typeName);
    }
    return parsed(access, nbtOps, type, TagParser.create(NbtOps.INSTANCE).parseFully(snbt));
  }

  private static <T> String parsed(
      RegistryAccess access, DynamicOps<Tag> nbtOps, DataComponentType<T> type, Tag tag) {
    T value =
        type.codecOrThrow()
            .parse(nbtOps, tag)
            .getOrThrow(e -> new IllegalArgumentException(type + " " + tag + ": " + e));
    return wire(access, new TypedDataComponent<>(type, value));
  }

  @SuppressWarnings("unchecked")
  private static <T> String wire(RegistryAccess access, TypedDataComponent<T> c) {
    RegistryFriendlyByteBuf buf = new RegistryFriendlyByteBuf(Unpooled.buffer(), access);
    ((StreamCodec<RegistryFriendlyByteBuf, T>) c.type().streamCodec()).encode(buf, c.value());
    byte[] bytes = new byte[buf.readableBytes()];
    buf.readBytes(bytes);
    return HexFormat.of().formatHex(bytes);
  }
}
