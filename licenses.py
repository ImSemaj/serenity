"""Writes the licenses of every Rust library inside Serenity to a file: python licenses.py <file>"""
import collections, json, pathlib, subprocess, sys

root = pathlib.Path(__file__).parent
cargo = lambda *args: subprocess.run(["cargo", *args], cwd=root, check=True, stdout=subprocess.PIPE, encoding="utf-8").stdout
system = next(line.split()[1] for line in cargo("version", "--verbose").splitlines() if line.startswith("host:"))
data = json.loads(cargo("metadata", "--format-version", "1", "--locked", "--filter-platform", system))
packages = {package["id"]: package for package in data["packages"]}
needs = {node["id"]: [each["pkg"] for each in node["deps"] if any(kind["kind"] is None for kind in each["dep_kinds"])] for node in data["resolve"]["nodes"]}

# Only what ends up in the program, and not what's used to build or test it.
inside, look = set(), list(data["workspace_members"])
while look:
    package = look.pop()
    if package not in inside:
        inside.add(package)
        look += needs[package]

texts = collections.defaultdict(list)
for package in (packages[each] for each in sorted(inside - set(data["workspace_members"]))):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = sorted(file for file in folder.iterdir() if file.is_file() and file.name.lower().startswith(("license", "licence", "copying", "copyright", "notice", "unlicense")))
    if not files:
        sys.exit(f"{package['name']} comes without a license file. It says: {package['license']}")
    for file in files:
        texts[file.read_text("utf-8", "replace").replace("\r\n", "\n").strip()].append(f"{package['name']} {package['version']} ({package['license']})")

line = "\n\n" + "-" * 80 + "\n\n"
parts = ["These Rust libraries are part of Serenity. Where one offers a choice of licenses, any of them will do."]
parts += ["\n".join(sorted(set(names))) + "\n\n" + text for text, names in sorted(texts.items(), key=lambda each: sorted(each[1]))]
pathlib.Path(sys.argv[1]).write_text(line.join(parts) + "\n", "utf-8")
print(f"{len(inside) - len(data['workspace_members'])} libraries, {len(texts)} different texts.")
