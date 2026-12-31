"""Request the existing desktop release workflow for remote main."""

import argparse
import json
import re
import subprocess
import sys

from release import VERSION, version_tuple


REPOSITORY = "kolengri/VibeShape"
WORKFLOW = "desktop-release.yml"


def gh(*args):
    return subprocess.run(["gh", *args], check=True, stdout=subprocess.PIPE, text=True).stdout.strip()


def api(path):
    return json.loads(gh("api", "--hostname", "github.com", f"repos/{REPOSITORY}/{path}"))


def main_sha():
    source = api("git/ref/heads/main")["object"]["sha"]
    if not re.fullmatch("[a-f0-9]{40}", source):
        raise ValueError("Expected an exact main commit.")
    return source


def published_release(source):
    # Published tags survive Actions run retention. The release commit only bumps the version.
    tags = gh("api", "--hostname", "github.com", f"repos/{REPOSITORY}/releases?per_page=100",
              "--paginate", "--jq", ".[] | select(.draft == false and .prerelease == false) | .tag_name")
    versions = [tag[9:] for tag in tags.splitlines()
                if tag.startswith("desktop-v") and VERSION.fullmatch(tag[9:])]
    if not versions:
        return None
    tag = "desktop-v" + max(versions, key=version_tuple)
    commit = api(f"commits/{tag}")
    if commit["sha"] == source or [p["sha"] for p in commit["parents"]] == [source]:
        return f"https://github.com/{REPOSITORY}/releases/tag/{tag}"
    return None


def dispatch(dry_run):
    source = main_sha()
    print(f"{REPOSITORY} main {source}", flush=True)
    release = published_release(source)
    if release:
        print(f"Already released at {release}")
        return
    runs = api(f"actions/workflows/{WORKFLOW}/runs?branch=main&head_sha={source}&per_page=1")
    if runs["workflow_runs"] != [] or runs["total_count"] != 0:
        run = runs["workflow_runs"][0]
        if run["head_sha"] != source:
            raise ValueError("The workflow run does not match main.")
        print(f"Existing desktop release run ({run['conclusion'] or run['status']}) {run['html_url']}")
        if run["status"] == "completed" and run["conclusion"] != "success":
            raise ValueError("Review the existing run before retrying failed jobs.")
        return
    if dry_run:
        print("Would start Desktop release for macOS arm64 and Windows x64.")
        return
    if main_sha() != source:
        raise ValueError("Remote main changed during the release checks. Check the new revision.")
    url = gh("workflow", "run", WORKFLOW, "--repo", f"github.com/{REPOSITORY}", "--ref", "main")
    print("Requested Desktop release.", url or f"https://github.com/{REPOSITORY}/actions/workflows/{WORKFLOW}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dry-run", action="store_true", help="Check status without starting a release.")
    try:
        dispatch(parser.parse_args().dry_run)
    except (OSError, subprocess.CalledProcessError, ValueError, KeyError, IndexError, TypeError) as error:
        sys.exit(f"Desktop release check or dispatch failed: {error}")
