"""Serialize publishers to a Rune web output directory on the local filesystem."""
import os
from pathlib import Path
import subprocess
import sys

output = Path(sys.argv[1]).resolve()
output.parent.mkdir(parents=True, exist_ok=True)
with (output.parent / f".{output.name}.build-lock").open("a+b") as lock:
    if os.name == "nt":
        import msvcrt
        import time

        lock.seek(0)
        while True:
            try:
                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
                break
            except PermissionError:
                time.sleep(1)
    else:
        import fcntl

        fcntl.flock(lock, fcntl.LOCK_EX)
    sys.exit(subprocess.call(sys.argv[2:]))
