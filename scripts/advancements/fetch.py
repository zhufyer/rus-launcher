"""Pulls vanilla advancement/achievement definitions and their en_us/fa_ir
strings for every release from 1.8.9 on, one version at a time, reading only
the needed zip entries with HTTP range requests (falls back to a full
download, deleted right after)."""
import io, json, os, re, sys, zipfile, urllib.request, hashlib

# raw downloads stay outside the repo; only build.py's output is committed
RAW = os.environ.get("RUS_CATALOGUE_RAW", os.path.join(os.getcwd(), "advancements-raw"))
UA = {"User-Agent": "zhufyer/rus-launcher catalogue"}

def get(url, rng=None):
    h = dict(UA)
    if rng: h["Range"] = rng
    with urllib.request.urlopen(urllib.request.Request(url, headers=h), timeout=60) as r:
        return r.status, r.headers, r.read()

class RangeFile(io.RawIOBase):
    def __init__(self, url):
        self.url = url; self.pos = 0
        st, hd, _ = get(url, "bytes=0-0")
        if st != 206: raise IOError("no range")
        self.size = int(hd["Content-Range"].split("/")[1])
        self.cache = {}
    def seekable(self): return True
    def readable(self): return True
    def tell(self): return self.pos
    def seek(self, off, whence=0):
        self.pos = off if whence == 0 else self.pos + off if whence == 1 else self.size + off
        return self.pos
    def readinto(self, b):
        n = min(len(b), self.size - self.pos)
        if n <= 0: return 0
        n = max(n, 0)
        want = max(n, 65536)
        end = min(self.size, self.pos + want) - 1
        _, _, data = get(self.url, f"bytes={self.pos}-{end}")
        data = data[:n]
        b[:len(data)] = data; self.pos += len(data)
        return len(data)

def releases():
    _, _, d = get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json")
    m = json.loads(d)
    rel = [v for v in m["versions"] if v["type"] == "release"]
    rel.reverse()  # oldest first
    i = [v["id"] for v in rel].index("1.8.9")
    return rel[i:]

def parse_lang(text):
    out = {}
    for line in text.splitlines():
        if "=" in line and not line.startswith("#"):
            k, v = line.split("=", 1); out[k.strip()] = v.strip()
    return out

def keep(lang):
    return {k: v for k, v in lang.items() if k.startswith(("advancements.", "achievement."))}

def one(v):
    out = os.path.join(RAW, v["id"])
    if os.path.exists(os.path.join(out, "done")): return "cached"
    os.makedirs(out, exist_ok=True)
    _, _, d = get(v["url"]); vj = json.loads(d)
    client = vj["downloads"]["client"]["url"]
    try:
        zf = zipfile.ZipFile(io.BufferedReader(RangeFile(client), 1 << 16))
        tmp = None
    except Exception:
        tmp = os.path.join(out, "client.jar")
        _, _, b = get(client); open(tmp, "wb").write(b)
        zf = zipfile.ZipFile(tmp)
    names = zf.namelist()
    adv = {}
    for n in names:
        m = re.match(r"(?:data|assets)/minecraft/advancements?/(.+)\.json$", n)
        if m and not m.group(1).startswith("recipes/"):
            adv[m.group(1)] = json.loads(zf.read(n).decode("utf-8"))
    en = {}
    for n in ("assets/minecraft/lang/en_us.json",):
        if n in names: en = json.loads(zf.read(n).decode("utf-8"))
    if not en:
        for n in ("assets/minecraft/lang/en_US.lang", "assets/minecraft/lang/en_us.lang"):
            if n in names: en = parse_lang(zf.read(n).decode("utf-8"))
    # achievements pre-1.12 are code; their lang keys list them
    zf.close()
    if tmp: os.remove(tmp)
    fa = {}
    _, _, d = get(vj["assetIndex"]["url"]); idx = json.loads(d)["objects"]
    for k, o in idx.items():
        if re.fullmatch(r"minecraft/lang/fa_ir\.(json|lang)", k.lower()):
            h = o["hash"]; _, _, b = get(f"https://resources.download.minecraft.net/{h[:2]}/{h}")
            t = b.decode("utf-8-sig")
            fa = json.loads(t) if k.endswith(".json") else parse_lang(t)
    json.dump({"id": v["id"], "releaseTime": vj.get("releaseTime"), "advancements": adv,
               "en": keep(en), "fa": keep(fa), "folder": "data/minecraft/advancement" if any(n.startswith("data/minecraft/advancement/") for n in names) else ("assets/minecraft/advancements" if any(n.startswith("assets/minecraft/advancements/") for n in names) else "data/minecraft/advancements")},
              open(os.path.join(out, "data.json"), "w"), ensure_ascii=False)
    open(os.path.join(out, "done"), "w").write("1")
    return f"{len(adv)} adv, {len(keep(en))} en, {len(keep(fa))} fa"

if __name__ == "__main__":
    rel = releases()
    os.makedirs(RAW, exist_ok=True)
    json.dump([v["id"] for v in rel], open(os.path.join(RAW, "releases.json"), "w"))
    print(len(rel), "releases", rel[0]["id"], "->", rel[-1]["id"], flush=True)
    for v in rel:
        try: print(v["id"], one(v), flush=True)
        except Exception as e: print(v["id"], "ERROR", e, flush=True)
