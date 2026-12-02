#!/usr/bin/env python3
"""Materialize the pinned SolidCraft source used by the Cargo path dependency."""

from pathlib import Path
import subprocess
import tempfile

UPSTREAM = "https://github.com/tangency-labs/solidcraft.git"
REVISION = Path(__file__).with_name("engine-revision.txt").read_text().strip()
PATCH_DIR = Path(__file__).resolve().with_name("patches")
PATCHES = (PATCH_DIR / "component-library.patch", PATCH_DIR / "import-units.patch")


def git(*args, cwd=None, capture=False):
    if capture:
        return subprocess.check_output(["git", *args], cwd=cwd, text=True).strip()
    subprocess.run(["git", *args], cwd=cwd, check=True)


def verify(checkout):
    revision = git("rev-parse", "HEAD", cwd=checkout, capture=True)
    if revision != REVISION:
        raise SystemExit(f"Restore the pinned SolidCraft checkout at {REVISION} in {checkout}")
    paths = set()
    pending = []
    for patch in PATCHES:
        stats = git("apply", "--numstat", str(patch), cwd=checkout, capture=True)
        files = [line.split("\t", 2)[2] for line in stats.splitlines()]
        paths.update(files)
        actual = git("diff", "--binary", "--no-ext-diff", "--no-color", "--src-prefix=a/", "--dst-prefix=b/",
                     "HEAD", "--", *files, cwd=checkout, capture=True)
        if not actual:
            git("apply", "--check", str(patch), cwd=checkout)
            pending.append(patch)
        elif actual != patch.read_text().strip():
            raise SystemExit(f"Unexpected changes to SolidCraft files owned by {patch.name}")
    changed = git("diff", "--name-only", "HEAD", cwd=checkout, capture=True).splitlines()
    untracked = git("ls-files", "--others", "--exclude-standard", cwd=checkout, capture=True)
    if set(changed) - paths or untracked:
        raise SystemExit(f"Unexpected changes to SolidCraft at {checkout}")
    for patch in pending:
        git("apply", str(patch), cwd=checkout)


def main():
    vendor = Path(__file__).resolve().parent / "vendor"
    vendor.mkdir(exist_ok=True)
    checkout = vendor / "solidcraft"
    if not checkout.exists():
        with tempfile.TemporaryDirectory(prefix=".fetch-", dir=vendor) as directory:
            staged = Path(directory) / "solidcraft"
            git("init", "--quiet", str(staged))
            git("fetch", "--depth=1", UPSTREAM, REVISION, cwd=staged)
            git("checkout", "--quiet", "--detach", "FETCH_HEAD", cwd=staged)
            verify(staged)
            try:
                staged.rename(checkout)
            except OSError:
                if not checkout.exists():
                    raise
    verify(checkout)
    print(f"SolidCraft {REVISION} is ready.")


if __name__ == "__main__":
    main()
