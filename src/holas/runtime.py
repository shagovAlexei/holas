"""Files shared with the applet, in $XDG_RUNTIME_DIR (tmpfs: gone after reboot)."""

import fcntl
import os
from pathlib import Path

_BASE = Path(os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}"))
# Each panel runs its own Flatpak sandbox with a private XDG_RUNTIME_DIR; app/<id> is shared by all of them.
FLATPAK_ID = os.environ.get("FLATPAK_ID")
RUN_DIR = _BASE / "app" / FLATPAK_ID if FLATPAK_ID else _BASE / "holas"


def write(name: str, text: str, private: bool = False) -> None:
    RUN_DIR.mkdir(mode=0o700, parents=True, exist_ok=True)
    tmp = RUN_DIR / f".{name}.tmp"
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600 if private else 0o644)
    with os.fdopen(fd, "w") as f:
        f.write(text)
    os.replace(tmp, RUN_DIR / name)  # readers never see a half-written file


def read(name: str) -> str | None:
    try:
        return (RUN_DIR / name).read_text()
    except FileNotFoundError:
        return None


def remove(name: str) -> None:
    (RUN_DIR / name).unlink(missing_ok=True)


def lock() -> int | None:
    """Held for the daemon's whole life: the applet sees it running, a second daemon exits.
    Unlike a pid, a lock is seen across Flatpak sandboxes. Returns None if already held."""
    RUN_DIR.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd = os.open(RUN_DIR / "lock", os.O_RDWR | os.O_CREAT, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        os.close(fd)
        return None
    return fd
