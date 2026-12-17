// Copyright Hybrid Contributors. Licensed under the Apache License, Version 2.0.
package dev.hybrid.launcher;

/** Why the server cannot start, as a message for the console. */
final class LaunchException extends Exception {
    private static final long serialVersionUID = 1L;

    LaunchException(String message) {
        super(message);
    }
}
