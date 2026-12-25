"""Turns raw/<version>/data.json into the committed catalogue:
rus-core/data/advancements/index.json and docs/ADVANCEMENTS.md."""
import json, os, datetime
RAW = os.environ.get("RUS_CATALOGUE_RAW", os.path.join(os.getcwd(), "advancements-raw"))
REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
rel = json.load(open(os.path.join(RAW, "releases.json")))

# 1.8.9-1.11.2 achievements live in code (AchievementList); parents from it
ACH_PARENT = {
 "openInventory": None, "mineWood": "openInventory", "buildWorkBench": "mineWood",
 "buildPickaxe": "buildWorkBench", "buildFurnace": "buildPickaxe", "acquireIron": "buildFurnace",
 "buildHoe": "buildWorkBench", "makeBread": "buildHoe", "bakeCake": "buildHoe",
 "buildBetterPickaxe": "buildPickaxe", "cookFish": "buildFurnace", "onARail": "acquireIron",
 "buildSword": "buildWorkBench", "killEnemy": "buildSword", "killCow": "buildSword",
 "flyPig": "killCow", "snipeSkeleton": "killEnemy", "diamonds": "acquireIron",
 "diamondsToYou": "diamonds", "portal": "diamonds", "ghast": "portal", "blazeRod": "portal",
 "potion": "blazeRod", "theEnd": "blazeRod", "theEnd2": "theEnd", "enchantments": "diamonds",
 "overkill": "enchantments", "bookcase": "enchantments", "breedCow": "killCow",
 "spawnWither": "theEnd2", "killWither": "spawnWither", "fullBeacon": "killWither",
 "exploreAllBiomes": "theEnd", "overpowered": "buildBetterPickaxe",
}
ACH_SPECIAL = {"overkill", "flyPig", "snipeSkeleton", "diamondsToYou", "ghast", "theEnd2",
               "spawnWither", "killWither", "fullBeacon", "exploreAllBiomes", "overpowered"}
SKIP = {"achievement.get", "achievement.taken", "achievement.requires", "achievement.unknown"}

def text(t, lang):
    if t is None: return None
    if isinstance(t, str): return t
    if isinstance(t, dict):
        if "translate" in t: return lang.get(t["translate"], t.get("fallback", t["translate"]))
        if "text" in t: return t["text"]
    if isinstance(t, list): return "".join(text(x, lang) or "" for x in t)
    return None

def key(t):
    return t.get("translate") if isinstance(t, dict) else None

entries, per_version = {}, {}
for vi, v in enumerate(rel):
    d = json.load(open(os.path.join(RAW, v, "data.json")))
    en, fa = d["en"], d["fa"]
    ids = []
    if d["advancements"]:
        system = "advancement"
        for path, a in sorted(d["advancements"].items()):
            disp = a.get("display")
            if not disp: continue  # no display: not an advancement a player sees
            aid = "minecraft:" + path
            crit = sorted((a.get("criteria") or {}).keys())
            req = a.get("requirements")
            nreq = len(req) if req else len(crit)
            parent = a.get("parent")
            e = {"kind": "advancement", "tab": path.split("/")[0], "parent": parent,
                 "frame": disp.get("frame", "task"), "hidden": bool(disp.get("hidden", False)),
                 "title_key": key(disp.get("title")), "desc_key": key(disp.get("description")),
                 "en": [text(disp.get("title"), en), text(disp.get("description"), en)],
                 "fa": [text(disp.get("title"), fa) if key(disp.get("title")) in fa else None,
                        text(disp.get("description"), fa) if key(disp.get("description")) in fa else None],
                 "criteria": crit, "requirements": nreq}
            ids.append(aid)
            entries.setdefault(aid, {"history": []})["history"].append((vi, e))
    else:
        system = "achievement"
        for k in sorted(en):
            if k in SKIP or k.endswith(".desc") or not k.startswith("achievement."): continue
            name = k.split(".", 1)[1]
            if name not in ACH_PARENT: continue
            p = ACH_PARENT[name]
            e = {"kind": "achievement", "tab": "achievements", "parent": ("achievement." + p) if p else None,
                 "frame": "challenge" if name in ACH_SPECIAL else "task", "hidden": False,
                 "title_key": k, "desc_key": k + ".desc", "en": [en.get(k), en.get(k + ".desc")],
                 "fa": [fa.get(k), fa.get(k + ".desc")], "criteria": [], "requirements": 1}
            ids.append(k)
            entries.setdefault(k, {"history": []})["history"].append((vi, e))
    folder = d["folder"] if "/" in d["folder"] else "data/minecraft/" + d["folder"]
    per_version[v] = (system, folder if system == "advancement" else None, ids)

# compact: each entry keeps its newest shape, the ranges of releases it is in,
# and the criteria lists of older shapes where they differ
out_entries = {}
for aid, info in sorted(entries.items()):
    hist = info["history"]
    latest = dict(hist[-1][1])
    ranges, start, prev = [], None, None
    for vi, _ in hist:
        if start is None: start = prev = vi
        elif vi == prev + 1: prev = vi
        else: ranges.append([rel[start], rel[prev]]); start = prev = vi
    ranges.append([rel[start], rel[prev]])
    latest["in"] = ranges
    crit_by = {}
    last = None
    for vi, e in hist:
        sig = (tuple(e["criteria"]), e["requirements"], e["parent"])
        if sig != last:
            crit_by[rel[vi]] = {"criteria": e["criteria"], "requirements": e["requirements"], "parent": e["parent"]}
            last = sig
    if len(crit_by) > 1: latest["changes"] = crit_by
    out_entries[aid] = latest

index = {"format": 1, "generated": datetime.date.today().isoformat(),
         "source": "client jars and asset indexes listed in piston-meta version_manifest_v2.json",
         "releases": [{"id": v, "system": per_version[v][0], "folder": per_version[v][1], "count": len(per_version[v][2])} for v in rel],
         "entries": out_entries}
os.makedirs(os.path.join(REPO, "rus-core/data/advancements"), exist_ok=True)
json.dump(index, open(os.path.join(REPO, "rus-core/data/advancements/index.json"), "w"), ensure_ascii=False, separators=(",", ":"), sort_keys=False)

# docs table
rows, prev = [], set()
summary = []
for v in rel:
    system, folder, ids = per_version[v]
    cur = set(ids)
    added = sorted(cur - prev) if prev else []
    removed = sorted(prev - cur)
    tabs = {}
    for i in ids: tabs[out_entries[i]["tab"]] = tabs.get(out_entries[i]["tab"], 0) + 1
    fa_n = sum(1 for i in ids if any(h[1]["fa"][0] for h in entries[i]["history"] if rel[h[0]] == v))
    summary.append({"version": v, "system": system, "count": len(ids), "added": len(added), "removed": len(removed), "fa_titles": fa_n, "tabs": tabs})
    short = lambda l: ", ".join(x.replace("minecraft:", "").replace("achievement.", "") for x in l)
    rows.append(f"| {v} | {system}{' (`'+folder+'/`)' if folder else ''} | {len(ids)} | {fa_n} | {short(added) if added else '—'} | {short(removed) if removed else '—'} |")
    prev = cur
json.dump(summary, open(os.path.join(RAW, "summary.json"), "w"), indent=1)
md = f"""# Vanilla advancements and achievements, 1.8.9 → {rel[-1]}

Generated by `scripts/advancements/build.py` on {index['generated']} from every
release in Mojang's `version_manifest_v2.json` from 1.8.9 on ({len(rel)} releases).
For each one the client jar was read (only `data/minecraft/advancement(s)/` and
the `en_us` lang file, by HTTP range requests) and `fa_ir` came from the
version's asset index. Recipe unlocks and advancements without a `display`
block (which the game never shows) are left out. 1.8.9–1.11.2 have no
advancement files: their achievements are listed from the `achievement.*` lang
keys, with the prerequisite tree of the game's `AchievementList`.

The data the launcher uses is `rus-core/data/advancements/index.json`.
"fa titles" counts entries whose title has a Persian translation in that
release; the rest fall back to English.

Advancement ids are shown without `minecraft:`; achievement ids without
`achievement.`. On the first row, "added" is empty: everything is new there.

| Release | System | Count | fa titles | Added | Removed |
| --- | --- | ---: | ---: | --- | --- |
""" + "\n".join(rows) + "\n"
open(os.path.join(REPO, "docs/ADVANCEMENTS.md"), "w").write(md)
print(json.dumps([(s["version"], s["count"], s["added"], s["removed"]) for s in summary]))
