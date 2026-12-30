"""Local integration check for Hybrid protocol 779. Use an isolated disposable world."""
import asyncio
import math
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import uuid
import zlib


def varint(n):
    if n < 128:
        return bytes([n])
    return bytes([128 | (n & 127)]) + varint(n >> 7)


class Client:
    def __init__(self, number):
        self.name = f"TowerBot{number}"
        self.positions = []
        self.loot = 0
        self.loaded = False
        self.compression = False

    def send(self, packet_id, body=b""):
        packet = varint(packet_id) + body
        if self.compression:
            packet = b"\0" + packet  # all our replies are smaller than the default 256 bytes
        self.writer.write(varint(len(packet)) + packet)

    async def read(self):
        size = 0
        for shift in range(0, 35, 7):
            byte = (await self.reader.readexactly(1))[0]
            size |= (byte & 127) << shift
            if byte < 128:
                break
        if not 0 < size <= 8_388_608:
            raise ValueError("Unexpected packet length")
        packet = await self.reader.readexactly(size)
        if self.compression:
            if packet[0] == 0:
                packet = packet[1:]
            else:
                offset = next(i + 1 for i, b in enumerate(packet[:5]) if b < 128)
                packet = zlib.decompressobj().decompress(packet[offset:], 8_388_608)
        return packet[0], packet[1:]

    def observe(self, kind, data):
        pass

    async def connect(self, port):
        self.reader, self.writer = await asyncio.open_connection("127.0.0.1", port)
        self.send(0, varint(779) + b"\x09localhost" + struct.pack(">HB", port, 2))
        self.send(0, varint(len(self.name)) + self.name.encode() + uuid.uuid4().bytes)
        kind, data = await self.read()
        compressed = kind == 3
        if compressed:
            kind, data = await self.read()
        assert kind == 2, (kind, data[:120])
        self.send(3)
        self.compression = compressed
        while True:
            kind, data = await self.read()
            assert kind != 2, data[:120]
            if kind == 3:
                self.send(3)
                break
            if kind in (4, 5, 15):
                self.send(7 if kind == 15 else kind, data)
        while True:
            kind, data = await self.read()
            if kind == 125 and self.name.startswith("TowerBot"):
                assert b"multiplayer.player.joined" not in data and b"multiplayer.player.left" not in data
            self.observe(kind, data)
            if kind == 74:  # Player position, small teleport ids in this short test.
                assert data[0] < 128
                self.positions.append(struct.unpack(">ddd", data[1:25]))
                self.send(0, data[:25] + data[49:57])
                if not self.loaded:
                    self.send(44)
                    self.loaded = True
            elif kind == 12:
                self.send(11, struct.pack(">f", 5))
            elif kind in (46, 63):
                self.send(28 if kind == 46 else 45, data)
            elif kind == 33:
                raise RuntimeError(data[:120])
            elif kind == 21 and len(data) > 6:
                self.loot += 1

    def place(self, face, sequence):
        x, _, z = map(math.floor, self.positions[-1])
        pos = ((x & 67108863) << 38) | ((z & 67108863) << 12) | 259
        self.send(66, struct.pack(">BQBfffBBB", 0, pos, face, float(face == 5),
                                 0.5, 0.5, 0, 0, sequence))


async def exercise(port, count, process, folder, log):
    clients = [Client(i + 1) for i in range(count)]
    # The listener caps simultaneous handshakes per IP. Connect in small waves
    # without relaxing any server limits.
    async def join(i, client):
        await asyncio.sleep(i // 5)
        await client.connect(port)

    tasks = [asyncio.create_task(join(i, c)) for i, c in enumerate(clients)]

    async def until(condition, timeout=40):
        for _ in range(timeout * 10):
            for task in tasks:
                if task.done():
                    task.result()
            if condition():
                return
            await asyncio.sleep(0.1)
        raise TimeoutError([c.positions for c in clients])

    def command(*lines):
        process.stdin.write(("\n".join(lines) + "\n").encode())
        process.stdin.flush()

    def at(y):
        return all(c.positions and c.positions[-1][1] == y for c in clients)

    try:
        for index, radius in enumerate((9, 11, 13), 1):
            await until(lambda: at(260))
            coords = {c.positions[-1] for c in clients}
            assert len(coords) == count
            assert all(abs(math.hypot(x-256*index-0.5, z-0.5) - max(radius, count*0.58)) < 0.72 for x, _, z in coords)
            print(f"{count} distinct spawns at Y 260, radius {radius}", flush=True)
            await until(lambda: all(c.loot for c in clients))
            x, _, z = map(math.floor, clients[0].positions[-1])
            if radius == 9:
                command("item replace entity TowerBot1 weapon.mainhand with minecraft:cobblestone 4")
                await asyncio.sleep(0.8)
                clients[0].place(5, 1)
                await asyncio.sleep(0.8)
                command(f"execute if block {x+1} 259 {z} minecraft:cobblestone run say bridge-ok",
                        "item replace entity TowerBot1 weapon.mainhand with minecraft:tnt")
                await asyncio.sleep(0.8)
                clients[0].place(4, 2)
                await asyncio.sleep(0.8)
                command("execute if entity @e[type=minecraft:tnt] run say tnt-ok")
                await until(lambda: "tnt-ok" in log() and "bridge-ok" in log(), 2)
            command("damage TowerBot2 60")
            await until(lambda: clients[1].positions[-1][1] == 268)
            command("execute if entity @a[name=TowerBot2,gamemode=spectator] run say spectator-ok")
            await until(lambda: "spectator-ok" in log())
            command(*(f"tp {c.name} 0 234 0" for c in clients[2:]))
            await until(lambda: at(212) and not (folder / "active").exists())
            # With the lobby outside view distance these chunks may already be unloaded.
            command(f"forceload add {x} {z} {x+1} {z}")
            await asyncio.sleep(1)
            command("stolby top", "tps", f"execute if block {x} 259 {z} minecraft:air run say clean-{radius}",
                    f"execute if block {x+1} 259 {z} minecraft:air run say bridge-clean-{radius}")
            await until(lambda: f"] clean-{radius}" in log() and f"] bridge-clean-{radius}" in log())
            command(f"forceload remove {x} {z} {x+1} {z}")
            assert "TowerBot1" in (folder / "wins.tsv").read_text()
            for client in clients:
                client.loot = 0
        assert (folder / "wins.tsv").read_text().strip().endswith("\t3")
        assert "Loaded 0 advancements" in log()
        assert "/ERROR]" not in log()
    finally:
        for task in tasks:
            task.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)
        for c in clients:
            if hasattr(c, "writer"):
                c.writer.close()


async def run(source, count, root):
    assert 3 <= count <= 50
    assert "eula=true" in (source / "eula.txt").read_text()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    for name in ("hybrid.exe", "hybrid.toml", "server.properties", "eula.txt"):
        shutil.copy2(source / name, root / name)
    def extended(path):
        # Nested Maven coordinates exceed MAX_PATH under a deep checkout.
        absolute = str(path.resolve())
        if os.name == "nt" and not absolute.startswith("\\\\"):
            return "\\\\?\\" + absolute
        return absolute

    shutil.copytree(extended(source / "plugins/openbukkit"), extended(root / "plugins/openbukkit"),
                    ignore=shutil.ignore_patterns("cache", "class-path.txt"))
    shutil.copytree(source / "stolby_sky/datapacks", root / "stolby_sky/datapacks")
    folder = root / "plugins/Stolby"
    folder.mkdir()
    shutil.copy2(source / "plugins/Stolby.jar", root / "plugins/Stolby.jar")
    cfg = (Path(__file__).resolve().parents[1] / "resources/config.yml").read_text(encoding="utf8")
    countdown = max(3, count // 5 + 4) if count > 5 else 3
    (folder / "config.yml").write_text(cfg.replace("countdown: 10", f"countdown: {countdown}")
                                     .replace("intermission: 5", "intermission: 2").replace("give-interval: 30", "give-interval: 5"), encoding="utf8")
    cache = root / "cache/vanilla"
    cache.mkdir(parents=True)
    for jar in (source / "cache/vanilla").glob("server-*.jar"):
        shutil.copy2(jar, cache)
    env = dict(os.environ, HYBRID_ONLINE_MODE="false", HYBRID_SERVER_IP="127.0.0.1",
               HYBRID_SERVER_PORT=str(port), HYBRID_NETWORK_COMPRESSION_THRESHOLD="-1")
    output = root / "smoke.log"
    def log():
        return output.read_text(encoding="utf8", errors="replace")

    with output.open("wb") as out:
        process = subprocess.Popen([str(root / "hybrid.exe")], cwd=root, env=env,
                                   stdin=subprocess.PIPE, stdout=out, stderr=out)
        try:
            for _ in range(180):
                if process.poll() is not None:
                    raise RuntimeError("Server exited")
                if "Stolby lobby ready" in log():
                    break
                await asyncio.sleep(1)
            else:
                raise TimeoutError("Lobby failed to load")
            await exercise(port, count, process, folder, log)
        except BaseException:
            print(log()[-3500:])
            raise
        finally:
            if process.poll() is None:
                process.stdin.write(b"stop\n")
                process.stdin.flush()
                process.wait(timeout=90)
        assert process.returncode == 0
        print("PASS: loot, building, primed TNT, spectator, reset, restart and three wins")


if __name__ == "__main__":
    # Use the system temp root. Generated vanilla data contains very long paths
    # that exceed MAX_PATH during cleanup under a deeply nested checkout.
    with tempfile.TemporaryDirectory() as tmp:
        asyncio.run(run(Path(sys.argv[1]).resolve(), int(sys.argv[2]), Path(tmp)))
