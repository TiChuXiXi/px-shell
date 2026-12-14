"""Collect dependency notices from the exact crates used in the Windows build."""
import json
from pathlib import Path
import subprocess

meta = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--format-version", "1", "--offline",
    "--filter-platform", "x86_64-pc-windows-msvc"
]))
licenses = {}
toc = []
for dep in meta["packages"]:
    if not dep["source"]:
        continue
    root = Path(dep["manifest_path"]).parent
    ident = dep["name"] + " " + dep["version"]
    files = [p for p in root.iterdir() if p.is_file() and
             p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"))]
    if dep["license_file"]:
        files.append(Path(dep["license_file"]))
    ref = []
    for file in sorted(set(files)):
        if not file.is_file():
            continue
        body = file.read_text("utf-8", errors="replace").strip()
        if not body:
            continue
        number = licenses.setdefault(body, len(licenses) + 1)
        ref.append(str(number))
    src = "https://crates.io/crates/{}/{}".format(dep["name"], dep["version"])
    toc.append(f"{ident} | {dep['license']} | {', '.join(ref) or 'see source'} | {src}")
dest = Path("dist/THIRD-PARTY-NOTICES.txt")
dest.parent.mkdir(exist_ok=True)
with dest.open("w", encoding="utf-8") as out:
    out.write("PX Shell / Windows x64\nDependency | SPDX expression | attached texts | published source\n\n")
    out.write("\n".join(toc))
    for body, number in licenses.items():
        out.write(f"\n\n------------ {number} ------------\n\n{body}\n")
print(len(toc), "dependencies in Cargo's Windows graph")
