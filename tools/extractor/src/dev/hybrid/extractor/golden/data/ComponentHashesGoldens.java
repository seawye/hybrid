// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.extractor.golden.data;

import com.google.common.hash.HashCode;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.mojang.serialization.DynamicOps;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentType;
import net.minecraft.core.component.TypedDataComponent;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.nbt.TagParser;
import net.minecraft.resources.Identifier;
import net.minecraft.util.HashOps;
import net.minecraft.world.item.Item;

/**
 * Component hashes as the server compares them with the client's predicted stacks
 * ({@code HashedPatchMap}: CRC32C over {@code HashOps} of the persistent codec, with registry
 * context).
 *
 * <p>{@code defaults}: per component type the count and line hash of {@code "<item> <hash>"} over
 * the default components of every item in registry order. {@code samples}: {@code [type, snbt,
 * hash]} for persistent values that exercise the codec shapes the defaults do not (text styles,
 * nested stacks, booleans in lists, arrays).
 */
public final class ComponentHashesGoldens {
  private ComponentHashesGoldens() {}

  static final String[][] SAMPLES = {
    {"custom_name", "'plain'"},
    {"custom_name", "{text:'plain'}"},
    {"custom_name", "{type:'text',text:'typed'}"},
    {"custom_name", "{text:'a',color:'red',bold:1b,italic:0b}"},
    {"custom_name", "{text:'a',color:'#ff5555'}"},
    {"custom_name", "{text:'a',color:'#0000aa',underlined:1b,strikethrough:1b,obfuscated:0b}"},
    {"custom_name", "['a','b',{text:'c',italic:0b}]"},
    {"custom_name", "[{text:'a',extra:['x']},'b']"},
    {"custom_name", "{text:'',extra:['x',{text:'y',color:'gold'}]}"},
    {"custom_name", "{translate:'item.minecraft.stone',with:['s',3,{text:'t'},1b]}"},
    {"custom_name", "{translate:'a.b',fallback:'F',with:[]}"},
    {"custom_name", "{text:'s',shadow_color:-1}"},
    {"custom_name", "{text:'s',shadow_color:[1.0f,0.5f,0.0f,1.0f]}"},
    {"custom_name", "{text:'s',insertion:'i',font:'minecraft:alt'}"},
    {"custom_name", "{text:'a',click_event:{action:'change_page',page:3}}"},
    {"custom_name", "{text:'a',click_event:{action:'run_command',command:'/say hi'}}"},
    {"custom_name", "{text:'a',hover_event:{action:'show_text',value:{text:'h',bold:1b}}}"},
    {"custom_name", "{text:'a',hover_event:{action:'show_item',id:'minecraft:stone'}}"},
    {
      "custom_name",
      "{text:'a',hover_event:{action:'show_item',id:'minecraft:stone',count:2,"
          + "components:{'minecraft:enchantment_glint_override':1b,'!minecraft:max_stack_size':{}}}}"
    },
    {
      "custom_name",
      "{text:'a',hover_event:{action:'show_entity',id:'minecraft:pig',"
          + "uuid:[I;1,2,3,4],name:'Pig'}}"
    },
    {
      "custom_name",
      "{text:'a',hover_event:{action:'show_entity',id:'minecraft:pig',"
          + "uuid:'00000001-0000-0002-0000-000300000004'}}"
    },
    {"custom_name", "{keybind:'key.jump'}"},
    {"custom_name", "{score:{name:'@p',objective:'o'}}"},
    {"custom_name", "{selector:'@a',separator:{text:', ',color:'gray'}}"},
    {"custom_name", "{nbt:'a.b',entity:'@s',interpret:1b}"},
    {"custom_name", "{nbt:'a.b',storage:'minecraft:s',interpret:0b}"},
    {"item_name", "{text:'Ünïcödé ✓ 𝄞'}"},
    {"lore", "['a',{text:'b',underlined:1b}]"},
    {"lore", "[]"},
    {"enchantments", "{'minecraft:sharpness':3,'minecraft:unbreaking':1}"},
    {"stored_enchantments", "{'minecraft:mending':1}"},
    {
      "custom_data",
      "{a:1b,b:[1,2],c:[I;1,2],d:{e:'x'},f:1.5d,g:[B;1b,2b],h:[L;1L],i:2s,j:3L,k:1.0f,"
          + "l:[{x:1},{y:2}],m:[],n:''}"
    },
    {"custom_data", "{}"},
    {"damage", "5"},
    {"repair_cost", "3"},
    {"max_stack_size", "16"},
    {"rarity", "'epic'"},
    {"dyed_color", "1193046"},
    {"enchantment_glint_override", "1b"},
    {"enchantment_glint_override", "0b"},
    {"unbreakable", "{}"},
    {"glider", "{}"},
    {"potion_contents", "{potion:'minecraft:swiftness'}"},
    {
      "potion_contents",
      "{potion:'minecraft:swiftness',custom_color:255,custom_name:'n',custom_effects:["
          + "{id:'minecraft:speed',amplifier:1b,duration:100,show_icon:1b,ambient:1b},"
          + "{id:'minecraft:haste',duration:20,show_particles:0b,show_icon:0b,"
          + "hidden_effect:{id:'minecraft:haste',amplifier:2b,duration:400,show_icon:1b}}]}"
    },
    {"potion_contents", "'minecraft:water'"},
    {"potion_contents", "{custom_color:255,custom_name:'n'}"},
    {"potion_contents", "{custom_effects:[{id:'minecraft:speed',amplifier:1b,duration:100,ambient:1b}]}"},
    {"potion_contents", "{custom_effects:[{id:'minecraft:haste',duration:20,show_particles:0b}]}"},
    {"potion_contents", "{custom_effects:[{id:'minecraft:haste',show_icon:0b}]}"},
    {
      "potion_contents",
      "{custom_effects:[{id:'minecraft:haste',duration:20,hidden_effect:{amplifier:2b,duration:400}}]}"
    },
    {"suspicious_stew_effects", "[{id:'minecraft:night_vision',duration:100},{id:'minecraft:poison'}]"},
    {
      "written_book_content",
      "{title:{raw:'T'},author:'A',generation:1,pages:[{raw:'p1'},"
          + "{raw:{text:'p2',bold:1b},filtered:'f'}],resolved:1b}"
    },
    {"writable_book_content", "{pages:[{raw:'x',filtered:'y'},{raw:'z'}]}"},
    {"firework_explosion", "{shape:'star',colors:[I;1,2],fade_colors:[I;3],has_trail:1b}"},
    {
      "fireworks",
      "{flight_duration:2b,explosions:[{shape:'burst',has_twinkle:1b},{shape:'creeper'}]}"
    },
    {
      "container",
      "[{slot:0,item:{id:'minecraft:stone',count:3}},{slot:2,item:{id:'minecraft:diamond_sword',"
          + "components:{'minecraft:damage':5,'!minecraft:max_damage':{}}}}]"
    },
    {"bundle_contents", "[{id:'minecraft:stone'},{id:'minecraft:dirt',count:64}]"},
    {"charged_projectiles", "[{id:'minecraft:arrow'}]"},
    {"use_remainder", "{id:'minecraft:bowl'}"},
    {"profile", "{name:'Steve',id:[I;1,2,3,4]}"},
    {"profile", "{name:'Steve'}"},
    {"trim", "{material:'minecraft:gold',pattern:'minecraft:coast'}"},
    {"banner_patterns", "[{pattern:'minecraft:stripe_top',color:'red'}]"},
    {"base_color", "'lime'"},
    {
      "attribute_modifiers",
      "[{type:'minecraft:armor',id:'minecraft:x',amount:1.0d,operation:'add_value',slot:'head'},"
          + "{type:'minecraft:attack_damage',id:'minecraft:y',amount:2.5d,"
          + "operation:'add_multiplied_total',display:{type:'hidden'}}]"
    },
    {"can_break", "{blocks:'minecraft:stone'}"},
    {
      "can_place_on",
      "[{blocks:'#minecraft:logs',state:{axis:'y'}},{blocks:['minecraft:dirt','minecraft:sand']}]"
    },
    {"can_break", "{blocks:'minecraft:chest',nbt:'{Items:[]}'}"},
    {"lock", "{items:'minecraft:stick'}"},
    {"lodestone_tracker", "{target:{dimension:'minecraft:overworld',pos:[I;1,2,3]},tracked:0b}"},
    {"tooltip_display", "{hide_tooltip:1b,hidden_components:['minecraft:damage']}"},
    {"custom_model_data", "{floats:[1.0f],flags:[1b,0b],strings:['a'],colors:[I;255]}"},
    {"block_state", "{facing:'north',lit:'true'}"},
    {"entity_data", "{id:'minecraft:pig',NoAI:1b}"},
    {"block_entity_data", "{id:'minecraft:chest',Items:[]}"},
    {"bucket_entity_data", "{Health:3.0f}"},
    {"map_id", "7"},
    {"map_decorations", "{a:{type:'minecraft:player',x:1.0d,z:2.0d,rotation:0.5f}}"},
    {"food", "{nutrition:1,saturation:0.5f,can_always_eat:1b}"},
    {"tool", "{rules:[{blocks:'#minecraft:mineable/pickaxe',speed:4.0f,correct_for_drops:1b}]}"},
    {"debug_stick_state", "{'minecraft:oak_stairs':'facing'}"},
    {"recipes", "['minecraft:stick']"},
    {"container_loot", "{loot_table:'minecraft:chests/simple_dungeon',seed:5L}"},
    {"pot_decorations", "{back:{id:'minecraft:brick'},front:{id:'minecraft:angler_pottery_sherd'}}"},
    {"note_block_sound", "'minecraft:block.note_block.bell'"},
    {"instrument", "'minecraft:ponder_goat_horn'"},
    {"jukebox_playable", "'minecraft:cat'"},
    {
      "sign_text_front",
      "{messages:['a','b',{text:'c',bold:1b},''],color:'red',has_glowing_text:1b}"
    },
  };

  public static JsonElement extract() throws Exception {
    RegistryAccess access = DataGoldens.stem().registries().compositeAccess();
    DynamicOps<HashCode> hashOps = access.createSerializationContext(HashOps.CRC32C_INSTANCE);
    DynamicOps<Tag> nbtOps = access.createSerializationContext(NbtOps.INSTANCE);

    Map<String, List<String>> lines = new TreeMap<>();
    for (Item item : BuiltInRegistries.ITEM) {
      String itemName = BuiltInRegistries.ITEM.getKey(item).toString();
      for (TypedDataComponent<?> c : item.components()) {
        if (c.type().isTransient()) {
          continue;
        }
        String type = BuiltInRegistries.DATA_COMPONENT_TYPE.getKey(c.type()).toString();
        int hash = c.encodeValue(hashOps).getOrThrow().asInt();
        lines.computeIfAbsent(type, k -> new ArrayList<>()).add(itemName + " " + hash);
      }
    }
    JsonObject defaults = new JsonObject();
    for (Map.Entry<String, List<String>> e : lines.entrySet()) {
      JsonObject o = new JsonObject();
      o.addProperty("count", e.getValue().size());
      o.addProperty("hash", DataGoldens.hash(e.getValue()));
      defaults.add(e.getKey(), o);
    }

    JsonArray samples = new JsonArray();
    List<String> errors = new ArrayList<>();
    for (String[] s : SAMPLES) {
      JsonArray a = new JsonArray();
      a.add("minecraft:" + s[0]);
      a.add(s[1]);
      try {
        a.add(sampleHash(s[0], s[1], nbtOps, hashOps));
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

  private static int sampleHash(
      String typeName, String snbt, DynamicOps<Tag> nbtOps, DynamicOps<HashCode> hashOps)
      throws Exception {
    DataComponentType<?> type =
        BuiltInRegistries.DATA_COMPONENT_TYPE.getValue(Identifier.withDefaultNamespace(typeName));
    if (type == null) {
      throw new IllegalArgumentException("unknown component type " + typeName);
    }
    return hash(type, TagParser.create(NbtOps.INSTANCE).parseFully(snbt), nbtOps, hashOps);
  }

  private static <T> int hash(
      DataComponentType<T> type, Tag tag, DynamicOps<Tag> nbtOps, DynamicOps<HashCode> hashOps) {
    T value =
        type.codecOrThrow()
            .parse(nbtOps, tag)
            .getOrThrow(e -> new IllegalArgumentException(type + " " + tag + ": " + e));
    return new TypedDataComponent<>(type, value).encodeValue(hashOps).getOrThrow().asInt();
  }
}
