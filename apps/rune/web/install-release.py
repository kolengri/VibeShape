"""Install a static Rune build or prepare a complete Pages deployment."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import tempfile
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener


MAX_FILE_BYTES = 25 * 1024 * 1024
MAX_FILES = 20_000
HISTORY = "release-history.json"
HEADERS = """\
/
  Cache-Control: no-store, no-transform
/release-history.json
  Cache-Control: no-store, no-transform
/builds/*
  Cache-Control: public, max-age=31536000, immutable, no-transform
"""
BUILD_NAME = re.compile(r"[a-f0-9]{64}")
PATH_PART = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*")


def valid_path(path):
    return isinstance(path, str) and all(PATH_PART.fullmatch(part) for part in path.split("/"))


def inventory(bundle):
    """Return the build identity and exact path/size inventory, rejecting special files."""
    signature = hashlib.sha256()
    files = {}
    if not stat.S_ISDIR(bundle.lstat().st_mode):
        raise ValueError(f"Expected a real build directory at {bundle}")
    for path in sorted(bundle.rglob("*")):
        relative = path.relative_to(bundle).as_posix()
        info = path.lstat()
        if not valid_path(relative):
            raise ValueError(f"Invalid asset path: {relative}")
        if stat.S_ISDIR(info.st_mode):
            continue
        if not stat.S_ISREG(info.st_mode) or info.st_size > MAX_FILE_BYTES:
            raise ValueError(f"Invalid asset type or size: {relative}")
        with path.open("rb") as stream:
            checksum = hashlib.file_digest(stream, "sha256").digest()
        signature.update(relative.encode() + b"\0" + checksum)
        files[relative] = info.st_size
    if "index.html" not in files:
        raise ValueError("The build has no index.html.")
    return signature.hexdigest(), files


def entrypoint(bundle, name):
    template = (bundle / "index.html").read_bytes()
    page = template.replace(b"<head>", f'<head>\n  <base href="./builds/{name}/">'.encode(), 1)
    if template == page:
        raise ValueError("The web entry point has no head element.")
    return page


def install(bundle, output):
    output.mkdir(parents=True, exist_ok=True)
    name, _ = inventory(bundle)
    assets = output / "builds"
    assets.mkdir(exist_ok=True)
    destination = assets / name
    page = entrypoint(bundle, name)
    if not destination.exists():
        bundle.rename(destination)
    elif inventory(destination)[0] != name:
        raise ValueError("A published asset directory has changed.")
    # Existing tabs keep loading workers from their original base URL.
    with tempfile.NamedTemporaryFile(dir=output, delete=False) as file:
        pending = Path(file.name)
        try:
            file.write(page)
            file.flush()
            os.fsync(file.fileno())
        except BaseException:
            pending.unlink(missing_ok=True)
            raise
    try:
        pending.chmod(0o644)
        pending.replace(output / "index.html")
    finally:
        pending.unlink(missing_ok=True)


def single_release(site):
    if {path.name for path in site.iterdir()} != {"builds", "index.html"}:
        raise ValueError("Expected the tested one-build artifact.")
    assets = site / "builds"
    index = site / "index.html"
    if not stat.S_ISDIR(assets.lstat().st_mode) or not stat.S_ISREG(index.lstat().st_mode):
        raise ValueError("Invalid artifact directory or entry point.")
    bundle, = assets.iterdir()
    name, files = inventory(bundle)
    if bundle.name != name or index.read_bytes() != entrypoint(bundle, name):
        raise ValueError("The new release does not match its asset identity.")
    return bundle, name, files


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def publisher_origin(origin):
    host = urlsplit(origin)
    if (
        not host.hostname or host.path or host.query or host.fragment
        or host.username is not None or host.password is not None
        or (host.scheme != "https" and not (
            host.scheme == "http" and host.hostname in {"localhost", "127.0.0.1", "::1"}
        ))
    ):
        raise ValueError("Use an HTTPS origin or a local test origin.")
    return origin


def fetch(origin, path, limit, *, allow_missing_deployment=False):
    # Never follow redirects or pass publishing credentials to the public site.
    request = Request(origin + path, headers={
        "User-Agent": "VibeShape-Rune-Publisher/1",
        "Cache-Control": "no-cache",
        "Accept-Encoding": "identity",
    })
    try:
        with build_opener(NoRedirect).open(request, timeout=30) as response:
            if response.status != 200:
                raise ValueError(f"Expected HTTP 200 from {path}, got {response.status}")
            data = response.read(limit + 1)
    except HTTPError as error:
        with error:
            if (
                allow_missing_deployment and error.code == 404
                and b"<title>Deployment Not Found</title>" in error.read(64 * 1024)
            ):
                return None
        raise ValueError(f"Could not recover {path} (HTTP {error.code}).") from error
    if len(data) > limit:
        raise ValueError(f"The response for {path} exceeds its allowed size.")
    return data


def unique_keys(pairs):
    fields = dict(pairs)
    if len(fields) != len(pairs):
        raise ValueError("Duplicate keys in the Pages release history.")
    return fields


def read_history(raw):
    history = json.loads(raw, object_pairs_hook=unique_keys)
    if not isinstance(history, dict) or set(history) != {"version", "current", "builds"}:
        raise ValueError("The current Pages release has no recognized release history.")
    builds = history["builds"]
    current = history["current"]
    if (
        type(history["version"]) is not int or history["version"] != 1
        or not isinstance(builds, dict) or not isinstance(current, str) or current not in builds
    ):
        raise ValueError("Invalid Pages release history.")
    for name, files in builds.items():
        if not BUILD_NAME.fullmatch(name) or not isinstance(files, dict) or "index.html" not in files:
            raise ValueError("Invalid build inventory in Pages release history.")
        if any(
            not valid_path(path) or type(size) is not int or not 0 <= size <= MAX_FILE_BYTES
            for path, size in files.items()
        ):
            raise ValueError(f"Invalid paths or sizes in the asset inventory for {name}.")
    return current, builds


def recover_asset(origin, directory, path, size):
    # Pages serves directory indexes with a trailing slash and other HTML pages without .html.
    url = f"/builds/{directory.name}/{path}"
    if url.endswith("/index.html"):
        url = url[:-len("index.html")]
    elif url.endswith(".html"):
        url = url[:-len(".html")]
    data = fetch(origin, url, size)
    if len(data) != size:
        raise ValueError(f"The length of {url} changed.")
    destination = directory / path
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(data)


def prepare_pages(site, output, origin, *, initialize=False):
    bundle, name, files = single_release(site)
    origin = publisher_origin(origin)
    # The current deployment owns the inventory for every release this alias has served.
    # Bootstrap only on the provider's missing-deployment response, never on a failed asset fetch.
    previous_page = fetch(origin, "/", MAX_FILE_BYTES, allow_missing_deployment=True)
    if previous_page is None:
        if not initialize:
            raise ValueError("The Pages alias is missing. Initialize only for its first release.")
        previous, builds = None, {}
    else:
        if initialize:
            raise ValueError("The Pages alias already exists. Publish without initialization.")
        previous, builds = read_history(fetch(origin, f"/{HISTORY}", MAX_FILE_BYTES))
    if name in builds and builds[name] != files:
        raise ValueError("A published asset inventory has changed.")
    builds[name] = files
    history = json.dumps({"version": 1, "current": name, "builds": builds}, sort_keys=True).encode()
    if sum(map(len, builds.values())) + 3 > MAX_FILES or len(history) > MAX_FILE_BYTES:
        raise ValueError("The release cannot fit on Pages while retaining every published build.")
    required = sum(size for inventory in builds.values() for size in inventory.values())
    if required > shutil.disk_usage(output.parent).free:
        raise ValueError("Insufficient disk space for the retained Pages releases.")
    if output.exists():
        raise ValueError("The Pages staging destination already exists.")

    with tempfile.TemporaryDirectory(prefix=".rune-pages-", dir=output.parent) as temp:
        stage = Path(temp) / "site"
        assets = stage / "builds"
        assets.mkdir(parents=True)
        shutil.copytree(bundle, assets / name)
        with ThreadPoolExecutor(max_workers=8) as pool:
            for old, inventory_files in builds.items():
                if old == name:
                    continue
                directory = assets / old
                for _ in pool.map(
                    lambda item: recover_asset(origin, directory, *item), inventory_files.items()
                ):
                    pass
                if inventory(directory) != (old, inventory_files):
                    raise ValueError(f"Retained Pages build {old} does not match its asset identity.")
        if previous is not None and previous_page != entrypoint(assets / previous, previous):
            raise ValueError("The Pages entry point does not match its release history.")
        if fetch(origin, "/", MAX_FILE_BYTES, allow_missing_deployment=True) != previous_page:
            raise ValueError("The Pages alias changed during staging. Retry after publishing finishes.")
        (stage / HISTORY).write_bytes(history)
        (stage / "_headers").write_text(HEADERS, encoding="utf-8")
        (stage / "index.html").write_bytes(entrypoint(bundle, name))
        stage.rename(output)
    print(f"Prepared {name} with {len(builds) - 1} retained Pages builds.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--retain-from", metavar="ORIGIN")
    parser.add_argument("--initialize", action="store_true", help="initialize a new Pages alias")
    args = parser.parse_args()
    try:
        if args.retain_from:
            prepare_pages(args.input, args.output, args.retain_from, initialize=args.initialize)
        elif args.initialize:
            parser.error("--initialize requires --retain-from")
        else:
            install(args.input, args.output)
    except (OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")
