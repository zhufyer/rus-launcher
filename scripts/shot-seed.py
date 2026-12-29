#!/usr/bin/env python3
"""Seeds a throwaway data dir for the docs screenshots (RUS_SHOT mode).

    python3 scripts/shot-seed.py /tmp/hx
    HOME=/tmp/hx XDG_DATA_HOME=/tmp/hx/.local/share RUS_SHOT=... ./rus-launcher

Four instances, three accounts, a skin and a cape from the Rus pack.
Nothing here is real player data.
"""
import io
import json
import os
import shutil
import sys
import time
import zipfile
import hashlib
import uuid as uuidlib

home = sys.argv[1] if len(sys.argv) > 1 else "/tmp/hx"
repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
data = os.path.join(home, ".local/share/rus-launcher")
shutil.rmtree(home, ignore_errors=True)
os.makedirs(data)

pack = zipfile.ZipFile(os.path.join(repo, "rus-core/assets/cosmetics/RusLauncher-Cosmetics.zip"))
art = os.path.join(home, "art")
os.makedirs(art)
names = pack.namelist()
skin = next(n for n in names if n.startswith("assets/rus/textures/skins/"))
cape = sorted(n for n in names if n.startswith("assets/rus/textures/capes/"))[-1]
open(os.path.join(art, "skin.png"), "wb").write(pack.read(skin))
open(os.path.join(art, "cape.png"), "wb").write(pack.read(cape))

now = int(time.time())
H = 3600


def offline(name):
    h = bytearray(hashlib.md5(("OfflinePlayer:" + name).encode()).digest())
    h[6] = (h[6] & 0x0F) | 0x30
    h[8] = (h[8] & 0x3F) | 0x80
    return str(uuidlib.UUID(bytes=bytes(h)))


D = 86400


def instance(i, name, version, loader, played, mods=()):
    d = name.lower().replace(" ", "-")
    path = os.path.join(data, "instances", d)
    os.makedirs(os.path.join(path, "mods"), exist_ok=True)
    for mod in mods:
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w") as z:
            z.writestr(
                "fabric.mod.json",
                json.dumps({"schemaVersion": 1, "id": mod.lower().replace(" ", ""), "name": mod, "version": "1.0.0"}),
            )
        open(os.path.join(path, "mods", mod.replace(" ", "") + ".jar"), "wb").write(buf.getvalue())
    return {
        "id": i,
        "name": name,
        "dir": d,
        "game_version": version,
        "loader": loader,
        "created": now - 40 * D + i * D,
        "last_played": now - played if played else None,
        "play_secs": 3600 * (12 - i),
        "installed_profile": f"{version}-{loader}" if i == 1 else None,
    }


state = {
    "format": 2,
    "instances": [
        instance(1, "Survival", "26.4.1", "fabric", 2 * H, ["Sodium", "Lithium", "Iris Shaders", "Mod Menu"]),
        instance(2, "Creative", "1.21.11", "vanilla", D + 3 * H),
        instance(3, "Tech Pack", "1.21", "neoforge", 5 * D),
        instance(4, "Legacy", "1.14.4", "forge", 21 * D),
    ],
    "selected": 1,
    "pins": [1, 2],
    "next_id": 5,
    "settings": {
        "skin": {
            "source": "local",
            "local_path": os.path.join(art, "skin.png"),
            "model": "classic",
            "account": "Player",
            "cape_path": os.path.join(art, "cape.png"),
        },
        "horizon_intro_seen": True,
        "check_updates": False,
    },
    "accounts": {
        "list": [
            {"id": "offline-player", "kind": "offline", "name": "Player",
             "uuid": offline("Player"), "added": now - 30 * D, "last_used": now - 2 * H},
            {"id": "ely-steve", "kind": "elyby", "name": "Steve", "login": "steve@example.com",
             "uuid": "3f1c2a7e9b4d4c11a2b3c4d5e6f70812", "added": now - 9 * D, "last_used": now - 3 * D},
            {"id": "tl-notch", "kind": "tlauncher", "name": "Notch",
             "uuid": offline("Notch"), "added": now - 4 * D},
        ],
        "active": "offline-player",
        "client_token": "screenshot",
    },
}
json.dump(state, open(os.path.join(data, "state.json"), "w"), indent=1)
print(data)
