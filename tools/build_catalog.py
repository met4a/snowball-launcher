"""Rebuilds the catalogue that ships inside the launcher (packages/oneclient_net/catalog).

It holds the Minecraft versions Snowball Client supports, their artwork, the Snowball mod and the
performance packs. Mod files are listed by Modrinth link and checksum, never copied; only Snowball's
own mod is included.

    python tools/build_catalog.py --client <folder with the snowball-client jars> --scenes <folder with sunset.jpg and village.png>

Run it again whenever the Snowball mod or a performance mod gets a new release. Needs Pillow.
"""
import argparse, hashlib, io, json, re, urllib.parse, urllib.request, zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "packages" / "oneclient_net" / "catalog"
HOST = "https://catalog.snowballclient.internal"
API = "https://api.modrinth.com/v2"
FABRIC_LOADER = "0.20.1"

# minecraft version, loader, art, Java the Snowball mod needs when it is newer than Minecraft's own
VERSIONS = [
    ("26.2", "fabric", "Sunset.jpg", None),
    ("1.21.11", "fabric", "Moonrise.jpg", None),
    ("1.8.9", "legacy-fabric", "Village.jpg", 21),
]
DESCRIPTIONS = {
    26: ("Chaos Cubed", "The newest Minecraft that Snowball Client supports, with every Snowball feature and the full set of FPS mods."),
    21: ("Mounts of Mayhem", "Minecraft 1.21.11, the last of the 1.21 updates, with every Snowball feature and the full set of FPS mods."),
    8: ("Classic PvP", "Minecraft 1.8.9, still the home of classic PvP, with Snowball's HUD, menus and FPS boost."),
}
API_MOD = {"fabric": "fabric-api", "legacy-fabric": "legacy-fabric-api"}

# slug, on by default. The first four are what Snowball's FPS Boost profile has always used.
PERFORMANCE = [
    ("sodium", True), ("lithium", True), ("ferrite-core", True), ("immediatelyfast", True),
    ("sodium-extra", False), ("scalablelux", False), ("krypton", False),
    ("badoptimizations", False), ("dynamic-fps", False),
]
SHADERS = [("iris", True), ("sodium", True)]
# With Iris in, 26.2 has to use OpenGL and Snowball cannot draw mobs on the graphics card: players choose it there
SHADERS_ON_REQUEST = {"26.2"}

# Iris is built against one Sodium, and Sodium Extra needs an exact one. On 26.2 the newest of each do
# not line up, so all three stay on the set that is known to work together
PINS = {
    ("26.2", "sodium"): "mc26.2-0.9.2-fabric",
    ("26.2", "sodium-extra"): "mc26.2-0.9.5+fabric",
}


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "minecraft-launcher-catalog"})
    with urllib.request.urlopen(request, timeout=40) as response:
        return response.read()


def versions_of(slug, minecraft, loader):
    query = urllib.parse.urlencode({"loaders": json.dumps([loader]), "game_versions": json.dumps([minecraft])})
    return json.loads(fetch(f"{API}/project/{slug}/version?{query}"))


def choose(found, minecraft, slug):
    pin = PINS.get((minecraft, slug))
    if not pin:
        return newest(found)
    matches = [v for v in found if v["version_number"] == pin]
    assert matches, f"{slug} {pin} is gone from Modrinth, choose another for {minecraft}: {[v['version_number'] for v in found]}"
    return matches[0]


def newest(found):
    releases = [v for v in found if v["version_type"] == "release"]
    return (releases or found or [None])[0]


def entry(version, enabled, hidden=False):
    file = next((f for f in version["files"] if f["primary"]), version["files"][0])
    return {
        "path": f"mods/{file['filename']}",
        "hashes": {"sha1": file["hashes"]["sha1"], "sha512": file["hashes"]["sha512"]},
        "env": {"client": "required", "server": "unsupported"},
        "id": version["project_id"], "enabled": enabled, "hidden": hidden,
        "type": "normal" if enabled else "advanced",
        "downloads": [file["url"]], "fileSize": file["size"],
    }


def pack(name, category, minecraft, java, files, enabled=True):
    index = {
        "formatVersion": 1, "game": "minecraft", "versionId": "1.0.0",
        "name": f"Snowball {minecraft} [{name}]", "enabled": enabled,
        "id": f"{category.lower()}-{minecraft}", "category": category,
        "dependencies": {"minecraft": minecraft, "fabric-loader": FABRIC_LOADER},
        "files": files,
    }
    if java:
        index["javaVersionOverride"] = java
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w", zipfile.ZIP_DEFLATED) as archive:
        # A fixed date keeps the checksum the same until the contents change
        archive.writestr(zipfile.ZipInfo("modrinth.index.json", (2026, 1, 1, 0, 0, 0)), json.dumps(index, indent=1))
    return data.getvalue()


def write(path, data):
    target = OUT / path
    target.parent.mkdir(parents=True, exist_ok=True)
    if isinstance(data, (dict, list)):
        data = (json.dumps(data, indent=2, ensure_ascii=False) + "\n").encode()
    target.write_bytes(data)
    return hashlib.sha1(data).hexdigest()


def artwork(scenes):
    from PIL import Image, ImageEnhance, ImageOps
    sunset = Image.open(scenes / "sunset.jpg").convert("RGB")
    village = Image.open(scenes / "village.png").convert("RGB")
    # The same bay after dark: blue-graded, so the low sun reads as a rising moon
    grey = ImageOps.grayscale(sunset)
    moon = ImageOps.colorize(grey, (4, 8, 22), (232, 242, 255), mid=(48, 82, 138), midpoint=138)
    warm = ImageEnhance.Color(Image.blend(village, Image.new("RGB", village.size, (255, 176, 96)), 0.16)).enhance(0.92)
    for name, image in (("Sunset.jpg", sunset), ("Moonrise.jpg", moon), ("Village.jpg", warm)):
        data = io.BytesIO()
        image.resize((1920, 1080)).save(data, "JPEG", quality=86, optimize=True, progressive=True)
        write(f"oneclient/versions/art/{name}", data.getvalue())


def main():
    args = argparse.ArgumentParser()
    args.add_argument("--client", type=Path, required=True)
    args.add_argument("--scenes", type=Path, required=True)
    args = args.parse_args()

    slugs = {slug for slug, _ in PERFORMANCE + SHADERS}
    jobs = [(slug, mc, loader) for mc, loader, _, _ in VERSIONS for slug in slugs | {API_MOD[loader]}]
    with ThreadPoolExecutor(8) as pool:
        found = dict(zip(jobs, pool.map(lambda job: versions_of(*job), jobs)))

    catalog = {}
    for minecraft, loader, _, java in VERSIONS:
        api = newest(found[(API_MOD[loader], minecraft, loader)])
        assert api, f"no Fabric API for {minecraft}"
        hidden_api = entry(api, True, hidden=True)

        jars = [j for j in args.client.glob("*.jar") if j.stem.endswith(f"+{minecraft}")]
        assert len(jars) == 1, f"expected one Snowball jar for {minecraft}, found {jars}"
        jar = jars[0].read_bytes()
        with zipfile.ZipFile(io.BytesIO(jar)) as archive:
            mod = json.loads(archive.read("fabric.mod.json"))
        assert mod["id"] == "snowballclient", jars[0]
        served = f"/snowball/mods/snowball-client-{minecraft}.jar"
        write(served.lstrip("/"), jar)
        snowball = {
            "path": f"mods/{jars[0].name}",
            "hashes": {"sha1": hashlib.sha1(jar).hexdigest(), "sha512": hashlib.sha512(jar).hexdigest()},
            "env": {"client": "required", "server": "unsupported"},
            "id": "snowball-client", "enabled": True, "hidden": False, "type": "normal",
            "downloads": [HOST + served], "fileSize": len(jar),
            "overrides": {
                "name": "Snowball Client", "authors": ["Snowball"],
                "description": f"Version {mod['version']}. The Snowball wheel, HUD, cosmetics and FPS boost. Press Right Shift in game.",
                "icon": HOST + "/snowball/icon.png",
            },
        }

        def group(wanted):
            files = []
            chosen = {slug: choose(found[(slug, minecraft, loader)], minecraft, slug) for slug, _ in wanted}
            chosen = {slug: version for slug, version in chosen.items() if version}
            have = {v["project_id"] for v in chosen.values()} | {api["project_id"]}
            for slug, enabled in wanted:
                version = chosen.get(slug)
                if not version:
                    print(f"  {minecraft}: {slug} has no release, left out")
                    continue
                missing = [d["project_id"] for d in version["dependencies"] if d["dependency_type"] == "required" and d["project_id"] not in have]
                if missing:
                    print(f"  {minecraft}: {slug} needs {missing}, left out")
                    continue
                print(f"  {minecraft}: {slug} {version['version_number']}{'' if enabled else ' (off by default)'}")
                files.append(entry(version, enabled))
            return files

        packs = [("snowball", pack("Snowball", "Snowball", minecraft, java, [snowball, hidden_api]))]
        fast = group(PERFORMANCE)
        if fast:
            packs.append(("performance", pack("Performance", "Performance", minecraft, java, fast + [hidden_api])))
        shaders = group(SHADERS)
        if any("iris" in f["path"] for f in shaders):
            packs.append(("shaders", pack("Shaders", "Shaders", minecraft, java, shaders + [hidden_api], enabled=minecraft not in SHADERS_ON_REQUEST)))
        rows = []
        for key, data in packs:
            path = f"oneclient/bundles/stable/{key}-{minecraft}.mrpack"
            rows.append({"path": "/" + path, "sha1": write(path, data)})
        catalog[minecraft] = {loader: rows}

    write("oneclient/bundles/stable/metadata.json", {"versions": catalog, "modrinthVersions": {}})
    write("oneclient/bundles/nightly/metadata.json", {"versions": catalog, "modrinthVersions": {}})

    clusters = []
    for minecraft, loader, art, _ in VERSIONS:
        parts = [int(p) for p in minecraft.split(".")]
        major, rest = (parts[1], parts[2:]) if parts[0] == 1 else (parts[0], parts[1:])
        name, about = DESCRIPTIONS[major]
        entry_row = {"minor_version": rest[0], "loader": loader, "long_description": about, "tags": [name]}
        if len(rest) > 1:
            entry_row["patch_version"] = rest[1]
        clusters.append({
            "major_version": major, "name": name, "art": f"/oneclient/versions/art/{art}",
            "long_description": about, "tags": [name], "entries": [entry_row],
        })
    write("oneclient/versions/metadata.json", {"clusters": clusters, "migrations": []})
    write("oneclient/versions/arts.json", {
        "1.8": "/oneclient/versions/art/Village.jpg", "1.21": "/oneclient/versions/art/Moonrise.jpg",
        "26.2": "/oneclient/versions/art/Sunset.jpg",
    })
    legal = ROOT / "tools" / "legal"
    write("oneclient/tos.json", {
        "version": 1, "privacy_version": 1, "updated_at": "2026-10-27",
        "terms": (legal / "terms.md").read_text("utf-8"), "privacy": (legal / "privacy.md").read_text("utf-8"),
        "terms_url": "https://snowball.krakensmp.xyz/terms.html", "privacy_url": "https://snowball.krakensmp.xyz/privacy.html",
    })
    write("oneclient/bad-mods.json", {"bad-mods": []})
    write("oneclient/bad-modpacks.json", {"bad-modpacks": []})
    write("oneclient/improvements.json", {"improvements": []})
    write("oneclient/bundles/disable-warnings.json", {"mods": {
        "AANobbMI": {"message": "/oneclient/bundles/disable-warnings/sodium.md"},
    }})
    write("oneclient/bundles/disable-warnings/sodium.md", b"Sodium gives you most of the FPS boost. Without it the game can run at half the speed, and shaders stop working.\n")
    write("snowball/icon.png", (ROOT / "packages" / "oneclient_app" / "assets" / "logo-mark.png").read_bytes())
    artwork(args.scenes)


if __name__ == "__main__":
    main()
