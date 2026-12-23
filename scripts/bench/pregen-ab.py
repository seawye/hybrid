#!/usr/bin/env python3
"""Pre-generation run of one Hybrid build for `cargo xtask ab -- pregen` (runs on the A/B machine).

usage: pregen-ab.py <server dir> <cpus|auto> <workers,...> <radius,...> [builtin,chunky,chunky<n>]
                    [<layer dir>]

<server dir> holds the `hybrid` binary. Each run: fresh world (fixed seed), the server pinned
to <cpus> (auto: one thread of each of the first five physical cores of this machine's cpuset),
a warm-up area (radius 512 blocks around 0,0), then the measured area (square, radius R blocks
around 1000000,1000000). One JSON line per mode, worker count and radius: chunks/s, CPU ms per
chunk (CPU time of the whole process tree), peak RSS and world size. Modes: builtin (`/hybrid
pregen`, default) and chunky (the same areas with the Bukkit plugin Chunky, `Chunky.jar` next to
this script, through the Open Bukkit Layer the server sets up itself; its RSS includes the JVM),
chunky<n> the same with n chunks in flight (Chunky's chunky.maxWorkingCount). With <layer dir>
the Chunky runs install that layer build into plugins/openbukkit/ instead of the released one.
With PREGEN_AB_GENERATOR=<name> the overworld uses the generator `plugin:<name>` of the native
plugin `Generator.soul` next to this script.
With PREGEN_AB_TRACE=1 each line also has "trace": one sample a second (`hybrid memory` and
`hybrid status`: RSS, the memory parts, loaded chunks and entities, the chunk work counters,
and in Chunky runs the JVM heap after the last collection and its committed size).
"""
import json, os, queue, re, shutil, subprocess, sys, threading, time

SEED = "114862964781274189"
PORT = 30950
TICK = os.sysconf("SC_CLK_TCK")
DONE = re.compile(r"Pregeneration of .* finished: ([\d,.]+) chunks")
CHUNKY_DONE = re.compile(r"Task finished for \S+\. Processed: ([\d,.]+) chunks")
LAYER = None
CHUNKY = os.path.join(os.path.dirname(os.path.abspath(__file__)), "Chunky.jar")
GENERATOR = os.environ.get("PREGEN_AB_GENERATOR")
ASKED = re.compile(r"pregen confirm within")
READY = re.compile(r"Done \(|[Rr]eady|Listening|listening")
TRACE = os.environ.get("PREGEN_AB_TRACE") == "1"
PART = re.compile(r"• ([A-Za-z ]+): ([\d.]+) (B|KiB|MiB|GiB)$")
UNIT = {"B": 1 / 2**20, "KiB": 1 / 1024, "MiB": 1, "GiB": 1024}
WORLD = re.compile(r"• overworld: ([\d,]+) chunks, ([\d,]+) entities")
WORK = re.compile(r"Chunk work since start: ([\d,]+) made full, .* ([\d,]+) unloaded before full, "
                  r"([\d,]+) full unload")
GC = re.compile(r"(\d+)M->(\d+)M\((\d+)M\)")


def auto_cpus():
    cpus = []
    for part in open("/sys/fs/cgroup/cpuset.cpus.effective").read().strip().split(","):
        a, _, b = part.partition("-")
        cpus += range(int(a), int(b or a) + 1)
    cores = {}
    for c in cpus:
        try:
            key = open(f"/sys/devices/system/cpu/cpu{c}/topology/thread_siblings_list").read().strip()
        except OSError:
            key = str(c)
        cores.setdefault(key, []).append(c)
    return ",".join(str(core[0]) for core in list(cores.values())[:5])


def tree(pid):
    out = [pid]
    try:
        for t in os.listdir(f"/proc/{pid}/task"):
            with open(f"/proc/{pid}/task/{t}/children") as f:
                for c in f.read().split():
                    out += tree(int(c))
    except OSError:
        pass
    return out


def cpu_s(pid):
    total = 0.0
    for q in tree(pid):
        try:
            with open(f"/proc/{q}/stat") as f:
                parts = f.read().rsplit(")", 1)[1].split()
            total += (int(parts[11]) + int(parts[12])) / TICK
        except OSError:
            pass
    return total


def rss_peak_mib(pid):
    best = 0.0
    for q in tree(pid):
        try:
            with open(f"/proc/{q}/status") as f:
                for line in f:
                    if line.startswith("VmHWM:"):
                        best = max(best, int(line.split()[1]) / 1024)
        except OSError:
            pass
    return best


def rss_mib(pid):
    total = 0
    for q in tree(pid):
        try:
            with open(f"/proc/{q}/status") as f:
                total += next((int(l.split()[1]) for l in f if l.startswith("VmRSS:")), 0)
        except OSError:
            pass
    return total // 1024


def trace_line(sample, line):
    """Adds what a line of the sampled commands' output (or the JVM's GC log) says."""
    if m := PART.search(line):
        key = m.group(1).strip().lower().replace(" ", "_")
        sample[key] = round(float(m.group(2)) * UNIT[m.group(3)], 1)
    elif m := WORLD.search(line):
        sample["loaded"], sample["live_entities"] = (int(g.replace(",", "")) for g in m.groups())
    elif m := WORK.search(line):
        sample["full"], sample["unloaded_early"], sample["unloaded_full"] = (
            int(g.replace(",", "")) for g in m.groups())
    elif m := GC.search(line):
        sample["jvm_heap"], sample["jvm_committed"] = int(m.group(2)), int(m.group(3))


def setup(folder, mode):
    plugins, kept = os.path.join(folder, "plugins"), os.path.join(folder, "plugins.chunky")
    if os.path.isdir(plugins):
        # Left by a Chunky run that ended early: kept for the next one.
        shutil.rmtree(kept, ignore_errors=True)
        os.rename(plugins, kept)
    for d in ("world", "logs", "hybrid-pregen.json", "plugins.chunky/Chunky"):
        p = os.path.join(folder, d)
        if os.path.isdir(p):
            shutil.rmtree(p)
        elif os.path.exists(p):
            os.remove(p)
    if mode.startswith("chunky"):
        # The layer and its Java runtime stay between Chunky runs (set up by the first); the
        # built-in runs have no plugins.
        if os.path.isdir(kept):
            os.rename(kept, plugins)
        os.makedirs(plugins, exist_ok=True)
        shutil.copy(CHUNKY, os.path.join(plugins, "Chunky.jar"))
        if LAYER:
            # A build of its own: auto-setup keeps it (and adds the Java runtime).
            shutil.copytree(LAYER, os.path.join(plugins, "openbukkit"), dirs_exist_ok=True)
    if GENERATOR:
        os.makedirs(plugins, exist_ok=True)
        shutil.copy(os.path.join(os.path.dirname(CHUNKY), "Generator.soul"), plugins)
        with open(os.path.join(folder, "hybrid.toml"), "w") as f:
            f.write(f'[worlds."minecraft:overworld".generation]\ngenerator = "plugin:{GENERATOR}"\n')
    with open(os.path.join(folder, "server.properties"), "w") as f:
        f.write(f"online-mode=false\nserver-ip=127.0.0.1\nserver-port={PORT}\nlevel-seed={SEED}\n"
                "view-distance=10\nsimulation-distance=10\nmotd=bench\npause-when-empty-seconds=-1\n")
    with open(os.path.join(folder, "eula.txt"), "w") as f:
        f.write("eula=true\n")


def commands(mode, x, z, r):
    if mode.startswith("chunky"):
        return ("chunky world world", f"chunky center {x} {z}", f"chunky radius {r}",
                "chunky shape square", "chunky start"), CHUNKY_DONE
    return (f"hybrid pregen start center {x} {z} radius {r} shape square",
            "hybrid pregen confirm"), DONE


def run(folder, cpus, threads, radius, mode):
    setup(folder, mode)
    env = dict(os.environ, HYBRID_EULA="true", HYBRID_COLOR="never",
               HYBRID_PERFORMANCE__THREADS__COMPUTE=str(threads))
    jvm = []
    if mode.startswith("chunky") and mode != "chunky":
        jvm.append(f"-Dchunky.maxWorkingCount={int(mode[6:])}")
    if TRACE and mode.startswith("chunky"):
        jvm.append("-Xlog:gc:stdout")
    if jvm:
        env["OPENBUKKIT_JVM_OPTIONS"] = " ".join(jvm)
    p = subprocess.Popen(["taskset", "-c", cpus, "./hybrid"], cwd=folder, env=env,
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         text=True, bufsize=1)
    lines = queue.Queue()
    tail = []
    samples, phase = [{}], ["start"]

    def reader():
        for line in p.stdout:
            if TRACE:
                trace_line(samples[-1], line.rstrip())
            lines.put((time.monotonic(), line.rstrip()))
        lines.put((time.monotonic(), None))
    threading.Thread(target=reader, daemon=True).start()

    def wait(rx, timeout):
        end = time.monotonic() + timeout
        while True:
            try:
                t, line = lines.get(timeout=max(0.1, end - time.monotonic()))
            except queue.Empty:
                t, line = time.monotonic(), ""
            if line is None:
                raise SystemExit("server ended\n" + "\n".join(tail[-40:]))
            if line:
                tail.append(line)
                if m := rx.search(line):
                    return t, m
            if time.monotonic() > end:
                p.kill()
                raise SystemExit(f"timeout waiting for {rx.pattern}\n" + "\n".join(tail[-40:]))

    t0 = time.monotonic()
    # The first Chunky run sets up the layer and its Java runtime (downloads).
    wait(READY, 900 if mode.startswith("chunky") else 300)
    time.sleep(3)
    res = {"mode": mode, "threads": threads, "radius": radius, "cpus": cpus,
           "ready_s": round(time.monotonic() - t0, 1)}
    sampling = threading.Event()

    def sampler():
        # One sample a second; the output of its commands fills it until the next one starts.
        while not sampling.wait(1.0):
            heap = {k: samples[-1][k] for k in ("jvm_heap", "jvm_committed") if k in samples[-1]}
            samples.append(dict(heap, t=round(time.monotonic() - t0, 1), phase=phase[0],
                                rss=rss_mib(p.pid)))
            try:
                p.stdin.write("hybrid memory\nhybrid status\n")
                p.stdin.flush()
            except (OSError, ValueError):
                return
    if TRACE:
        threading.Thread(target=sampler, daemon=True).start()
    for name, (x, z, r) in (("warmup", (0, 0, 512)), ("measured", (1000000, 1000000, radius))):
        c0 = cpu_s(p.pid)
        s = time.monotonic()
        cmds, done = commands(mode, x, z, r)
        phase[0] = name
        for c in cmds:
            p.stdin.write(c + "\n")
            p.stdin.flush()
            if c.startswith("hybrid pregen start"):
                # Asked once the area is counted: a confirmation before that is lost.
                wait(ASKED, 60)
            else:
                time.sleep(0.2)
        t, m = wait(done, 7200)
        secs = t - s
        n = int(re.sub(r"[,.]", "", m.group(1)))
        used = cpu_s(p.pid) - c0
        res[name] = {"chunks": n, "seconds": round(secs, 2), "chunks_per_s": round(n / secs, 1),
                     "cpu_s": round(used, 1), "cpu_ms_per_chunk": round(used * 1000 / n, 2)}
        time.sleep(2)
    sampling.set()
    res["peak_rss_mib"] = round(rss_peak_mib(p.pid))
    if TRACE:
        res["trace"] = [x for x in samples if "t" in x]
    p.stdin.write("stop\n")
    p.stdin.flush()
    try:
        p.wait(120)
    except subprocess.TimeoutExpired:
        p.kill()
    world = os.path.join(folder, "world")
    res["world_mib"] = round(sum(os.path.getsize(os.path.join(dp, f))
                                 for dp, _, fs in os.walk(world) for f in fs) / 2**20, 1)
    if mode.startswith("chunky"):
        os.rename(os.path.join(folder, "plugins"), os.path.join(folder, "plugins.chunky"))
    print(json.dumps(res), flush=True)


def main():
    folder, cpus, workers, radii = sys.argv[1:5]
    modes = sys.argv[5] if len(sys.argv) > 5 else "builtin"
    global LAYER
    LAYER = sys.argv[6] if len(sys.argv) > 6 else None
    cpus = auto_cpus() if cpus == "auto" else cpus
    for mode in modes.split(","):
        for r in radii.split(","):
            for t in workers.split(","):
                run(folder, cpus, int(t), int(r), mode)


main()
