"""Downloads the plugin jars of the Windows plugin check into the folder given as argument and
checks each against its pinned SHA-256."""
import hashlib
import pathlib
import sys
import urllib.request

JARS = {
    "worldedit-bukkit-7.4.6.jar": (
        "https://hangarcdn.papermc.io/plugins/EngineHub/WorldEdit/versions/7.4.6/PAPER/worldedit-bukkit-7.4.6.jar",
        "e0ce67d870ad1fef8a40dd9d7926360caf3bb44722438545d6b20b55f82a0c91",
    ),
    "SkinsRestorer.jar": (
        "https://hangarcdn.papermc.io/plugins/SRTeam/SkinsRestorer/versions/15.12.7/PAPER/SkinsRestorer.jar",
        "5f28100e4b684434f90790211487868ca715ec80df2702d33a3d11829becac28",
    ),
    "ProtocolLib.jar": (
        "https://github.com/dmulloy2/ProtocolLib/releases/download/5.4.0/ProtocolLib.jar",
        "ee2e7ab9b5386f2d103081c4d108e61b1035df2ca692b53d6e2409fb1f5caccf",
    ),
    "floodgate-spigot.jar": (
        "https://download.geysermc.org/v2/projects/floodgate/versions/2.2.5/builds/141/downloads/spigot",
        "21570aff9ce17d6983928e8552777760e1ede5050026b04c686b0ae112e6fd7e",
    ),
}

folder = pathlib.Path(sys.argv[1])
folder.mkdir(parents=True, exist_ok=True)
for name, (url, sha) in JARS.items():
    request = urllib.request.Request(url, headers={"User-Agent": "hybrid-ci"})
    data = urllib.request.urlopen(request, timeout=120).read()
    got = hashlib.sha256(data).hexdigest()
    if got != sha:
        sys.exit(f"{name}: sha256 {got}, expected {sha}")
    (folder / name).write_bytes(data)
    print(name, len(data))
