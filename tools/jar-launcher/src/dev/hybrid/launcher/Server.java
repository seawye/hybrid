// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.launcher;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * Runs the server program in the working directory: its output goes straight to this process's.
 * With a person at the console ({@link Terminal}) the server gets the console itself, and Ctrl-C
 * or a closed terminal reach it directly; a SIGTERM of this JVM alone is passed on (Linux, macOS).
 * Otherwise the console input (a panel's commands, its {@code stop}) is passed on as it comes, and
 * a stop of this JVM (SIGTERM, Ctrl-C) stops the server with the console command {@code stop}, on
 * every system the same (a signal on top of the Ctrl-C the server got itself would end a server
 * that is still starting without saving). Restarts and updates of the server replace the program
 * in its own process ({@code /hybrid restart}): the launcher keeps waiting for it.
 */
final class Server {
    private Server() {}

    /** Runs {@code program} with {@code args} and returns its exit code. */
    static int run(Path program, List<String> args, Map<String, String> environment)
            throws LaunchException {
        List<String> command = new ArrayList<>();
        command.add(program.toString());
        command.addAll(args);
        boolean terminal = Terminal.takeOver();
        ProcessBuilder builder = new ProcessBuilder(command)
                .redirectInput(terminal ? ProcessBuilder.Redirect.INHERIT : ProcessBuilder.Redirect.PIPE)
                .redirectOutput(ProcessBuilder.Redirect.INHERIT)
                .redirectError(ProcessBuilder.Redirect.INHERIT);
        builder.environment().putAll(environment);
        // The server counts this JVM among the processes of a console window it may keep open.
        builder.environment().put("HYBRID_JAR", "1");
        Process process;
        try {
            process = builder.start();
        } catch (IOException e) {
            throw new LaunchException("Cannot start " + program + ": " + e.getMessage()
                    + ". Hybrid is a native program: the host must allow running programs in"
                    + " the server folder (it may be mounted noexec).");
        }
        if (terminal) {
            Runtime.getRuntime().addShutdownHook(new Thread(() -> passOn(process), "stop"));
            return waitFor(process);
        }
        OutputStream console = process.getOutputStream();
        Runtime.getRuntime().addShutdownHook(new Thread(() -> stop(process, console), "stop"));
        Thread input = new Thread(() -> forward(System.in, console), "console input");
        input.setDaemon(true);
        input.start();
        return waitFor(process);
    }

    /** Copies the console input to the server until either side ends, then closes it. */
    private static void forward(InputStream in, OutputStream console) {
        byte[] buffer = new byte[8192];
        try {
            int n;
            while ((n = in.read(buffer)) != -1) {
                synchronized (console) {
                    console.write(buffer, 0, n);
                    console.flush();
                }
            }
        } catch (IOException e) {
            // The server ended or closed its input.
        }
        synchronized (console) {
            try {
                console.close();
            } catch (IOException e) {
                // Already closed.
            }
        }
    }

    /**
     * The JVM is shutting down while the server runs: stops it, waits for it and ends the JVM
     * with its exit code.
     */
    private static void stop(Process process, OutputStream console) {
        if (!process.isAlive()) {
            return;
        }
        System.out.println(Launcher.PREFIX + "Stopping the server ...");
        if (!sendStop(console)) {
            // The console input is closed: SIGTERM on Linux and macOS (Windows ends it at once).
            process.destroy();
        }
        int code = waitFor(process);
        System.out.flush();
        Runtime.getRuntime().halt(code);
    }

    /**
     * The JVM is shutting down while the server has the console. Ctrl-C and a closed terminal
     * are ignored here, so this is a SIGTERM of this JVM alone (Linux, macOS): passed on, the
     * server stops cleanly. On Windows a closed window or logoff reaches the server itself, and
     * ending it from here would end it without saving: only waits.
     */
    private static void passOn(Process process) {
        if (!process.isAlive()) {
            return;
        }
        if (!Platform.windows()) {
            process.destroy();
        }
        int code = waitFor(process);
        System.out.flush();
        Runtime.getRuntime().halt(code);
    }

    private static boolean sendStop(OutputStream console) {
        synchronized (console) {
            try {
                console.write("stop\n".getBytes(StandardCharsets.UTF_8));
                console.flush();
                return true;
            } catch (IOException e) {
                return false;
            }
        }
    }

    private static int waitFor(Process process) {
        boolean interrupted = false;
        try {
            while (true) {
                try {
                    return process.waitFor();
                } catch (InterruptedException e) {
                    interrupted = true;
                }
            }
        } finally {
            if (interrupted) {
                Thread.currentThread().interrupt();
            }
        }
    }
}
