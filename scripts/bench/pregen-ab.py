#!/usr/bin/env python3
"""Pre-generation run of one Hybrid build for `cargo xtask ab -- pregen` (runs on the A/B machine).

usage: pregen-ab.py <server dir> <cpus|auto> <workers,...> <radius,...>

<server dir> holds the `hybrid` binary. Each run: fresh world (fixed seed), the server pinned
to <cpus> (auto: one thread of each of the first five physical cores of this machine's cpuset),
a warm-up area (radius 512 blocks around 0,0), then the measured area (square, radius R blocks
around 1000000,1000000). One JSON line per worker count and radius: chunks/s, CPU ms per chunk
(CPU time of the whole process tree), peak RSS and world size.
"""
import json, os, queue, re, shutil, subprocess, sys, threading, time

SEED = "114862964781274189"
PORT = 30950
TICK = os.sysconf("SC_CLK_TCK")
DONE = re.compile(r"Pregeneration of .* finished: ([\d,.]+) chunks")
READY = re.compile(r"Done \(|[Rr]eady|Listening|listening")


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


def setup(folder):
    for d in ("world", "logs", "hybrid-pregen.json"):
        p = os.path.join(folder, d)
        if os.path.isdir(p):
            shutil.rmtree(p)
        elif os.path.exists(p):
            os.remove(p)
    with open(os.path.join(folder, "server.properties"), "w") as f:
        f.write(f"online-mode=false\nserver-ip=127.0.0.1\nserver-port={PORT}\nlevel-seed={SEED}\n"
                "view-distance=10\nsimulation-distance=10\nmotd=bench\npause-when-empty-seconds=-1\n")
    with open(os.path.join(folder, "eula.txt"), "w") as f:
        f.write("eula=true\n")


def run(folder, cpus, threads, radius):
    setup(folder)
    env = dict(os.environ, HYBRID_EULA="true", HYBRID_COLOR="never",
               HYBRID_PERFORMANCE__THREADS__COMPUTE=str(threads))
    p = subprocess.Popen(["taskset", "-c", cpus, "./hybrid"], cwd=folder, env=env,
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         text=True, bufsize=1)
    lines = queue.Queue()
    tail = []

    def reader():
        for line in p.stdout:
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
    wait(READY, 300)
    time.sleep(3)
    res = {"threads": threads, "radius": radius, "cpus": cpus, "ready_s": round(time.monotonic() - t0, 1)}
    for name, (x, z, r) in (("warmup", (0, 0, 512)), ("measured", (1000000, 1000000, radius))):
        c0 = cpu_s(p.pid)
        s = time.monotonic()
        for c in (f"hybrid pregen start center {x} {z} radius {r} shape square", "hybrid pregen confirm"):
            p.stdin.write(c + "\n")
            p.stdin.flush()
            time.sleep(0.2)
        t, m = wait(DONE, 7200)
        secs = t - s
        n = int(re.sub(r"[,.]", "", m.group(1)))
        used = cpu_s(p.pid) - c0
        res[name] = {"chunks": n, "seconds": round(secs, 2), "chunks_per_s": round(n / secs, 1),
                     "cpu_s": round(used, 1), "cpu_ms_per_chunk": round(used * 1000 / n, 2)}
        time.sleep(2)
    res["peak_rss_mib"] = round(rss_peak_mib(p.pid))
    p.stdin.write("stop\n")
    p.stdin.flush()
    try:
        p.wait(120)
    except subprocess.TimeoutExpired:
        p.kill()
    world = os.path.join(folder, "world")
    res["world_mib"] = round(sum(os.path.getsize(os.path.join(dp, f))
                                 for dp, _, fs in os.walk(world) for f in fs) / 2**20, 1)
    print(json.dumps(res), flush=True)


def main():
    folder, cpus, workers, radii = sys.argv[1:5]
    cpus = auto_cpus() if cpus == "auto" else cpus
    for r in radii.split(","):
        for t in workers.split(","):
            run(folder, cpus, int(t), int(r))


main()
