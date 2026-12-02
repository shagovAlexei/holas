"""uv.lock -> flatpak/pypi-sources.json: one PyPI wheel per arch (cp313, abi3 or pure), sdist if none.

Run after changing dependencies:
    uv export --no-dev --no-hashes --no-emit-project --format requirements-txt | python3 flatpak/pypi_sources.py > flatpak/pypi-sources.json
"""

import json
import sys
import urllib.request

ARCHES = ("x86_64", "aarch64")
SKIP = {"colorama", "httpx2-jsfetch"}  # win32 / emscripten only


def fits(filename: str, arch: str) -> bool:
    if not filename.endswith(".whl"):
        return False
    _, _, py, abi, plat = filename[:-4].rsplit("-", 4)
    if abi not in ("none", "abi3", "cp313"):
        return False
    if not any(t in ("py3", "cp313") or (abi == "abi3" and t.startswith("cp3")) for t in py.split(".")):
        return False
    return plat == "any" or any(p.startswith("manylinux") and p.endswith(arch) for p in plat.split("."))


def source(f: dict, arch: str | None = None) -> dict:
    s = {"type": "file", "url": f["url"], "sha256": f["digests"]["sha256"]}
    if arch:
        s["only-arches"] = [arch]
    return s


out = []
for line in sys.stdin:
    req = line.split(";")[0].strip()
    if "==" not in req or req.startswith("#"):
        continue
    name, ver = req.split("==")
    if name in SKIP:
        continue
    files = json.load(urllib.request.urlopen(f"https://pypi.org/pypi/{name}/{ver}/json"))["urls"]
    picks = {a: next((f for f in files if fits(f["filename"], a)), None) for a in ARCHES}
    if None in picks.values():  # no wheel: built from source (evdev)
        out.append(source(next(f for f in files if f["packagetype"] == "sdist")))
    elif picks["x86_64"] is picks["aarch64"]:
        out.append(source(picks["x86_64"]))
    else:
        out += [source(f, a) for a, f in picks.items()]
json.dump(out, sys.stdout, indent=2)
print()
