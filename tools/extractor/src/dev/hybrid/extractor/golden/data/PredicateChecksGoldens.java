// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.extractor.golden.data;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.mojang.serialization.Codec;
import com.mojang.serialization.DynamicOps;
import net.minecraft.advancements.predicates.ItemPredicate;
import net.minecraft.core.component.DataComponentPatch;
import net.minecraft.core.component.predicates.DataComponentPredicate;
import net.minecraft.nbt.NbtOps;
import net.minecraft.nbt.Tag;
import net.minecraft.nbt.TagParser;

/**
 * Whether the client's codecs accept values that only reach the server as NBT inside item
 * components and text: {@code [kind, snbt, accepted]} with the kinds {@code predicates}
 * ({@code DataComponentPredicate.CODEC}, the partial predicates of {@code can_break} /
 * {@code can_place_on} and item predicates), {@code item} ({@code ItemPredicate.CODEC}, the
 * {@code lock} component) and {@code patch} ({@code DataComponentPatch.CODEC}, the components of
 * a {@code show_item} hover event).
 */
public final class PredicateChecksGoldens {
  private PredicateChecksGoldens() {}

  private static final String[][] CASES = {
    // DataComponentPredicate maps.
    {"predicates", "{}"},
    {"predicates", "{damage:{durability:{min:1},damage:3}}"},
    {"predicates", "{'minecraft:damage':{}}"},
    {"predicates", "{damage:{durability:{min:5,max:1}}}"},
    {"predicates", "{damage:{durability:'x'}}"},
    {"predicates", "{damage:{damage:{min:1.5d}}}"},
    {"predicates", "{damage:5}"},
    {"predicates", "{enchantments:[{enchantments:'minecraft:sharpness',levels:{min:1,max:3}}]}"},
    {"predicates", "{enchantments:[{enchantments:['minecraft:sharpness','minecraft:smite']}]}"},
    {"predicates", "{stored_enchantments:[{enchantments:'#minecraft:non_treasure'}]}"},
    {"predicates", "{enchantments:[]}"},
    {"predicates", "{enchantments:[{levels:2}]}"},
    {"predicates", "{enchantments:[{enchantments:'minecraft:nope'}]}"},
    {"predicates", "{enchantments:[{enchantments:'#minecraft:nope'}]}"},
    {"predicates", "{enchantments:{}}"},
    {"predicates", "{potion_contents:{potions:['minecraft:swiftness','minecraft:water']}}"},
    {
      "predicates",
      "{potion_contents:{effects:{contains:[{'minecraft:speed':{amplifier:{min:1},ambient:1b}}]}}}"
    },
    {"predicates", "{potion_contents:{potions:'minecraft:nope'}}"},
    {"predicates", "{potion_contents:{effects:{contains:[{'minecraft:nope':{}}]}}}"},
    {"predicates", "{potion_contents:{effects:{contains:[{'minecraft:speed':{visible:'x'}}]}}}"},
    {"predicates", "{custom_data:{a:1b}}"},
    {"predicates", "{custom_data:'{a:1b}'}"},
    {"predicates", "{custom_data:'{a:'}"},
    {"predicates", "{custom_data:5}"},
    {
      "predicates",
      "{container:{items:{contains:[{items:'minecraft:stone'}],count:[{test:{count:3},"
          + "count:{min:1}}],size:2}}}"
    },
    {"predicates", "{bundle_contents:{items:{size:{max:5}}}}"},
    {"predicates", "{container:{items:{count:[{count:1}]}}}"},
    {"predicates", "{container:{items:{count:[{test:{}}]}}}"},
    {"predicates", "{container:{items:{contains:[{items:'minecraft:nope'}]}}}"},
    {"predicates", "{container:{items:{size:{min:2,max:1}}}}"},
    {"predicates", "{firework_explosion:{shape:'star',has_twinkle:1b}}"},
    {"predicates", "{firework_explosion:{shape:'square'}}"},
    {"predicates", "{firework_explosion:{has_trail:'yes'}}"},
    {"predicates", "{fireworks:{explosions:{contains:[{shape:'burst'}]},flight_duration:2}}"},
    {"predicates", "{fireworks:{explosions:{contains:[{shape:1}]}}}"},
    {"predicates", "{writable_book_content:{pages:{contains:['a']}}}"},
    {"predicates", "{writable_book_content:{pages:{contains:[1]}}}"},
    {
      "predicates",
      "{written_book_content:{pages:{contains:[{text:'a'},'b']},author:'x',title:'t',"
          + "generation:{max:1},resolved:0b}}"
    },
    {"predicates", "{written_book_content:{pages:{contains:[{bogus:1}]}}}"},
    {"predicates", "{written_book_content:{author:1}}"},
    {
      "predicates",
      "{attribute_modifiers:{modifiers:{contains:[{attribute:'minecraft:armor',id:'minecraft:x',"
          + "amount:{min:1.0d},operation:'add_value',slot:'head'}]}}}"
    },
    {"predicates", "{attribute_modifiers:{modifiers:{contains:[{amount:{min:2.0d,max:1.0d}}]}}}"},
    {"predicates", "{attribute_modifiers:{modifiers:{contains:[{operation:'mul'}]}}}"},
    {"predicates", "{attribute_modifiers:{modifiers:{contains:[{id:'Bad Id'}]}}}"},
    {"predicates", "{attribute_modifiers:{modifiers:{contains:[{slot:'tail'}]}}}"},
    {"predicates", "{trim:{material:'minecraft:gold',pattern:'minecraft:coast'}}"},
    {"predicates", "{trim:{material:'minecraft:nope'}}"},
    {"predicates", "{jukebox_playable:{song:'minecraft:cat'}}"},
    {"predicates", "{jukebox_playable:{song:'minecraft:nope'}}"},
    {"predicates", "{'villager/variant':'minecraft:plains'}"},
    {"predicates", "{'villager/variant':'minecraft:nope'}"},
    {"predicates", "{'minecraft:unbreakable':{}}"},
    {"predicates", "{'minecraft:item_name':{x:1}}"},
    {"predicates", "{'minecraft:unbreakable':1}"},
    {"predicates", "{'minecraft:creative_slot_lock':{}}"},
    {"predicates", "{nope:{}}"},
    {"predicates", "{'Bad Key':{}}"},
    // ItemPredicate (lock).
    {"item", "{}"},
    {"item", "{items:'minecraft:stick'}"},
    {"item", "{items:['minecraft:stick','minecraft:stone'],count:{min:1,max:64}}"},
    {"item", "{items:'#minecraft:logs'}"},
    {"item", "{items:[]}"},
    {"item", "{count:5}"},
    {"item", "{components:{'minecraft:custom_name':'Key'}}"},
    {"item", "{components:{damage:3},predicates:{damage:{damage:{min:1}}}}"},
    {"item", "{items:'minecraft:nope'}"},
    {"item", "{items:'#minecraft:nope'}"},
    {"item", "{items:['#minecraft:logs']}"},
    {"item", "{items:5}"},
    {"item", "{count:{min:3,max:1}}"},
    {"item", "{components:{'minecraft:damage':'x'}}"},
    {"item", "{components:{'minecraft:nope':1}}"},
    {"item", "{components:{'minecraft:creative_slot_lock':{}}}"},
    {"item", "{components:{'minecraft:custom_name':{bogus:1}}}"},
    {"item", "{components:{'minecraft:enchantments':{'minecraft:nope':1}}}"},
    {"item", "{predicates:{'minecraft:damage':{durability:'x'}}}"},
    {"item", "{predicates:{container:{items:{contains:[{items:'minecraft:nope'}]}}}}"},
    {"item", "5"},
    // DataComponentPatch (show_item components).
    {"patch", "{}"},
    {"patch", "{'minecraft:damage':3}"},
    {"patch", "{damage:3,'!minecraft:max_damage':{}}"},
    {"patch", "{'minecraft:enchantments':{'minecraft:sharpness':2}}"},
    {"patch", "{'minecraft:custom_name':{text:'a',bold:1b}}"},
    {"patch", "{'minecraft:container':[{slot:0,item:{id:'minecraft:stone'}}]}"},
    {"patch", "{'minecraft:damage':'x'}"},
    {"patch", "{'minecraft:nope':1}"},
    {"patch", "{'!minecraft:nope':{}}"},
    {"patch", "{'minecraft:enchantments':{'minecraft:nope':1}}"},
    {"patch", "{'minecraft:creative_slot_lock':{}}"},
    {"patch", "{'!minecraft:creative_slot_lock':{}}"},
    {"patch", "{'!minecraft:damage':1}"},
    {"patch", "{'minecraft:custom_name':{bogus:1}}"},
    {"patch", "{'minecraft:container':[{slot:0,item:{id:'minecraft:nope'}}]}"},
    {"patch", "{'Bad Key':1}"},
  };

  public static JsonElement extract() throws Exception {
    DynamicOps<Tag> ops =
        DataGoldens.stem().registries().compositeAccess().createSerializationContext(NbtOps.INSTANCE);
    JsonArray out = new JsonArray();
    for (String[] c : CASES) {
      Codec<?> codec =
          switch (c[0]) {
            case "predicates" -> DataComponentPredicate.CODEC;
            case "item" -> ItemPredicate.CODEC;
            case "patch" -> DataComponentPatch.CODEC;
            default -> throw new IllegalArgumentException(c[0]);
          };
      Tag tag = TagParser.create(NbtOps.INSTANCE).parseFully(c[1]);
      JsonArray a = new JsonArray();
      a.add(c[0]);
      a.add(c[1]);
      a.add(codec.parse(ops, tag).isSuccess());
      out.add(a);
    }
    return out;
  }
}
