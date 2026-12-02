"""Freeze build inputs and collect the notices of the linked Rust packages."""

import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import tarfile
import tomllib


ROOT = Path(__file__).resolve().parents[3]
RUNE = ROOT / "apps/rune"
ENGINE = RUNE / "workbench/vendor/solidcraft"
MANIFESTS = (RUNE / "Cargo.toml", RUNE / "automation/Cargo.toml")
BRAND = ROOT / "apps/web/public/brand/app-icon.png"
RECIPE = RUNE / "recipes/browser"
BUN_REVISION = "c6da4a4d3010e5553438c60f6bd76d981976867c"
WEBKIT_REVISION = "0c06faadf65bf8e8c8ad3a5a8aca83e1e9ed653f"
QUICKJS_REVISION = "235f6da2fd4f7354fa4765fde4aea880d2a4aef5"
SOURCE_INVENTORY = "SOURCE-INVENTORY.json"
ENGINE_REVISION_FILE = "apps/rune/workbench/engine-revision.txt"
WEB_WORKFLOW = ".github/workflows/rune-web-package.yml"
SOURCE_PATHS = (
    "LICENSE",
    "apps/rune",
    "apps/desktop/packaging",
    BRAND.relative_to(ROOT).as_posix(),
    "packages/formats/src/f3d/NOTICE.md",
    "packages/domain/src/lightweighting-materials.json",
    "packages/domain/src/part-appearance-presets.json",
    "packages/formats/tests/fixtures/f3d",
    "packages/ui/src/icons/svg",
    ".github/workflows/rune-native-package.yml",
    WEB_WORKFLOW,
)


def command(*args, cwd=ROOT, capture=False, **options):
    try:
        return subprocess.run(
            list(map(os.fspath, args)), cwd=cwd, check=True, capture_output=capture, **options
        )
    except subprocess.CalledProcessError as error:
        if error.stderr:
            raise ValueError(f"{args[0]} exited with code {error.returncode}\n{error.stderr.decode(errors='replace')}") from error
        raise


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def included_source(path, web):
    return (
        not path.is_relative_to("apps/rune/workbench/vendor")
        and not path.is_relative_to("apps/rune/target")
        and (web or (
            not path.is_relative_to("apps/rune/web")
            and path.as_posix() not in ("apps/rune/build-web.sh", "apps/rune/packaging/web.py", WEB_WORKFLOW)
        ))
    )


def require_checkout_root(root):
    checkout = command("git", "rev-parse", "--show-toplevel", cwd=root, capture=True).stdout
    if Path(os.fsdecode(checkout.rstrip(b"\r\n"))).resolve() != root:
        raise ValueError(f"Expected a Git checkout root or an extracted {SOURCE_INVENTORY} at {root}")


def archive_origin(root):
    manifest = root / SOURCE_INVENTORY
    if not manifest.exists() and not manifest.is_symlink():
        return None
    if manifest.is_symlink() or not manifest.is_file():
        raise ValueError(f"Expected a regular {SOURCE_INVENTORY} file")
    origin = json.loads(manifest.read_text(encoding="utf-8"))
    if (not isinstance(origin, dict)
            or not isinstance(origin.get("files"), dict)
            or ENGINE_REVISION_FILE not in origin["files"]):
        raise ValueError(f"Invalid source provenance in {SOURCE_INVENTORY}")
    for key in ("base_commit", "solidcraft_revision"):
        commit = origin.get(key)
        if not isinstance(commit, str) or not re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", commit):
            raise ValueError(f"Invalid {key} in {SOURCE_INVENTORY}")
    for relative, expected in origin["files"].items():
        path = PurePosixPath(relative)
        if (path.is_absolute() or path.as_posix() != relative or ".." in path.parts
                or "\\" in relative or ":" in relative or "\0" in relative
                or not any(path.is_relative_to(prefix) for prefix in SOURCE_PATHS)
                or not included_source(path, web=True)):
            raise ValueError(f"Invalid source inventory path: {relative!r}")
        if not isinstance(expected, str) or not re.fullmatch(r"[0-9a-f]{64}", expected):
            raise ValueError(f"Invalid source inventory digest: {relative}")
        file = root / path
        if file.resolve() != file or not file.is_file() or digest(file) != expected:
            raise ValueError(f"Extracted source differs from its inventory: {relative}")
    if (root / ENGINE_REVISION_FILE).read_text(encoding="utf-8").strip() != origin["solidcraft_revision"]:
        raise ValueError(f"SolidCraft revision differs from {SOURCE_INVENTORY}")
    return origin


def archive_files(origin, web):
    return {path: expected for path, expected in origin["files"].items()
            if included_source(PurePosixPath(path), web)}


def inventory(root=ROOT, web=False):
    root = root.resolve()
    origin = archive_origin(root)
    if origin is not None:
        return archive_files(origin, web)
    require_checkout_root(root)
    current = command(
        "git", "ls-files", "--cached", "--others", "--exclude-standard", "-z", "--",
        *SOURCE_PATHS, cwd=root, capture=True,
    ).stdout.split(b"\0")
    paths = sorted({Path(os.fsdecode(path)) for path in current if path})
    return {
        path.as_posix(): digest(root / path)
        for path in paths
        if (root / path).is_file()
        and not (root / path).is_symlink()
        and included_source(path, web)
    }


def metadata(cargo, target):
    packages = {}
    manifests = MANIFESTS[:1] if target.startswith("wasm32-") else MANIFESTS
    for manifest in manifests:
        result = command(
            *cargo, "metadata", "--locked", "--format-version", "1",
            "--filter-platform", target, "--manifest-path", manifest,
            capture=True,
        )
        index = json.loads(result.stdout)
        by_id = {package["id"]: package for package in index["packages"]}
        for node in index["resolve"]["nodes"]:
            packages[node["id"]] = by_id[node["id"]]
    return [packages[key] for key in sorted(packages)]


def prepare_recipe():
    package = json.loads((RECIPE / "package.json").read_text(encoding="utf-8"))
    version = package["packageManager"].removeprefix("bun@")
    revision = command("bun", "--revision", capture=True).stdout.decode().strip()
    installed_version, _, short_commit = revision.partition("+")
    if installed_version != version or len(short_commit) < 8 or not BUN_REVISION.startswith(short_commit):
        raise ValueError(f"Install Bun {version} at {BUN_REVISION} to package the embedded recipe runtime")
    command("bun", "install", "--cwd", RECIPE, "--frozen-lockfile", "--ignore-scripts")
    return {"version": version, "commit": BUN_REVISION, "webkit_commit": WEBKIT_REVISION,
            "quickjs_emscripten_commit": QUICKJS_REVISION}


def recipe_notices(notice_dir, *, web=False):
    modules = RECIPE / "node_modules"
    packages = []
    for folder in sorted(modules.iterdir()):
        if folder.name.startswith("@"):
            packages.extend(sorted(folder.iterdir()))
        elif not folder.name.startswith("."):
            packages.append(folder)
    if not packages:
        raise ValueError("Missing embedded recipe runtime dependencies")
    seen = set()
    for folder in packages:
        manifest = json.loads((folder / "package.json").read_text(encoding="utf-8"))
        notices = [p for p in folder.iterdir() if p.is_file() and p.name.upper().startswith(("LICENSE", "NOTICE"))]
        if not notices:
            raise ValueError(f"Missing redistribution notice for recipe dependency {manifest['name']}")
        directory = notice_dir / "Recipe-dependencies"
        directory.mkdir(exist_ok=True)
        name = manifest["name"].replace("/", "--")
        copy_notice(directory, f"{name}-{manifest['version']}", notices, seen)
    if not web:
        copy_notice(notice_dir, "Bun", (RUNE / "packaging/notices").iterdir(), seen)


def source_route(staging, notice_dir, snapshot, packages, toolchain, target, profile, source_name, *, web=False):
    origin = archive_origin(ROOT)
    if origin is None:
        require_checkout_root(ROOT)
        commit = command("git", "rev-parse", "HEAD", cwd=ROOT, capture=True).stdout.decode().strip()
    else:
        if snapshot != archive_files(origin, web):
            raise ValueError(f"The source snapshot differs from {SOURCE_INVENTORY}")
        commit = origin["base_commit"]
    notice_dir.mkdir(parents=True)
    locks = {}
    for manifest in MANIFESTS:
        lock = tomllib.loads(manifest.with_name("Cargo.lock").read_text(encoding="utf-8"))
        for row in lock["package"]:
            if row.get("source"):
                locks[row["name"], row["version"], row["source"]] = row.get("checksum")
    components = []
    seen = set()
    for package in packages:
        name, version, origin = package["name"], package["version"], package["source"]
        folder = Path(package["manifest_path"]).parent
        components.append({
            "name": name, "version": version, "source": origin,
            "checksum": locks.get((name, version, origin)),
            "license": package["license"],
        })
        if not origin and not folder.is_relative_to(ENGINE):
            continue
        candidates = {
            entry.resolve() for entry in folder.iterdir()
            if entry.is_file()
            and entry.name.upper().startswith(("LICENSE", "LICENCE", "COPYRIGHT", "NOTICE", "COPYING", "OFL"))
        }
        license_file = package.get("license_file")
        if license_file:
            path = (folder / license_file).resolve()
            if path.is_file():
                candidates.add(path)
        if origin and origin.startswith("git+"):
            for parent in folder.parents:
                if (parent / ".git").exists():
                    candidates.update(path for path in parent.glob("LICENSE*") if path.is_file())
                    break
        copy_notice(notice_dir, f"{name}-{version}", candidates, seen)
        if origin and origin.startswith("git+https://github.com/anomalyco/rune"):
            bundled_assets = {
                "rune": ("assets/IBMPlexMono-LICENSE.txt", "assets/Inter-LICENSE.txt"),
                "rune-kit": ("assets/math/OFL.txt",),
                "rune-highlights": ("vendor/LICENSE.md",),
            }
            copy_notice(notice_dir, f"{name}-assets", (folder / path for path in bundled_assets.get(name, ())), seen)
    copy_notice(notice_dir, "SolidCraft", (
        ENGINE / "LICENSE-MIT", ENGINE / "LICENSE-APACHE",
        ENGINE / "THIRD-PARTY-LICENSES.txt", ENGINE / "LICENSE-BRAND",
    ), seen)
    copy_notice(notice_dir, "Fusion-F3D", (
        ROOT / "packages/formats/src/f3d/NOTICE.md",
    ), seen)
    copy_notice(notice_dir, "VibeShape", (ROOT / "LICENSE",), set())
    recipe_notices(notice_dir, web=web)
    (notice_dir / "DEPENDENCIES.json").write_text(json.dumps(components, indent=2) + "\n", encoding="utf-8")
    revision = (ROOT / ENGINE_REVISION_FILE).read_text(encoding="utf-8").strip()
    delivery = "with this browser release" if web else "with this installer"
    vendor_sync = "" if web else " --sync apps/rune/automation/Cargo.toml"
    instructions = f"""# Source and rebuild

The matching source archive is `{source_name}`. Keep it {delivery}.
It contains the VibeShape build inputs, Rust lockfiles,
the SolidCraft patch, and this packaging script. The VibeShape snapshot is
based on Git commit `{commit}`. The per-file inventory records local changes.
Repackaging the extracted snapshot verifies its files against
`{SOURCE_INVENTORY}` and preserves the recorded origin commit.

Extract the archive. From its `VibeShape-source` directory, run
`python apps/rune/workbench/prepare-engine.py`. It obtains SolidCraft
`{revision}` from its pinned upstream, verifies the commit, and applies the
included patch. Its upstream URL and the patch are in the source archive.
SolidCraft's original branding is outside the product's source snapshot.
Cargo obtains registry source with checksums and git source at the exact
revisions pinned in the included lockfiles. The resolved package inventory is
included as `DEPENDENCIES.json`. To mirror the locked Rust dependencies, run
`cargo vendor --locked --manifest-path apps/rune/Cargo.toml{vendor_sync} cargo-vendor`
and save its emitted configuration as `.cargo/config.toml`.
"""
    instructions += (web_rebuild(toolchain, target) if web else native_rebuild(toolchain, target, profile))
    instructions += "See the included VibeShape GPL and third-party notices for redistribution terms.\n"
    (notice_dir / "SOURCE.md").write_text(instructions, encoding="utf-8")
    info = {"base_commit": commit, "solidcraft_revision": revision, "files": snapshot}
    info_path = staging / SOURCE_INVENTORY
    info_path.write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")
    with tarfile.open(staging / source_name, "w:gz", compresslevel=3) as archive:
        for rel, expected in snapshot.items():
            path = ROOT / rel
            with path.open("rb") as stream:
                if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
                    raise ValueError(f"Source changed while packaging: {rel}")
                stream.seek(0)
                archive.addfile(archive.gettarinfo(os.fspath(path), f"VibeShape-source/{rel}"), stream)
        archive.add(info_path, f"VibeShape-source/{SOURCE_INVENTORY}")
        archive.add(notice_dir, "VibeShape-source/Packaged-notices")
    return info


def web_rebuild(toolchain, target):
    with MANIFESTS[0].with_name("Cargo.lock").open("rb") as lockfile:
        wasm_bindgen = next(pkg["version"] for pkg in tomllib.load(lockfile)["package"] if pkg["name"] == "wasm-bindgen")
    return f"""
Install Python 3.11+, Git, Bash, Rust `{toolchain}`, and the Bun version
pinned in `apps/rune/recipes/browser/package.json`. From the extracted
`VibeShape-source` directory, build the release for `{target}` with

```sh
rustup target add {target} --toolchain {toolchain}
cargo +{toolchain} install wasm-bindgen-cli --version {wasm_bindgen} --locked
bun install --cwd apps/rune/recipes/browser --frozen-lockfile --ignore-scripts
RUSTUP_TOOLCHAIN={toolchain} bash apps/rune/build-web.sh
```

Serve all of `apps/rune/target/web-release/` over HTTPS or localhost. This includes
the JavaScript and WebAssembly assets, worker, fonts, and release WASM parts.
Bun bundles the browser recipe worker at build time. The worker loads QuickJS
from the pinned [QuickJS/Emscripten source](https://github.com/justjake/quickjs-emscripten/tree/{QUICKJS_REVISION}),
with the exact package bytes pinned in the included Bun lockfile. See
`Recipe-dependencies/` for the redistributed notices.
If the original build used `--opt`, install Binaryen and pass `--opt` to
`build-web.sh` to run `wasm-opt`.

"""


def native_rebuild(toolchain, target, profile):
    return f"""
Install the `{toolchain}` Rust toolchain, the `{target}` target, Python 3.11+,
Git and the host's native compiler tools. The app embeds a standalone recipe
sandbox. Install the Bun version from `apps/rune/recipes/browser/package.json`
and restore the exact recipe dependencies from the included Bun lockfile.
The executable rebuild commands are

```text
bun install --cwd apps/rune/recipes/browser --frozen-lockfile --ignore-scripts
cargo +{toolchain} build --locked --target {target} --profile {profile} --manifest-path apps/rune/Cargo.toml --bin vibeshape-rune
cargo +{toolchain} build --locked --target {target} --profile {profile} --manifest-path apps/rune/automation/Cargo.toml --bin vibeshape-automation
```

The standalone recipe runtime includes Bun and its patched WebKit/JavaScriptCore,
QuickJS compiled to WASM, and the dependencies pinned in the recipe lockfile.
See the exact [Bun source](https://github.com/oven-sh/bun/tree/{BUN_REVISION}),
[WebKit source](https://github.com/oven-sh/webkit/tree/{WEBKIT_REVISION}) and
[QuickJS/Emscripten source](https://github.com/justjake/quickjs-emscripten/tree/{QUICKJS_REVISION}).
The Bun notice includes instructions for building a replacement with a
modified JavaScriptCore. Put the rebuilt Bun on PATH before running the build
commands above to regenerate the embedded sandbox. See `Bun/` and
`Recipe-dependencies/` for the redistributed notices.

To package a replacement, run the packaging command in
`apps/rune/packaging/README.md` from this extracted source snapshot.
"""


def copy_notice(destination, name, files, seen):
    for path in sorted(files):
        if not path.is_file():
            raise ValueError(f"Missing redistribution notice: {path.name}")
        identity = (path.name, digest(path))
        if identity in seen:
            continue
        seen.add(identity)
        output = destination / name / path.name
        if output.exists():
            output = output.with_name(f"{identity[1][:10]}-{path.name}")
        output.parent.mkdir(exist_ok=True)
        output.write_bytes(path.read_bytes())
