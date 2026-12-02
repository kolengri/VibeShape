#!/usr/bin/env python3
"""Build and verify VibeShape Rune desktop packages without publishing them."""

import argparse
import ctypes
import json
import os
from pathlib import Path
import platform
import plistlib
from queue import Queue
import secrets
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
from threading import Thread
import tomllib
import zipfile

from source import BRAND, MANIFEST, ROOT, RUNE, command, digest, inventory, metadata, prepare_recipe, source_route


TARGETS = {
    "aarch64-apple-darwin": ("Darwin", "mac-arm64"),
    "x86_64-apple-darwin": ("Darwin", "mac-x64"),
    "x86_64-pc-windows-msvc": ("Windows", "win-x64"),
}
APP = "VibeShape Rune.app"
BINARY = "VibeShape"
AUTOMATION = "vibeshape-automation"
UPDATE_MARKER = "rune-release"
UPDATE_MARKER_BYTES = b"rune-release\n"
DESKTOP = ROOT / "apps/desktop/packaging"
MINIMUM_FREE_GIB = 4


def target_machine(binary, target):
    with binary.open("rb") as stream:
        header = stream.read(64)
        if target.endswith("-msvc"):
            if len(header) != 64 or header[:2] != b"MZ":
                raise ValueError(f"{binary.name} is not a PE executable")
            stream.seek(struct.unpack_from("<I", header, 60)[0])
            if stream.read(6) != b"PE\0\0\x64\x86":
                raise ValueError(f"{binary.name} is not Windows x64")
        else:
            expected = 0x0100000C if target.startswith("aarch64") else 0x01000007
            if len(header) < 8 or struct.unpack_from("<II", header) != (0xFEEDFACF, expected):
                raise ValueError(f"{binary.name} does not match {target}")


def native_binaries(args, cargo, host):
    suffix = ".exe" if args.target.endswith("-msvc") else ""
    profile_dir = "debug" if args.profile == "dev" else args.profile
    target_flags = (("--target", args.target) if args.target != host else ())
    directory = (args.target_dir / args.target if target_flags else args.target_dir) / profile_dir
    env = dict(os.environ)
    if args.profile == "release":
        env["CARGO_INCREMENTAL"] = "0"
    command(
        *cargo, "build", "--locked", "--manifest-path", MANIFEST,
        "-p", "vibeshape-rune", "-p", AUTOMATION, "--bins",
        "--profile", args.profile, *target_flags, "--jobs", str(args.jobs),
        "--target-dir", args.target_dir, env=env,
    )
    binaries = directory / f"vibeshape-rune{suffix}", directory / f"{AUTOMATION}{suffix}"
    for binary in binaries:
        target_machine(binary, args.target)
    return binaries


def mac_icon(image, resources):
    with tempfile.TemporaryDirectory(prefix="vibeshape-rune-icon-") as directory:
        iconset = Path(directory) / "VibeShape.iconset"
        iconset.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale, suffix in ((1, ""), (2, "@2x")):
                pixels = str(size * scale)
                command("sips", "-z", pixels, pixels, image, "--out",
                        iconset / f"icon_{size}x{size}{suffix}.png", capture=True)
        command("iconutil", "-c", "icns", iconset, "-o", resources / "VibeShape.icns")


def mac_package(staging, binaries, notices, stem, version, finder_layout, *, release=False):
    image = staging / "image"
    contents = image / APP / "Contents"
    executable_dir = contents / "MacOS"
    resources = contents / "Resources"
    executable_dir.mkdir(parents=True)
    resources.mkdir()
    app = executable_dir / BINARY
    automation = executable_dir / AUTOMATION
    for source, destination in zip(binaries, (app, automation)):
        shutil.copy2(source, destination)
        if release:
            command("strip", "-S", "-x", destination)
    with (contents / "Info.plist").open("wb") as file:
        plistlib.dump({
            "CFBundleDevelopmentRegion": "en",
            "CFBundleDisplayName": "VibeShape Rune",
            "CFBundleExecutable": BINARY,
            "CFBundleIconFile": "VibeShape.icns",
            "CFBundleIdentifier": "org.vibeshape.rune",
            "CFBundleInfoDictionaryVersion": "6.0",
            "CFBundleName": "VibeShape",
            "CFBundlePackageType": "APPL",
            "CFBundleShortVersionString": version,
            "CFBundleVersion": version,
            "NSHighResolutionCapable": True,
            "NSHumanReadableCopyright": "VibeShape contributors · GPL-3.0-or-later",
        }, file)
    shutil.copytree(notices, resources / "Notices")
    if release:
        (resources / UPDATE_MARKER).write_bytes(UPDATE_MARKER_BYTES)
    mac_icon(BRAND, resources)
    command("codesign", "--force", "--sign", "-", automation)
    command("codesign", "--force", "--sign", "-", image / APP)
    (image / "Applications").symlink_to("/Applications", target_is_directory=True)
    shutil.copyfile(notices / "SOURCE.md", image / "Source and rebuild.md")
    image.chmod(0o755)
    for path in image.rglob("*"):
        if not path.is_symlink():
            path.chmod(0o755 if path.is_dir() or path in (app, automation) else 0o644)
    command("codesign", "--verify", "--strict", "--deep", image / APP)
    output = staging / f"{stem}.dmg"
    if finder_layout:
        configure_dmg(image, output, staging)
    else:
        command("hdiutil", "create", "-quiet", "-format", "UDZO", "-fs", "HFS+",
                "-volname", "VibeShape Rune", "-srcfolder", image, output)
    shutil.rmtree(image)
    return output


def configure_dmg(image, output, scratch):
    background = image / ".background"
    background.mkdir()
    command("swift", DESKTOP / "dmg-background.swift", background / "installer.png", BRAND,
            "VibeShape Rune", "Drag VibeShape Rune to Applications", "Local desktop build")
    script = scratch / "configure.applescript"
    script.write_text((DESKTOP / "dmg-window.applescript").read_text().replace("VibeShape.app", APP),
                      encoding="utf-8")
    raw = scratch / "writable.dmg"
    mount = scratch / f"VibeShape-Rune-layout-{scratch.parent.name}"
    mount.mkdir()
    command("hdiutil", "create", "-quiet", "-format", "UDRW", "-fs", "HFS+", "-volname",
            mount.name, "-srcfolder", image, raw)
    command("hdiutil", "attach", "-nobrowse", "-noautoopen", "-mountpoint", mount, raw)
    try:
        command("osascript", script, "configure", mount)
        if not (mount / ".DS_Store").is_file():
            raise ValueError("Finder did not save the installer layout")
        command("diskutil", "renameVolume", mount, "VibeShape Rune")
    finally:
        detach(mount)
    command("hdiutil", "convert", "-quiet", raw, "-format", "UDZO", "-o", output)
    raw.unlink()
    script.unlink()
    mount.rmdir()


def detach(mount):
    try:
        command("hdiutil", "detach", "-quiet", mount)
    except subprocess.CalledProcessError:
        command("hdiutil", "detach", "-quiet", "-force", mount)


def icon_entries(icon):
    if len(icon) < 6:
        raise ValueError("Truncated VibeShape icon")
    reserved, kind, count = struct.unpack_from("<HHH", icon)
    if (reserved, kind) != (0, 1) or count == 0 or len(icon) < 6 + 16 * count:
        raise ValueError("Invalid VibeShape icon directory")
    group = bytearray(icon[:6])
    images = []
    for index in range(count):
        at = 6 + 16 * index
        length, offset = struct.unpack_from("<II", icon, at + 8)
        image = icon[offset:offset + length]
        if len(image) != length or not length or offset < 6 + 16 * count:
            raise ValueError("Invalid VibeShape icon image extent")
        images.append(image)
        group.extend(icon[at:at + 12])
        group.extend(struct.pack("<H", index + 1))
    return bytes(group), images


def embed_windows_icon(executable, icon):
    from ctypes import wintypes as w

    calls = ctypes.WinDLL("kernel32", use_last_error=True)
    begin = calls.BeginUpdateResourceW
    begin.argtypes, begin.restype = [w.LPCWSTR, w.BOOL], w.HANDLE
    update = calls.UpdateResourceW
    update.argtypes = [w.HANDLE, ctypes.c_void_p, ctypes.c_void_p, w.WORD, ctypes.c_void_p, w.DWORD]
    update.restype = w.BOOL
    finish = calls.EndUpdateResourceW
    finish.argtypes, finish.restype = [w.HANDLE, w.BOOL], w.BOOL
    group, images = icon_entries(icon.read_bytes())
    handle = begin(str(executable), False)
    if not handle:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        entries = [(3, index, image) for index, image in enumerate(images, start=1)]
        for resource_type, index, data in [(14, 1, group), *entries]:
            buffer = ctypes.create_string_buffer(data)
            if not update(handle, resource_type, index, 0, buffer, len(data)):
                raise ctypes.WinError(ctypes.get_last_error())
    except BaseException:
        finish(handle, True)
        raise
    if not finish(handle, False):
        raise ctypes.WinError(ctypes.get_last_error())


def verify_windows_icon(executable, icon):
    from ctypes import wintypes as w

    calls = ctypes.WinDLL("kernel32", use_last_error=True)
    load = calls.LoadLibraryExW
    load.argtypes, load.restype = [w.LPCWSTR, w.HANDLE, w.DWORD], w.HMODULE
    find = calls.FindResourceW
    find.argtypes, find.restype = [w.HMODULE, ctypes.c_void_p, ctypes.c_void_p], w.HRSRC
    free = calls.FreeLibrary
    free.argtypes, free.restype = [w.HMODULE], w.BOOL
    # Read the PE resources without loading executable code.
    handle = load(str(executable), None, 0x00000002)
    if not handle:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        _, images = icon_entries(icon.read_bytes())
        if not find(handle, 1, 14) or any(not find(handle, n, 3) for n in range(1, len(images) + 1)):
            raise ValueError("The packaged Windows executable is missing the VibeShape icon resource")
    finally:
        free(handle)


def windows_package(staging, binaries, notices, stem, *, release=False):
    image = staging / "VibeShape Rune"
    image.mkdir()
    for source, name in zip(binaries, (BINARY, AUTOMATION)):
        shutil.copy2(source, image / f"{name}.exe")
    icon = DESKTOP / "app-icon.ico"
    embed_windows_icon(image / f"{BINARY}.exe", icon)
    shutil.copy2(icon, image / "VibeShape.ico")
    shutil.copytree(notices, image / "Notices")
    if release:
        (image / UPDATE_MARKER).write_bytes(UPDATE_MARKER_BYTES)
    (image / "Install.txt").write_text(
        "Extract the whole ZIP and open VibeShape.exe.\n"
        "This local package is unsigned. Keep the two executables together.\n"
        "See Notices/SOURCE.md for the matching source archive and rebuild.\n",
        encoding="utf-8",
    )
    output = staging / f"{stem}.zip"
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED, compresslevel=3) as archive:
        for file in sorted(image.rglob("*")):
            if file.is_file():
                archive.write(file, file.relative_to(staging).as_posix())
    shutil.rmtree(image)
    return output


def verify_installer(installer, target, scratch, smoke, *, release=False):
    binaries = {}
    expected_marker = UPDATE_MARKER_BYTES if release else None
    if target.endswith("-msvc"):
        with zipfile.ZipFile(installer) as archive:
            if archive.testzip() is not None:
                raise ValueError("Windows package checksum failed")
            marker = f"VibeShape Rune/{UPDATE_MARKER}"
            content = archive.read(marker) if marker in archive.namelist() else None
            if content != expected_marker:
                raise ValueError("Windows package has an invalid Rune update channel marker")
            for relative in (f"{BINARY}.exe", f"{AUTOMATION}.exe", "VibeShape.ico",
                             "Notices/SOURCE.md", "Notices/VibeShape/LICENSE"):
                with archive.open(f"VibeShape Rune/{relative}") as source:
                    file = scratch / Path(relative).name
                    with file.open("wb") as target_file:
                        shutil.copyfileobj(source, target_file)
                    if file.suffix == ".exe":
                        target_machine(file, target)
                        binaries[file.name] = {"bytes": file.stat().st_size, "sha256": digest(file)}
        verify_windows_icon(scratch / f"{BINARY}.exe", scratch / "VibeShape.ico")
        tool = scratch / f"{AUTOMATION}.exe"
        if smoke:
            editor_smoke(scratch / f"{BINARY}.exe", scratch)
            automation_smoke(tool)
    else:
        mount = scratch / "verify-mount"
        mount.mkdir()
        command("hdiutil", "verify", "-quiet", installer)
        command("hdiutil", "attach", "-readonly", "-nobrowse", "-noautoopen", "-mountpoint", mount, installer)
        try:
            contents = mount / APP / "Contents"
            marker = contents / "Resources" / UPDATE_MARKER
            content = marker.read_bytes() if marker.is_file() else None
            if content != expected_marker:
                raise ValueError("Mac package has an invalid Rune update channel marker")
            for name in (BINARY, AUTOMATION):
                executable = contents / "MacOS" / name
                target_machine(executable, target)
                binaries[name] = {"bytes": executable.stat().st_size, "sha256": digest(executable)}
            if os.readlink(mount / "Applications") != "/Applications":
                raise ValueError("The installer has an invalid Applications shortcut")
            for relative in ("Info.plist", "Resources/VibeShape.icns",
                             "Resources/Notices/SOURCE.md", "Resources/Notices/VibeShape/LICENSE"):
                if not (contents / relative).is_file():
                    raise ValueError(f"The installer is missing {relative}")
            with (contents / "Info.plist").open("rb") as file:
                plist = plistlib.load(file)
            if (plist["CFBundleExecutable"], plist["CFBundleIdentifier"]) != (BINARY, "org.vibeshape.rune"):
                raise ValueError("The installer has an invalid app identity")
            command("codesign", "--verify", "--strict", "--deep", mount / APP)
            if smoke:
                editor_smoke(contents / "MacOS" / BINARY, scratch)
                automation_smoke(contents / "MacOS" / AUTOMATION)
        finally:
            detach(mount)
    return binaries


def editor_smoke(executable, scratch):
    """Drive the packaged editor and its CAD worker with an isolated project store."""
    script = scratch / "model-actions.json"
    actions = ("project-new-design", "cad-box", "create-body", "tree-body-Body1")
    events = []
    for i, key in enumerate(actions):
        t = (1 + i * 4) / 10
        events.append({"t": t, "type": "mark", "name": key})
        events.append({"t": t, "type": "tap", "key": key, "wait_s": 15})
    script.write_text(json.dumps(events), encoding="utf-8")
    frame, tree = scratch / "viewport.png", scratch / "model-tree.json"
    env = dict(os.environ, VIBESHAPE_PROJECTS_DIR=str(scratch / "projects"), VIBESHAPE_GPU_VIEWPORT="0")
    print("Checking the packaged editor's headless entry point", flush=True)
    windows = command(executable, "--list-windows", env=env, capture=True, timeout=30)
    if b"main" not in windows.stdout.splitlines():
        raise ValueError(f"Packaged editor did not list its main window: {windows.stdout!r}")
    print("Rendering the CAD smoke using the packaged editor", flush=True)
    # All scripted actions lie on 100 ms ticks. Avoid rendering 193 frames on software adapters.
    command(executable, "--size", "1280x800", "--scale", "1", "--theme", "dark", "--realtime",
            "--fps", "10", "--at", "3.2", "--settle", "--script", script,
            "--snap", frame, "--tree", tree, env=env, timeout=180 if os.name == "nt" else 90)
    with frame.open("rb") as stream:
        header = stream.read(24)
    expected_header = b"\x89PNG\r\n\x1a\n" + struct.pack(">I4sII", 13, b"IHDR", 1280, 800)
    if header != expected_header:
        raise ValueError("The packaged editor did not render the requested frame")

    def labels(node):
        yield node.get("name")
        for child in node.get("children", []):
            yield from labels(child)

    names = set(labels(json.loads(tree.read_text(encoding="utf-8"))["accessibility"]))
    if not {"Box1", "Body1", "Volume 48000.000 mm³"} <= names:
        raise ValueError("The packaged editor did not create its 48,000 mm³ solid")


def automation_smoke(executable):
    result = command(executable, "--help", capture=True, timeout=30)
    usage = result.stdout + result.stderr
    if b"--list-projects" not in usage or b"--paired DESCRIPTOR" not in usage:
        raise ValueError("Packaged automation executable is missing the project or pairing option")
    with tempfile.TemporaryDirectory(prefix="rune-automation-smoke-") as directory:
        env = dict(os.environ, VIBESHAPE_PROJECTS_DIR=directory)
        projects = command(executable, "--list-projects", capture=True, timeout=30, env=env)
        if projects.stdout.strip() or not (Path(directory) / "catalog.lock").is_file():
            raise ValueError("Packaged automation executable could not open an empty project store")
        paired_smoke(executable, Path(directory), env)


def pair_message(listener, secret, kind, owner=None):
    connection, _ = listener.accept()
    try:
        connection.settimeout(15)
        with connection.makefile("rb") as stream:
            length, body = struct.unpack(">II", stream.read(8))
            if not 0 < length <= 65536 or body:
                raise ValueError("Invalid paired sidecar smoke frame")
            request = json.loads(stream.read(length))
        actual_owner = request.get("owner")
        if (request.get("secret") != secret or request.get("command") != {"kind": kind}
                or not isinstance(actual_owner, str) or not actual_owner
                or (owner is not None and actual_owner != owner)):
            raise ValueError(f"Invalid paired sidecar {kind} request")
        return connection, actual_owner
    except Exception:
        connection.close()
        raise


def pair_reply(connection, value):
    data = json.dumps(value).encode()
    connection.sendall(struct.pack(">II", len(data), 0) + data)


def paired_smoke(executable, directory, env):
    """Exercise the packaged sidecar against a scripted local editor endpoint."""
    windows = platform.system() == "Windows"
    secret = secrets.token_hex(32)
    descriptor = directory / "pair.json"
    with socket.socket(socket.AF_INET if windows else socket.AF_UNIX) as listener:
        if windows:
            listener.bind(("127.0.0.1", 0))
            endpoint = f"tcp://127.0.0.1:{listener.getsockname()[1]}"
        else:
            endpoint = os.fspath(directory / "s")
            listener.bind(endpoint)
        listener.listen()
        listener.settimeout(15)
        descriptor.write_text(json.dumps({"version": 1, "socket": endpoint, "secret": secret}),
                              encoding="utf-8")
        with tempfile.TemporaryFile() as stderr, subprocess.Popen(
            [executable, "--paired", descriptor], env=env, stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=stderr, text=True, encoding="utf-8",
        ) as process:
            lines = Queue()

            def read_stdout():
                for line in process.stdout:
                    lines.put(line)
                lines.put("")

            def send(method, params, *, identifier=None):
                request = {"jsonrpc": "2.0", "method": method, "params": params}
                if identifier is not None:
                    request["id"] = identifier
                process.stdin.write(json.dumps(request) + "\n")
                process.stdin.flush()

            def response(identifier):
                reply = json.loads(lines.get(timeout=15))
                if reply.get("id") != identifier or "result" not in reply:
                    raise ValueError("Invalid MCP response from packaged paired sidecar")
                return reply["result"]

            reader = Thread(target=read_stdout, daemon=True)
            reader.start()
            try:
                hello, owner = pair_message(listener, secret, "hello")
                with hello:
                    pair_reply(hello, {"kind": "hello", "project_id": 1, "project_kind": "general"})
                watch, _ = pair_message(listener, secret, "watch", owner)
                with watch:
                    version = "2025-11-25"
                    send("initialize", {"protocolVersion": version, "capabilities": {},
                                        "clientInfo": {"name": "Rune package verification", "version": "1"}},
                         identifier=1)
                    info = response(1)
                    if info["protocolVersion"] != version or info["serverInfo"]["name"] != "vibeshape-rune":
                        raise ValueError("Packaged paired sidecar returned an invalid MCP server identity")
                    send("notifications/initialized", {})
                    send("tools/list", {}, identifier=2)
                    names = {item["name"] for item in response(2)["tools"]}
                    if not {"model_info", "list_projects"} <= names:
                        raise ValueError("Packaged paired sidecar omitted required project tools")
                    process.stdin.close()
                    closer, _ = pair_message(listener, secret, "close", owner)
                    with closer:
                        pair_reply(closer, {"kind": "closed"})
                    if process.wait(timeout=15):
                        raise ValueError("Packaged paired sidecar exited unsuccessfully")
            except Exception as error:
                if process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)
                stderr.seek(0)
                details = stderr.read().decode(errors="replace").strip()
                raise ValueError(f"Packaged paired sidecar smoke failed: {error!r}\n{details}") from error
            finally:
                reader.join(timeout=5)


def build(args):
    if platform.system() != TARGETS[args.target][0]:
        raise ValueError(f"Package {args.target} on a {TARGETS[args.target][0]} host")
    args.output = args.output.resolve()
    args.target_dir = args.target_dir.resolve()
    if args.output.exists():
        raise ValueError("Choose a new package output directory")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.target_dir.mkdir(parents=True, exist_ok=True)
    for directory in (args.output.parent, args.target_dir):
        if shutil.disk_usage(directory).free < MINIMUM_FREE_GIB * 1024**3:
            raise ValueError(f"Need at least {MINIMUM_FREE_GIB} GiB free before packaging on {directory}")
    cargo = ("cargo", f"+{args.toolchain}")
    rustc = command("rustc", f"+{args.toolchain}", "-vV", capture=True).stdout.decode()
    host = next(line.removeprefix("host: ") for line in rustc.splitlines() if line.startswith("host: "))
    recipe = prepare_recipe()
    command(sys.executable, RUNE / "workbench/prepare-engine.py")
    snapshot = inventory()
    packages = metadata(cargo, args.target)
    version = tomllib.loads(MANIFEST.read_text(encoding="utf-8"))["package"]["version"]
    stem = f"VibeShape-Rune-{version}-{TARGETS[args.target][1]}"
    with tempfile.TemporaryDirectory(prefix=".rune-package-", dir=args.output.parent) as temp:
        stage = Path(temp)
        payload = stage / "output"
        payload.mkdir()
        binaries = native_binaries(args, cargo, host)
        command(sys.executable, RUNE / "workbench/prepare-engine.py")
        final_snapshot = inventory()
        if final_snapshot != snapshot:
            changed = sorted(path for path in snapshot.keys() | final_snapshot.keys()
                             if snapshot.get(path) != final_snapshot.get(path))
            raise ValueError("Build inputs changed during packaging:\n" + "\n".join(changed))
        notices = stage / "Notices"
        source_name = f"{stem}-source.tar.gz"
        source = source_route(payload, notices, snapshot, packages, args.toolchain,
                              args.target, args.profile, source_name)
        release = args.profile == "release"
        if args.target.endswith("-msvc"):
            installer = windows_package(payload, binaries, notices, stem, release=release)
        else:
            installer = mac_package(payload, binaries, notices, stem, version,
                                    args.finder_layout, release=release)
        verification = stage / "verification"
        verification.mkdir()
        packaged = verify_installer(installer, args.target, verification, args.smoke, release=release)
        receipt = {
            "version": version, "target": args.target, "profile": args.profile,
            "release_tag": f"rune-v{version}" if release else None,
            "rustc": rustc,
            "embedded_recipe_runtime": recipe,
            "source_commit": source["base_commit"], "solidcraft_revision": source["solidcraft_revision"],
            "installer": installer.name, "installer_sha256": digest(installer),
            "source": source_name, "source_sha256": digest(payload / source_name),
            "input_executables": {binary.name: digest(binary) for binary in binaries},
            "packaged_executables": packaged,
            "finder_layout": args.finder_layout, "automation_smoke": args.smoke, "editor_smoke": args.smoke,
            "update_channel": "rune" if release else None,
            "paired_transport": ("loopback TCP" if args.target.endswith("-msvc") else "Unix socket")
            if args.smoke else None,
            "signing": "unsigned" if args.target.endswith("-msvc") else "local ad hoc",
        }
        (payload / "desktop-build.json").write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
        files = sorted(payload.iterdir())
        (payload / "SHA256SUMS").write_text(
            "".join(f"{digest(file)}  {file.name}\n" for file in files), encoding="utf-8"
        )
        payload.rename(args.output)
    print(args.output / installer.name)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    subcommands = parser.add_subparsers(dest="command", required=True)
    package = subcommands.add_parser("build")
    package.add_argument("--target", choices=TARGETS, required=True)
    package.add_argument("--toolchain", default="1.99.0")
    package.add_argument("--profile", choices=("dev", "release"), default="release")
    package.add_argument("--jobs", type=int, default=1)
    package.add_argument("--target-dir", type=Path, default=RUNE / "target")
    package.add_argument("--output", type=Path, required=True)
    package.add_argument("--finder-layout", action="store_true")
    package.add_argument("--smoke", action="store_true")
    args = parser.parse_args(argv)
    if args.jobs < 1:
        parser.error("--jobs must be positive")
    if args.finder_layout and args.target.endswith("-msvc"):
        parser.error("--finder-layout requires a macOS target")
    build(args)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        raise SystemExit(f"{Path(error.cmd[0]).name} exited with code {error.returncode}") from error
    except (OSError, ValueError) as error:
        raise SystemExit(str(error)) from error
