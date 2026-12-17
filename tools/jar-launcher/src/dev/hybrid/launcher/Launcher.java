// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.launcher;

import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Starts Hybrid from a server jar, for hosts that only start jars ({@code java -jar
 * hybrid.jar nogui}). The jar holds the release programs of every platform, or of one (the
 * jar per platform); those of this machine are unpacked once into
 * {@code .hybrid/bin/<release>/} of the server folder (the working directory) and the program
 * is started there with the jar's arguments. The JVM ends with the server's exit code.
 */
public final class Launcher {
    /** Starts every line this launcher prints itself. */
    static final String PREFIX = "[Hybrid jar] ";

    private Launcher() {}

    public static void main(String[] args) {
        int code;
        try {
            code = run(args);
        } catch (LaunchException e) {
            System.err.println(PREFIX + e.getMessage());
            code = 1;
        }
        System.exit(code);
    }

    private static int run(String[] args) throws LaunchException {
        Contents contents = Contents.read();
        String platform = Platform.current(contents);
        Path dir = Paths.get("").toAbsolutePath();
        Path program = Install.ensure(contents, platform, dir.resolve(".hybrid").resolve("bin"));
        Map<String, String> environment = new HashMap<>();
        LayerJava.offer(contents.layerJava(), dir, environment);
        return Server.run(program, serverArguments(args), environment);
    }

    /**
     * The arguments for the program: the jar's, without the Vanilla server's {@code nogui}
     * (Hybrid has no window to turn off).
     */
    static List<String> serverArguments(String[] args) {
        List<String> result = new ArrayList<>();
        for (String arg : args) {
            if (!arg.equals("nogui") && !arg.equals("--nogui") && !arg.equals("-nogui")) {
                result.add(arg);
            }
        }
        return result;
    }
}
