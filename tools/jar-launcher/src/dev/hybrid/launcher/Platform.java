// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.launcher;

import java.util.Locale;

/** The platform this JVM runs on, named as in the release: {@code <os>-<arch>}. */
final class Platform {
    private Platform() {}

    static boolean windows() {
        return osName().startsWith("windows");
    }

    /**
     * This machine's platform, if the jar has programs for it. Otherwise names the jar of the
     * release for it, or, when the release has none, the systems it has builds for.
     */
    static String current(Contents contents) throws LaunchException {
        String os = osName();
        String arch = System.getProperty("os.arch", "").toLowerCase(Locale.ROOT);
        String platform = os(os) + "-" + arch(arch);
        if (!contents.programs(platform).isEmpty()) {
            return platform;
        }
        String system = System.getProperty("os.name") + ", " + arch;
        if (contents.releasePlatforms().contains(platform)) {
            throw new LaunchException("This jar holds Hybrid for " + String.join(", ",
                    contents.platforms()) + ", not for this system (" + system + "). Download "
                    + contents.jarFor(platform) + " (or " + contents.jarForAll()
                    + " for every system) from the same Hybrid release.");
        }
        throw new LaunchException("Hybrid has no build for this system (" + system
                + "). Builds exist for: " + String.join(", ", contents.releasePlatforms())
                + (arch.matches("x86|i[3-6]86") ? ". This Java is 32-bit: use a 64-bit Java." : "."));
    }

    private static String osName() {
        return System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
    }

    private static String os(String name) {
        if (name.startsWith("linux")) {
            return "linux";
        }
        if (name.startsWith("windows")) {
            return "windows";
        }
        if (name.startsWith("mac") || name.startsWith("darwin")) {
            return "macos";
        }
        return name;
    }

    private static String arch(String arch) {
        switch (arch) {
            case "amd64":
            case "x86_64":
                return "x86_64";
            case "aarch64":
            case "arm64":
                return "aarch64";
            default:
                return arch;
        }
    }
}
