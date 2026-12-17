// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.extractor.golden;

import java.lang.classfile.ClassFile;
import java.lang.classfile.ClassModel;
import java.lang.classfile.FieldModel;
import java.lang.reflect.AccessFlag;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.CompletableFuture;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;
import net.minecraft.core.component.DataComponentPatch;
import net.minecraft.core.component.PatchedDataComponentMap;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.material.FlowingFluid;
import net.minecraft.world.level.material.Fluid;

/**
 * Keeps Vanilla's shared default stacks the same for every scenario of a recorder JVM.
 *
 * <p>One recorder JVM records many scenarios, each on a new server, but what Vanilla keeps in
 * static fields outlives the server. Vanilla shares some {@code ItemStack}s as defaults (the
 * trial key of {@code VaultConfig.DEFAULT}). Such a stack is created under the server that first
 * uses its class, and its components keep that server's item components as their prototype;
 * the next server binds new item components, so a stack of the same item no longer has the same
 * components as the default and every default vault rejects its key, which no fresh Vanilla
 * server does. A stack is also mutable: a scenario that changed one would change every later
 * scenario of the JVM.
 *
 * <p>{@link #start} finds every static field of Vanilla's jar that holds an {@code ItemStack},
 * directly or as a field of the object it holds (a record such as {@code VaultConfig}), while
 * Vanilla bootstraps. {@link #bind}, called when a server has bound its item components, binds
 * each stack to them and fails if one still differs from a new stack of the same item, count
 * and components. {@link #check}, called after every scenario, compares each stack with what it
 * held when first seen: a changed stack is restored and named, so the scenario fails and the
 * change never leaks into the next one.
 *
 * <p>{@link #freshCaches} empties the caches Vanilla fills lazily, JVM wide, with a value that
 * depends on the world asked first, so every server starts with them as a fresh Vanilla JVM
 * does and a recording never depends on the scenarios recorded before it.
 */
final class StaticGuard {
  private static final String ITEM_STACK = "Lnet/minecraft/world/item/ItemStack;";

  /** A shared stack with its count and components when first seen. */
  private record Guarded(String name, ItemStack stack, int count, DataComponentPatch patch) {}

  /** The guarded fields as {@code {class, field}}. */
  private static CompletableFuture<List<String[]>> fields;

  private static List<Guarded> guarded;

  /** Changes {@link #bind} found (a restart within a scenario), named by the next check. */
  private static final List<String> changed = new ArrayList<>();

  private StaticGuard() {}

  /** Starts looking for the guarded fields in the background (before the bootstrap). */
  static synchronized void start() {
    if (fields == null) {
      fields = CompletableFuture.supplyAsync(StaticGuard::find);
    }
  }

  /**
   * Binds the guarded stacks to the item components of the server just loaded; the first call
   * initializes their classes, with the unique seeds left as they were.
   */
  static synchronized void bind() {
    if (guarded == null) {
      start();
      long unique = ParityHooks.uniqueCount();
      List<Guarded> out = new ArrayList<>();
      try {
        for (String[] f : fields.join()) {
          guard(f[0], f[1], out);
        }
      } catch (ReflectiveOperationException e) {
        throw new IllegalStateException("static guard: " + e, e);
      }
      ParityHooks.uniqueCount(unique);
      guarded = out;
    }
    restoreChanged();
    for (Guarded g : guarded) {
      ItemStack stack = g.stack();
      if (stack.isEmpty()) {
        continue;
      }
      try {
        Field prototype = PatchedDataComponentMap.class.getDeclaredField("prototype");
        prototype.setAccessible(true);
        prototype.set(components(stack), stack.typeHolder().components());
      } catch (ReflectiveOperationException e) {
        throw new IllegalStateException("static guard: cannot bind " + g.name(), e);
      }
      ItemStack fresh = new ItemStack(stack.typeHolder(), stack.getCount(), stack.getComponentsPatch());
      if (!ItemStack.matches(stack, fresh)) {
        throw new IllegalStateException(
            "static guard: " + g.name() + " stays bound to an earlier server: " + stack.getComponents());
      }
    }
  }

  /**
   * Empties the JVM wide caches whose values depend on the world that filled them, as a fresh
   * Vanilla JVM has them.
   *
   * <p>{@code FlowingFluid.getShape} keeps one shape per fluid state in the fluid singleton
   * ({@code computeIfAbsent} with the height at the position asked first: a full block below the
   * same fluid, else its own height), so without this the first source a recorder JVM asked
   * about decides how every later scenario's sources clip. A scan of the jar for lazily filled
   * maps and static random sources found no other such state on the server side
   * ({@code RedstoneTorchBlock.RECENT_TOGGLES} is keyed by level, {@code Block.SHAPE_FULL_BLOCK_CACHE}
   * and {@code EndSpikeFeature.SPIKE_CACHE} only hold pure functions of their key,
   * {@code EnchantingTableBlockEntity.RANDOM} is only used on the client).
   */
  static void freshCaches() {
    try {
      Field shapes = FlowingFluid.class.getDeclaredField("shapes");
      shapes.setAccessible(true);
      for (Fluid fluid : BuiltInRegistries.FLUID) {
        if (fluid instanceof FlowingFluid) {
          ((java.util.Map<?, ?>) shapes.get(fluid)).clear();
        }
      }
    } catch (ReflectiveOperationException e) {
      throw new IllegalStateException("static guard: cannot empty the fluid shapes: " + e, e);
    }
  }

  /**
   * Restores every guarded stack that changed since it was first seen and names them, or
   * returns {@code null} if none did.
   */
  static synchronized String check() {
    if (guarded == null) {
      return null;
    }
    restoreChanged();
    if (changed.isEmpty()) {
      return null;
    }
    String text =
        "the scenario changed JVM wide Vanilla state (restored for the next scenarios): "
            + String.join("; ", changed);
    changed.clear();
    return text;
  }

  private static void restoreChanged() {
    for (Guarded g : guarded) {
      ItemStack stack = g.stack();
      if (stack.getCount() != g.count() || !stack.getComponentsPatch().equals(g.patch())) {
        changed.add(
            g.name() + ": " + g.count() + " " + g.patch() + " -> " + stack.getCount() + " "
                + stack.getComponentsPatch());
        stack.setCount(g.count());
        components(stack).restorePatch(g.patch());
      }
    }
  }

  private static PatchedDataComponentMap components(ItemStack stack) {
    try {
      Field f = ItemStack.class.getDeclaredField("components");
      f.setAccessible(true);
      return (PatchedDataComponentMap) f.get(stack);
    } catch (ReflectiveOperationException e) {
      throw new IllegalStateException("static guard: " + e, e);
    }
  }

  /** Every static field of Vanilla's jar that holds an {@code ItemStack}. */
  private static List<String[]> find() {
    try {
      Path jar = Path.of(ItemStack.class.getProtectionDomain().getCodeSource().getLocation().toURI());
      List<ClassModel> models = new ArrayList<>();
      try (JarFile file = new JarFile(jar.toFile())) {
        for (JarEntry e : Collections.list(file.entries())) {
          if (e.getName().startsWith("net/minecraft/") && e.getName().endsWith(".class")) {
            try (var in = file.getInputStream(e)) {
              models.add(ClassFile.of().parse(in.readAllBytes()));
            }
          }
        }
      }
      // The types whose instances hold a stack: ItemStack and every class with a stack field.
      Set<String> holders = new HashSet<>();
      holders.add(ITEM_STACK);
      for (ClassModel m : models) {
        for (FieldModel f : m.fields()) {
          if (!f.flags().has(AccessFlag.STATIC) && f.fieldType().equalsString(ITEM_STACK)) {
            holders.add("L" + m.thisClass().asInternalName() + ";");
          }
        }
      }
      List<String[]> out = new ArrayList<>();
      for (ClassModel m : models) {
        for (FieldModel f : m.fields()) {
          if (f.flags().has(AccessFlag.STATIC) && holders.contains(f.fieldType().stringValue())) {
            out.add(
                new String[] {
                  m.thisClass().asInternalName().replace('/', '.'), f.fieldName().stringValue()
                });
          }
        }
      }
      return out;
    } catch (java.io.IOException | java.net.URISyntaxException e) {
      throw new IllegalStateException("static guard: " + e, e);
    }
  }

  private static void guard(String owner, String name, List<Guarded> out)
      throws ReflectiveOperationException {
    Field field = Class.forName(owner, true, ItemStack.class.getClassLoader()).getDeclaredField(name);
    field.setAccessible(true);
    Object value = field.get(null);
    String label = owner.substring(owner.lastIndexOf('.') + 1) + "." + name;
    if (value instanceof ItemStack stack) {
      add(label, stack, out);
      return;
    }
    if (value == null) {
      return;
    }
    for (Field inner : value.getClass().getDeclaredFields()) {
      if (!Modifier.isStatic(inner.getModifiers()) && inner.getType() == ItemStack.class) {
        inner.setAccessible(true);
        if (inner.get(value) instanceof ItemStack stack) {
          add(label + "." + inner.getName(), stack, out);
        }
      }
    }
  }

  private static void add(String name, ItemStack stack, List<Guarded> out) {
    for (Guarded g : out) {
      if (g.stack() == stack) {
        return;
      }
    }
    out.add(new Guarded(name, stack, stack.getCount(), stack.getComponentsPatch()));
  }
}
