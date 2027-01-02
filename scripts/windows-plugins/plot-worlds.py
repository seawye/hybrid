"""Starts hybrid.exe in a server folder, creates plot worlds with `/plotsquared setup` on its
console, generates chunks in them, creates a world of the reentrancy test plugin and the worlds
of its stress test when its jar is in plugins/ and stops the server. Fails (exit code 1) when
the server ends on its own, a world does not load or its forced chunks are not generated, a JVM
crash report appears or the stop does not end the process cleanly.

Usage: plot-worlds.py <exe> <server folder> <run name>
       plot-worlds.py <exe> <server folder> --warm   (first start: runtime and class cache)"""
import os
import pathlib
import re
import subprocess
import sys
import threading
import time
import zipfile

exe, srv, name = sys.argv[1], pathlib.Path(sys.argv[2]), sys.argv[3]
warm = name == "--warm"
console_file = srv / ("warm.txt" if warm else f"console-{name}.txt")
out = open(console_file, "wb")
server = subprocess.Popen([exe], cwd=srv, stdin=subprocess.PIPE, stdout=out, stderr=subprocess.STDOUT)
problems = []
# The Windows debugger: the native stacks of a hanging server (the watchdog samples no stacks on
# Windows, and a hang that holds the loader lock keeps the hang report's thread from starting).
CDB = pathlib.Path(r"C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe")


def console():
    return console_file.read_text("utf-8", "replace")


def wait(text, secs, start=0):
    """Whether `text` appears in the console after its first `start` characters within `secs`."""
    end = time.time() + secs
    while time.time() < end:
        if text in console()[start:]:
            return True
        if server.poll() is not None:
            return False
        time.sleep(0.2)
    return False


def send(command, pause=0.0, reply=None, secs=20):
    """Sends a console command; with `reply`, waits up to `secs` for that text in the console
    output after it (and goes on without it) instead of a fixed pause. Returns whether it came."""
    if server.poll() is not None:
        return False
    start = len(console())
    print(">", command, flush=True)
    try:
        server.stdin.write((command + "\n").encode())
        server.stdin.flush()
    except OSError as e:
        print("console:", e, flush=True)
    came = reply is not None and wait(reply, secs, start)
    time.sleep(pause)
    return came


def setup(world):
    """The answers of the plot world dialogue for a plot world named `world`, each with the
    question PlotSquared asks next (the last one creates the world)."""
    answers = ["", "PlotSquared", "normal", "62", "42", "stone", "true", "grass_block",
               "stone_slab", "sandstone_slab", "7", "62", "quartz_block", "stone", "62", "true",
               "false", world]
    replies = (["What generator do you want?", "What world type do you want?"]
               + [f"[Step {step}]" for step in range(1, 15)]
               + ["What do you want your world to be called?", None])
    return [("plotsquared setup " + a if a else "plotsquared setup", r)
            for a, r in zip(answers, replies)]


def chunks_ready(world):
    """Waits until the forced chunks of `world` (-128..127 on both axes) are loaded and ticking:
    the corners and the middle of the area, asked with `execute if loaded` every two seconds."""
    probe = " ".join(f"if loaded {x} 0 {z}" for x, z in
                     [(-128, -128), (127, -128), (-128, 127), (127, 127), (0, 0)])
    end = time.time() + 180
    command = f"execute in minecraft:{world.lower()} {probe} run say forced chunks of {world} ready"
    while time.time() < end and server.poll() is None:
        if send(command, reply=f"] forced chunks of {world} ready", secs=2):
            return True
    return False


# Worlds of `reentrancy stress` in each run.
STRESS_WORLDS = 4


def stress_supported():
    """Whether the reentrancy test plugin has `reentrancy stress` (built from the layer's newest
    source, which may not have it yet)."""
    with zipfile.ZipFile(srv / "plugins" / "Reentrancy.jar") as jar:
        return b"reentrancy stress" in jar.read("plugin.yml")


def stacks_on_hang():
    """Once the watchdog reports a hang of 20 s, writes the server's locks and the native
    stacks of all its threads to stacks-<run>.txt (with the debugger, without stopping the
    process) and prints its start."""
    while server.poll() is None:
        if re.search(r"has not responded for [2-9]\d\.", console()):
            break
        time.sleep(1)
    else:
        return
    target = srv / f"stacks-{name}.txt"
    symbols = f"{srv};srv*{os.environ.get('TEMP', srv)}\\sym*https://msdl.microsoft.com/download/symbols"
    command = [str(CDB), "-pv", "-p", str(server.pid), "-y", symbols, "-lines",
               "-c", "!locks; ~*kn 60; q"]
    try:
        with open(target, "wb") as f:
            subprocess.run(command, stdout=f, stderr=subprocess.STDOUT, timeout=300)
        lines = target.read_text("utf-8", "replace").splitlines()
        print(f"hang: the native stacks are in {target.name}; its start:", flush=True)
        print("\n".join(lines[:200]), flush=True)
    except (OSError, subprocess.TimeoutExpired) as e:
        print(f"hang: no native stacks ({e})", flush=True)


if CDB.exists() and not warm:
    threading.Thread(target=stacks_on_hang, daemon=True).start()

if not wait("Done (", 900):
    problems.append("the server did not start")
elif "Cannot install the Open Bukkit Layer:" in console():
    problems.append("Open Bukkit Layer installation failed during startup")
elif warm:
    if not wait("class cache written", 600):
        problems.append("the JVM class cache was not written")
else:
    for i in range(1, 5):
        world = f"Plots{name}x{i}"
        for command, reply in setup(world):
            send(command, reply=reply)
        if not wait("Loaded world " + world, 120):
            problems.append(f"world {world} did not load")
            break
        # Chunks of the plugin generator, generated on the world's threads: the largest area
        # forceload takes (256 chunks).
        send(f"execute in minecraft:{world.lower()} run forceload add -128 -128 127 127")
        if not chunks_ready(world):
            problems.append(f"the forced chunks of world {world} were not generated within 180 s")
            break
    if not problems and (srv / "plugins" / "Reentrancy.jar").exists():
        # Its generator calls back into the server from the compute threads while the world
        # is created: a deadlock or a crash fails the run.
        world = f"Reentrant{name}"
        send(f"reentrancy create {world}", 0)
        if not wait(f"reentrancy create {world}: loaded", 180):
            problems.append(f"world {world} of the reentrancy test did not load")
        else:
            send(f"reentrancy check {world}", 0)
            expected = [f"reentrancy check {world}: blocks: GRASS_BLOCK DIRT STONE BEDROCK cave AIR",
                        f"reentrancy check {world}: set up once: 1"]
            if not all(wait(line, 120) for line in expected):
                problems.append(f"world {world} of the reentrancy test is not as its generator made it")
            elif stress_supported():
                # Server threads that asked the plugin's biome provider end (the stronghold
                # search of each world) while Java starts threads and collects without pause: a
                # thread that leaves the JVM under the system's loader lock hangs the server.
                prefix = f"Stress{name}"
                send(f"reentrancy stress {prefix} {STRESS_WORLDS}", 0)
                if not wait(f"reentrancy stress {prefix}: done {STRESS_WORLDS}", 180):
                    problems.append(f"the {STRESS_WORLDS} worlds of the reentrancy stress test did not "
                                    "all load within 180 s while threads started and the JVM collected")
    time.sleep(10)

if server.poll() is None:
    send("stop", 1)
    try:
        server.wait(180)
    except subprocess.TimeoutExpired:
        server.kill()
        problems.append("the server did not stop within 180 s")
code = server.wait()
out.close()
if code != 0:
    problems.append(f"exit code {code} (0x{code & 0xFFFFFFFF:08X})")
reports = sorted(p.name for p in srv.rglob("hs_err_pid*.log"))
if reports:
    problems.append("JVM crash reports: " + ", ".join(reports))

print("---- console tail ----")
print("\n".join(console().splitlines()[-60:]))
if problems:
    print(f"FAILED ({name}): " + "; ".join(problems), flush=True)
    sys.exit(1)
print(f"passed ({name})", flush=True)
