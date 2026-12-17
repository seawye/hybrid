// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.extractor;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.Type;
import java.util.IdentityHashMap;
import java.util.Map;
import net.minecraft.core.Holder;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.entity.EntityAttachment;
import net.minecraft.world.entity.EntityAttachments;
import net.minecraft.world.entity.EntityDimensions;
import net.minecraft.world.entity.EntityType;
import net.minecraft.world.entity.EntityTypes;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.ai.attributes.Attribute;
import net.minecraft.world.entity.ai.attributes.AttributeSupplier;
import net.minecraft.world.entity.ai.attributes.DefaultAttributes;
import net.minecraft.world.phys.Vec3;

/** Entity type facts and the default attributes of living entity types. */
final class Entities {
  private Entities() {}

  @SuppressWarnings("unchecked")
  static JsonObject extract() {
    Map<EntityType<?>, Class<?>> classes = entityClasses();
    JsonArray types = new JsonArray();
    for (int id = 0; id < BuiltInRegistries.ENTITY_TYPE.size(); id++) {
      EntityType<?> t = BuiltInRegistries.ENTITY_TYPE.byId(id);
      EntityDimensions d = t.getDimensions();
      JsonObject o = new JsonObject();
      o.addProperty("name", BuiltInRegistries.ENTITY_TYPE.getKey(t).toString());
      o.addProperty("category", t.getCategory().getName());
      o.addProperty("width", d.width());
      o.addProperty("height", d.height());
      o.addProperty("eye_height", d.eyeHeight());
      o.addProperty("fixed_size", d.fixed());
      addAttachments(o, d.attachments());
      EntityDimensions baby = babyDimensions(classes.get(t));
      if (baby != null) {
        JsonObject b = new JsonObject();
        b.addProperty("width", baby.width());
        b.addProperty("height", baby.height());
        b.addProperty("eye_height", baby.eyeHeight());
        addAttachments(b, baby.attachments());
        o.add("baby", b);
      }
      o.addProperty("fire_immune", t.fireImmune());
      o.addProperty("summonable", t.canSummon());
      o.addProperty("can_spawn_far_from_player", t.canSpawnFarFromPlayer());
      o.addProperty("tracking_range", t.clientTrackingRange());
      o.addProperty("update_interval", t.updateInterval());
      o.addProperty("track_deltas", t.trackDeltas());
      if (DefaultAttributes.hasSupplier(t)) {
        AttributeSupplier sup =
            DefaultAttributes.getSupplier((EntityType<? extends LivingEntity>) t);
        JsonObject attrs = new JsonObject();
        for (Attribute a : BuiltInRegistries.ATTRIBUTE) {
          Holder<Attribute> h = BuiltInRegistries.ATTRIBUTE.wrapAsHolder(a);
          if (sup.hasAttribute(h)) {
            attrs.addProperty(BuiltInRegistries.ATTRIBUTE.getKey(a).toString(), sup.getBaseValue(h));
          }
        }
        o.add("attributes", attrs);
      }
      types.add(o);
    }
    JsonArray attributes = new JsonArray();
    for (int id = 0; id < BuiltInRegistries.ATTRIBUTE.size(); id++) {
      Attribute a = BuiltInRegistries.ATTRIBUTE.byId(id);
      JsonObject o = new JsonObject();
      o.addProperty("name", BuiltInRegistries.ATTRIBUTE.getKey(a).toString());
      o.addProperty("default", a.getDefaultValue());
      o.addProperty("syncable", a.isClientSyncable());
      o.addProperty("sentiment", sentiment(a));
      attributes.add(o);
    }
    JsonObject root = new JsonObject();
    root.add("entity_types", types);
    root.add("attributes", attributes);
    return root;
  }

  /**
   * The attribute's `Sentiment` in lower case, read from the style of an increase (`getStyle`):
   * blue for a positive, red for a negative, grey for a neutral one.
   */
  private static String sentiment(Attribute a) {
    return switch (a.getStyle(true)) {
      case BLUE -> "positive";
      case RED -> "negative";
      default -> "neutral";
    };
  }

  /** The passenger points and the vehicle point of a type's (or its baby's) dimensions. */
  private static void addAttachments(JsonObject o, EntityAttachments a) {
    JsonArray passengers = new JsonArray();
    for (int i = 0; ; i++) {
      Vec3 p = a.getNullable(EntityAttachment.PASSENGER, i, 0.0F);
      if (p == null) {
        break;
      }
      passengers.add(vec(p));
    }
    o.add("passenger_attachments", passengers);
    o.add("vehicle_attachment", vec(a.get(EntityAttachment.VEHICLE, 0, 0.0F)));
  }

  private static JsonArray vec(Vec3 v) {
    JsonArray a = new JsonArray();
    a.add(v.x);
    a.add(v.y);
    a.add(v.z);
    return a;
  }

  /** The entity class of each type, from the type arguments of the {@code EntityTypes} fields. */
  private static Map<EntityType<?>, Class<?>> entityClasses() {
    Map<EntityType<?>, Class<?>> out = new IdentityHashMap<>();
    for (Field f : EntityTypes.class.getDeclaredFields()) {
      if (!Modifier.isStatic(f.getModifiers()) || f.getType() != EntityType.class) {
        continue;
      }
      try {
        f.setAccessible(true);
        Type g = f.getGenericType();
        if (g instanceof ParameterizedType p && p.getActualTypeArguments()[0] instanceof Class<?> c) {
          out.put((EntityType<?>) f.get(null), c);
        }
      } catch (ReflectiveOperationException | RuntimeException e) {
        // Not a type field: skipped.
      }
    }
    return out;
  }

  /**
   * The {@code BABY_DIMENSIONS} a baby of the class (or the nearest superclass that declares
   * them together with its own {@code getDefaultDimensions}) uses, or null for the type's
   * dimensions at the age scale.
   */
  private static EntityDimensions babyDimensions(Class<?> c) {
    for (; c != null; c = c.getSuperclass()) {
      try {
        Field f = c.getDeclaredField("BABY_DIMENSIONS");
        if (!Modifier.isStatic(f.getModifiers()) || f.getType() != EntityDimensions.class) {
          continue;
        }
        c.getDeclaredMethod("getDefaultDimensions", net.minecraft.world.entity.Pose.class);
        f.setAccessible(true);
        return (EntityDimensions) f.get(null);
      } catch (NoSuchFieldException | NoSuchMethodException e) {
        // Look further up.
      } catch (ReflectiveOperationException e) {
        return null;
      }
    }
    return null;
  }
}
