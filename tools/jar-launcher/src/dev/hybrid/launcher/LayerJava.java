// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.launcher;

import java.io.IOException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.Map;

/**
 * The Java runtime of the Open Bukkit Layer (Paper and Spigot plugins), which Hybrid starts inside
 * its own process: when this JVM's Java is at least the release the layer needs, it is passed on
 * as {@code JAVA_HOME}, so no second runtime is downloaded. Otherwise Hybrid's
 * {@code plugins.openbukkit.auto-setup} downloads one, as without the jar.
 */
final class LayerJava {
    private LayerJava() {}

    static void offer(int needed, Path serverDir, Map<String, String> environment) {
        int feature = feature(System.getProperty("java.specification.version", ""));
        Path home = Paths.get(System.getProperty("java.home", ""));
        boolean plugins = hasPluginJars(serverDir.resolve("plugins"));
        if (feature >= needed && Files.isRegularFile(libjvm(home))) {
            environment.put("JAVA_HOME", home.toString());
            if (plugins) {
                System.out.println(Launcher.PREFIX + "Paper/Spigot plugins run on this Java ("
                        + feature + ", " + home + ").");
            }
        } else if (plugins) {
            System.out.println(Launcher.PREFIX + "This Java (" + feature + ") is older than Java "
                    + needed + ", which Paper/Spigot plugins need here: Hybrid downloads a"
                    + " Java runtime for them into plugins/openbukkit/runtime/. Where the host blocks"
                    + " downloads, start this jar with Java " + needed + " or newer.");
        }
    }

    /** The feature release of a {@code java.specification.version} ({@code 1.8} is 8). */
    static int feature(String version) {
        String major = version.startsWith("1.") ? version.substring(2) : version;
        int end = 0;
        while (end < major.length() && Character.isDigit(major.charAt(end))) {
            end++;
        }
        return end == 0 ? 0 : Integer.parseInt(major.substring(0, end));
    }

    /** Where the server VM library of a Java home lies; the layer loads it. */
    private static Path libjvm(Path home) {
        if (Platform.windows()) {
            return home.resolve("bin").resolve("server").resolve("jvm.dll");
        }
        String library = System.getProperty("os.name", "").startsWith("Mac") ? "libjvm.dylib" : "libjvm.so";
        return home.resolve("lib").resolve("server").resolve(library);
    }

    private static boolean hasPluginJars(Path plugins) {
        if (!Files.isDirectory(plugins)) {
            return false;
        }
        try (DirectoryStream<Path> jars = Files.newDirectoryStream(plugins, "*.jar")) {
            return jars.iterator().hasNext();
        } catch (IOException e) {
            return false;
        }
    }
}
