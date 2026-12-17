// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.launcher;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * What the jar holds, from its {@code hybrid/release.txt} (written by
 * scripts/release/server-jar.sh: {@code release <name>}, {@code platforms <platform>...} with every
 * platform of the release, then {@code <platform> <sha256> <size> <file>} per program of the
 * platforms in this jar) and {@code hybrid/openbukkit.txt} (the release's pin of the Bukkit
 * layer). The programs of a platform are one xz stream, {@code <platform>/programs.xz}: the
 * programs one after the other in the order of their lines, so xz finds what they share.
 */
final class Contents {
    /** Where the jar keeps everything of Hybrid. */
    static final String ROOT = "hybrid/";

    /** One program of a platform: its file name, SHA-256 (lower-case hex) and size in bytes. */
    static final class Program {
        final String file;
        final String sha256;
        final long size;

        Program(String file, String sha256, long size) {
            this.file = file;
            this.sha256 = sha256;
            this.size = size;
        }
    }

    private final String release;
    private final List<String> releasePlatforms;
    private final Map<String, List<Program>> platforms;
    private final int layerJava;

    private Contents(String release, List<String> releasePlatforms,
            Map<String, List<Program>> platforms, int layerJava) {
        this.release = release;
        this.releasePlatforms = releasePlatforms;
        this.platforms = platforms;
        this.layerJava = layerJava;
    }

    static Contents read() throws LaunchException {
        String release = null;
        List<String> releasePlatforms = new ArrayList<>();
        Map<String, List<Program>> platforms = new LinkedHashMap<>();
        for (String line : lines("release.txt")) {
            String[] fields = line.split(" ");
            if (fields.length == 2 && fields[0].equals("release")) {
                release = fields[1];
            } else if (fields.length >= 2 && fields[0].equals("platforms")) {
                releasePlatforms.addAll(Arrays.asList(fields).subList(1, fields.length));
            } else if (fields.length == 4 && fields[1].matches("[0-9a-f]{64}")
                    && fields[2].matches("[0-9]{1,12}")) {
                platforms.computeIfAbsent(fields[0], p -> new ArrayList<>())
                        .add(new Program(fields[3], fields[1], Long.parseLong(fields[2])));
            } else {
                throw damaged("release.txt has an invalid line: " + line);
            }
        }
        int layerJava = 0;
        for (String line : lines("openbukkit.txt")) {
            if (line.matches("java [0-9]{1,4}")) {
                layerJava = Integer.parseInt(line.substring("java ".length()));
            }
        }
        if (release == null || platforms.isEmpty() || layerJava == 0
                || !releasePlatforms.containsAll(platforms.keySet())) {
            throw damaged("release.txt or openbukkit.txt is incomplete");
        }
        return new Contents(release, releasePlatforms, platforms, layerJava);
    }

    /** The release, as the name of its folder: {@code <version>-mc<minecraft>}. */
    String release() {
        return release;
    }

    /** The platforms with programs ({@code linux-x86_64}, ...). */
    Iterable<String> platforms() {
        return Collections.unmodifiableSet(platforms.keySet());
    }

    /** Every platform the release has a build for, also those of other jars. */
    List<String> releasePlatforms() {
        return Collections.unmodifiableList(releasePlatforms);
    }

    /** The file name of the release's jar for {@code platform} alone. */
    String jarFor(String platform) {
        return "hybrid-" + release + "-" + platform + ".jar";
    }

    /** The file name of the release's jar for every platform. */
    String jarForAll() {
        return "hybrid-" + release + ".jar";
    }

    /** The programs of {@code platform}; empty for one the jar has none of. */
    List<Program> programs(String platform) {
        List<Program> programs = platforms.get(platform);
        return programs == null ? Collections.<Program>emptyList() : programs;
    }

    /** The oldest Java release the Open Bukkit Layer runs on (the pin's {@code java} line). */
    int layerJava() {
        return layerJava;
    }

    /** A file of the jar below {@link #ROOT}. */
    static InputStream open(String name) throws LaunchException {
        InputStream in = Contents.class.getClassLoader().getResourceAsStream(ROOT + name);
        if (in == null) {
            throw damaged(ROOT + name + " is missing");
        }
        return in;
    }

    static LaunchException damaged(String why) {
        return new LaunchException(
                "This jar is damaged (" + why + "). Download it again from the Hybrid release.");
    }

    /** The lines of a text file of the jar, without blank lines and {@code #} comments. */
    private static List<String> lines(String name) throws LaunchException {
        List<String> lines = new ArrayList<>();
        try (BufferedReader reader =
                new BufferedReader(new InputStreamReader(open(name), StandardCharsets.UTF_8))) {
            String line;
            while ((line = reader.readLine()) != null) {
                line = line.trim();
                if (!line.isEmpty() && !line.startsWith("#")) {
                    lines.add(line);
                }
            }
        } catch (IOException e) {
            throw damaged(ROOT + name + ": " + e.getMessage());
        }
        return lines;
    }
}
