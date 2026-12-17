// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.launcher;

import java.io.Console;
import java.lang.reflect.Method;
import java.nio.file.Files;
import java.nio.file.Paths;

/**
 * Whether a person sits at the console this JVM was started in. Then the server gets that
 * console itself (its line editor, Tab completion, the EULA question, keeping a Windows window
 * open after a failed start), and Ctrl-C and a closed terminal reach it directly, as without the
 * jar. In a container or panel, under systemd or with redirected input the launcher passes the
 * input on through a pipe instead, so nothing there ever waits for an answer.
 */
final class Terminal {
    private Terminal() {}

    /**
     * Whether the server can take over the console: both standard input and output are a
     * terminal, this is no container, and this JVM can leave Ctrl-C (and the hangup of a closed
     * terminal) to the server. Then those signals are ignored here from now on.
     */
    static boolean takeOver() {
        return attached() && !container() && ignoreTerminalSignals();
    }

    private static boolean attached() {
        // Java 22 to 24 would otherwise set up their JLine console, which touches the terminal.
        System.setProperty("jdk.console", "java.base");
        Console console = System.console();
        if (console == null) {
            return false;
        }
        try {
            // Java 22 and newer may give a console for redirected streams; isTerminal tells.
            Method isTerminal = Console.class.getMethod("isTerminal");
            return Boolean.TRUE.equals(isTerminal.invoke(console));
        } catch (NoSuchMethodException e) {
            // Up to Java 21 there is a console only for a terminal.
            return true;
        } catch (ReflectiveOperationException | RuntimeException e) {
            return false;
        }
    }

    /** Pterodactyl/Pelican, Docker, Podman: a terminal there may have nobody watching it. */
    private static boolean container() {
        return System.getenv("P_SERVER_UUID") != null
                || Files.exists(Paths.get("/.dockerenv"))
                || Files.exists(Paths.get("/run/.containerenv"));
    }

    /**
     * Ignores Ctrl-C (and on Linux and macOS the hangup of a closed terminal) in this JVM: the
     * terminal delivers them to the server as well, which stops cleanly by itself, and a second
     * signal from here would end a server that is still starting without saving. Whether that
     * worked.
     */
    private static boolean ignoreTerminalSignals() {
        try {
            Class<?> signal = Class.forName("sun.misc.Signal");
            Class<?> handler = Class.forName("sun.misc.SignalHandler");
            Object ignore = handler.getField("SIG_IGN").get(null);
            Method handle = signal.getMethod("handle", signal, handler);
            if (!Platform.windows()) {
                handle.invoke(null, signal.getConstructor(String.class).newInstance("HUP"), ignore);
            }
            // Last: Ctrl-C ignored here must mean the server has the console.
            handle.invoke(null, signal.getConstructor(String.class).newInstance("INT"), ignore);
            return true;
        } catch (ReflectiveOperationException | RuntimeException | LinkageError e) {
            return false;
        }
    }
}
