"""Two local practice targets. No commands, privileged access or external connections."""
import asyncio
import math
import struct
from pathlib import Path
from smoke import Client


def number(data):
    value = 0
    for j, b in enumerate(data[:5]):
        value |= (b & 127) << (7 * j)
        if b < 128:
            return value, data[j + 1:]
    raise ValueError("Bad VarInt")


def motion(data):
    if not data[0]:
        return (0, 0, 0)
    bits = int.from_bytes(data[:2], "little") | (int.from_bytes(data[2:6], "big") << 16)
    scale = bits & 3
    if bits & 4:
        scale |= number(data[6:])[0] << 2
    return tuple((min((bits >> shift) & 32767, 32766) / 16383 - 1) * scale
                 for shift in (3, 18, 33))


class Target(Client):
    def __init__(self, name):
        super().__init__(0)
        self.name = name
        self.entity = None
        self.active = False

    def observe(self, kind, data):
        if kind == 51:
            self.entity = struct.unpack(">i", data[:4])[0]
        elif kind == 74:
            _, body = number(data)
            self.x, self.y, self.z = struct.unpack(">ddd", body[:24])
            self.active = self.y == 260
            self.vx = self.vy = self.vz = 0
            self.support = {(math.floor(self.x), math.floor(self.z))}
            print(self.name, "at", self.x, self.y, self.z, flush=True)
        elif self.active and kind in (2, 104):
            entity, body = number(data)
            if entity == self.entity:
                x, y, z = motion(body)
                if kind == 104:
                    self.vx, self.vy, self.vz = x, y, z
                else:
                    self.vx += x
                    self.vy += y
                    self.vz += z
        elif self.active and kind == 9:
            block = int.from_bytes(data[:8], "big", signed=True)
            if block & 4095 == 259:
                z = (block >> 12) & 67108863
                pos = block >> 38, z - 67108864 if z >= 33554432 else z
                if number(data[8:])[0]:
                    self.support.add(pos)
                else:
                    self.support.discard(pos)

    async def physics(self):
        while True:
            await asyncio.sleep(0.05)
            if not self.active:
                continue
            self.x += self.vx
            self.z += self.vz
            ground = any((math.floor(self.x + dx), math.floor(self.z + dz)) in self.support
                         for dx in (-0.29, 0.29) for dz in (-0.29, 0.29))
            next_y = self.y + self.vy
            landed = ground and self.y >= 260 >= next_y
            if landed and self.y == 260 and self.vx == self.vz == 0:
                continue
            self.y = 260 if landed else next_y
            self.vy = 0 if landed else (self.vy - 0.08) * 0.98
            self.vx *= 0.55 if landed else 0.91
            self.vz *= 0.55 if landed else 0.91
            if abs(self.vx) + abs(self.vz) < 0.001:
                self.vx = self.vz = 0
            self.send(30, struct.pack(">dddB", self.x, self.y, self.z, landed))
            self.send(13)  # client_tick_end
            if self.y < 238:
                self.active = False


async def main():
    players = [Target("QuartzBot"), Target("ReefBot")]
    stop = Path(__file__).with_name("stop.flag")
    stop.unlink(missing_ok=True)
    tasks = [asyncio.create_task(job) for p in players for job in (p.connect(25565), p.physics())]
    try:
        while not stop.exists():
            await asyncio.sleep(0.5)
            for task in tasks:
                if task.done():
                    task.result()
    finally:
        for task in tasks:
            task.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)
        for p in players:
            if hasattr(p, "writer"):
                p.writer.close()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        pass
