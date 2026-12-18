// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.launcher;

import java.io.BufferedInputStream;
import java.io.EOFException;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.DirectoryStream;
import java.nio.file.FileVisitResult;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.SimpleFileVisitor;
import java.nio.file.StandardCopyOption;
import java.nio.file.attribute.BasicFileAttributes;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.List;
import org.tukaani.xz.XZIOException;
import org.tukaani.xz.XZInputStream;

/**
 * Unpacks the programs of a platform into {@code <bin>/<release>/}, once: they are decompressed
 * from the platform's xz stream (see {@link Contents}), each is checked against its SHA-256 while
 * it is written, made executable, and the folder only takes its name when all are in place. A folder that is complete is used as it is, so an update Hybrid installs there
 * itself ({@code updates.auto-update}) stays until another release of the jar starts. Folders of
 * other releases are removed.
 */
final class Install {
    private Install() {}

    /** The program to start, unpacked if it is not yet. */
    static Path ensure(Contents contents, String platform, Path bin) throws LaunchException {
        List<Contents.Program> programs = contents.programs(platform);
        Path target = bin.resolve(contents.release());
        Path program = target.resolve(Platform.windows() ? "hybrid.exe" : "hybrid");
        if (complete(target, programs)) {
            return program;
        }
        System.out.println(Launcher.PREFIX + "Unpacking Hybrid " + contents.release() + " ("
                + platform + ") into " + target);
        Path part = bin.resolve(contents.release() + ".part");
        try {
            removeTree(part);
            Files.createDirectories(part);
            unpack(platform, programs, part);
            removeTree(target);
            Files.move(part, target, StandardCopyOption.ATOMIC_MOVE);
            removeOthers(bin, target);
        } catch (IOException e) {
            throw new LaunchException("Cannot unpack Hybrid into " + target + ": " + e
                    + ". The server folder must be writable.");
        }
        // The decoder's 64 MiB dictionary is garbage now: give the heap back, the JVM stays
        // running next to the server.
        System.gc();
        return program;
    }

    private static boolean complete(Path dir, List<Contents.Program> programs) {
        for (Contents.Program p : programs) {
            if (!Files.isRegularFile(dir.resolve(p.file))) {
                return false;
            }
        }
        return true;
    }

    /** Decompresses the programs of {@code platform} into {@code dir}, checking each. */
    private static void unpack(String platform, List<Contents.Program> programs, Path dir)
            throws IOException, LaunchException {
        String stream = platform + "/programs.xz";
        byte[] buffer = new byte[1 << 16];
        try (InputStream in = xz(stream)) {
            for (Contents.Program program : programs) {
                Path to = dir.resolve(program.file);
                MessageDigest digest = sha256();
                try (OutputStream out = Files.newOutputStream(to)) {
                    long left = program.size;
                    while (left > 0) {
                        int n = in.read(buffer, 0, (int) Math.min(buffer.length, left));
                        if (n == -1) {
                            throw Contents.damaged(stream + " ends before " + program.file);
                        }
                        digest.update(buffer, 0, n);
                        out.write(buffer, 0, n);
                        left -= n;
                    }
                }
                String actual = hex(digest.digest());
                if (!actual.equals(program.sha256)) {
                    throw Contents.damaged(platform + "/" + program.file + " has the SHA-256 "
                            + actual + ", expected " + program.sha256);
                }
                if (!program.file.endsWith(".tar.gz") && !to.toFile().setExecutable(true, false)) {
                    throw new IOException("cannot make " + to + " executable");
                }
            }
            if (in.read() != -1) {
                throw Contents.damaged(stream + " holds more than its programs");
            }
        } catch (XZIOException | EOFException e) {
            throw Contents.damaged(stream + ": " + e.getMessage());
        } catch (OutOfMemoryError e) {
            throw new LaunchException("Java has too little memory to unpack Hybrid (about 80"
                    + " MiB are needed once, on the first start of a release). Allow Java more"
                    + " memory, for example -Xmx128M.");
        }
    }

    /** The decompressing stream of an xz file of the jar. */
    private static InputStream xz(String name) throws IOException, LaunchException {
        InputStream raw = Contents.open(name);
        try {
            return new XZInputStream(new BufferedInputStream(raw, 1 << 16));
        } catch (IOException | RuntimeException e) {
            raw.close();
            throw e;
        }
    }

    /** Removes the folders of other releases (and unfinished ones) below {@code bin}. */
    private static void removeOthers(Path bin, Path keep) throws IOException {
        try (DirectoryStream<Path> entries = Files.newDirectoryStream(bin)) {
            for (Path entry : entries) {
                if (!entry.equals(keep)) {
                    removeTree(entry);
                }
            }
        }
    }

    private static void removeTree(Path path) throws IOException {
        if (!Files.exists(path)) {
            return;
        }
        Files.walkFileTree(path, new SimpleFileVisitor<Path>() {
            @Override
            public FileVisitResult visitFile(Path file, BasicFileAttributes attrs) throws IOException {
                Files.delete(file);
                return FileVisitResult.CONTINUE;
            }

            @Override
            public FileVisitResult postVisitDirectory(Path dir, IOException e) throws IOException {
                if (e != null) {
                    throw e;
                }
                Files.delete(dir);
                return FileVisitResult.CONTINUE;
            }
        });
    }

    private static MessageDigest sha256() {
        try {
            return MessageDigest.getInstance("SHA-256");
        } catch (NoSuchAlgorithmException e) {
            // Every Java platform has SHA-256.
            throw new IllegalStateException(e);
        }
    }

    private static String hex(byte[] bytes) {
        StringBuilder text = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) {
            text.append(String.format("%02x", b & 0xff));
        }
        return text.toString();
    }
}
