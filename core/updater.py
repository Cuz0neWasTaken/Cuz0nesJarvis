"""
Self-updater. Looks at the newest GitHub release and, if its tag is a higher
version than APP_VERSION, downloads it and swaps it in.

  .exe users    replace Jarvis.exe
  source users  unpack Jarvis-source.zip over the project folder

User data (key, settings, memory, certificates) is never touched.
"""
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
from dataclasses import dataclass
from pathlib import Path

import requests

from core.paths import FROZEN, RESOURCE_DIR
from core.version import APP_VERSION, EXE_ASSET, GITHUB_REPO, SOURCE_ASSET

API_URL = f"https://api.github.com/repos/{GITHUB_REPO}/releases/latest"

_PRESERVE_FILES = {"config/api_keys.json", "memory/long_term.json"}
_PRESERVE_DIRS  = ("config/certs/", "uploads/")


@dataclass
class Update:
    version: str
    url: str
    sha256: str
    size: int
    notes: str


def parse_version(tag: str) -> tuple | None:
    """'v1.2.3' -> (1, 2, 3). Anything that is not a version number -> None."""
    m = re.fullmatch(r"[vV]?(\d+(?:\.\d+){0,3})", (tag or "").strip())
    if not m:
        return None
    parts = [int(p) for p in m.group(1).split(".")]
    return tuple(parts + [0] * (4 - len(parts)))


def pick_update(release: dict, current: str, asset_name: str) -> Update | None:
    """Turn a GitHub release JSON into an Update, or None if nothing to install."""
    tag = release.get("tag_name", "")
    latest = parse_version(tag)
    if latest is None or latest <= parse_version(current):
        return None
    for asset in release.get("assets", []):
        if asset.get("name") != asset_name:
            continue
        digest = asset.get("digest") or ""
        url = asset.get("browser_download_url", "")
        if not digest.startswith("sha256:") or not url.startswith("https://"):
            return None
        return Update(tag.lstrip("vV"), url, digest[7:].lower(),
                      int(asset.get("size", 0)), (release.get("body") or "")[:600])
    return None


def check() -> Update | None:
    """Ask GitHub for the newest release. Never raises."""
    try:
        r = requests.get(API_URL, timeout=10,
                         headers={"Accept": "application/vnd.github+json"})
        if r.status_code != 200:
            print(f"[Update] GitHub answered {r.status_code}; skipping check.")
            return None
        return pick_update(r.json(), APP_VERSION,
                           EXE_ASSET if FROZEN else SOURCE_ASSET)
    except Exception as e:
        print(f"[Update] Check failed: {e}")
        return None


def download(update: Update, dest: Path, progress=None) -> None:
    """Download to dest and refuse anything whose size or SHA-256 is wrong."""
    digest, done, last = hashlib.sha256(), 0, -10
    try:
        with requests.get(update.url, stream=True, timeout=30) as r:
            r.raise_for_status()
            with open(dest, "wb") as f:
                for chunk in r.iter_content(256 * 1024):
                    f.write(chunk)
                    digest.update(chunk)
                    done += len(chunk)
                    if progress and update.size:
                        pct = done * 100 // update.size
                        if pct >= last + 10:
                            last = pct
                            progress(pct)
        if done != update.size or digest.hexdigest() != update.sha256:
            raise RuntimeError("download is damaged (size or checksum mismatch)")
    except Exception:
        Path(dest).unlink(missing_ok=True)
        raise


def swap_exe(current: Path, new: Path) -> None:
    """Windows lets a running .exe be renamed, but not overwritten."""
    old = current.with_name(current.name + ".old")
    old.unlink(missing_ok=True)
    os.replace(current, old)
    try:
        os.replace(new, current)
    except Exception:
        os.replace(old, current)   # put the working one back
        raise


def apply_source(archive: Path, root: Path) -> None:
    """Unpack a source zip over root, keeping user data. Rolls back on failure."""
    if (root / ".git").exists():
        raise RuntimeError("this is a git checkout; use 'git pull' instead")
    with tempfile.TemporaryDirectory() as tmp:
        stage, backup = Path(tmp) / "new", Path(tmp) / "backup"
        with zipfile.ZipFile(archive) as z:
            for name in z.namelist():
                p = Path(name)
                if p.is_absolute() or ".." in p.parts:
                    raise RuntimeError(f"unsafe path in update: {name}")
            z.extractall(stage)
        if not (stage / "main.py").is_file():
            raise RuntimeError("update archive has no main.py at its top level")

        replaced, created = [], []
        try:
            for src in stage.rglob("*"):
                if not src.is_file():
                    continue
                rel = src.relative_to(stage).as_posix()
                if rel in _PRESERVE_FILES or rel.startswith(_PRESERVE_DIRS):
                    continue
                dst = root / rel
                if dst.exists():
                    (backup / rel).parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy2(dst, backup / rel)
                    replaced.append(rel)
                else:
                    created.append(rel)
                dst.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(src, dst)
        except Exception:
            for rel in replaced:
                shutil.copy2(backup / rel, root / rel)
            for rel in created:
                (root / rel).unlink(missing_ok=True)
            raise


def install(update: Update, progress=None) -> None:
    """Download and apply. Raises with a readable message if it cannot."""
    if FROZEN:
        current = Path(sys.executable).resolve()
        new = current.with_name(current.name + ".new")
        download(update, new, progress)
        swap_exe(current, new)
    else:
        with tempfile.TemporaryDirectory() as tmp:
            archive = Path(tmp) / SOURCE_ASSET
            download(update, archive, progress)
            req = RESOURCE_DIR / "requirements.txt"
            before = req.read_bytes() if req.exists() else b""
            apply_source(archive, RESOURCE_DIR)
            if req.exists() and req.read_bytes() != before:
                subprocess.run([sys.executable, "-m", "pip", "install", "-r", str(req)],
                               check=False)


def restart() -> None:
    """Start the new version. The caller must then exit."""
    env = dict(os.environ)
    if FROZEN:
        # Tell the one-file bootloader this is a fresh app, not a child process.
        env["PYINSTALLER_RESET_ENVIRONMENT"] = "1"
        cmd = [str(Path(sys.executable).resolve())]
    else:
        cmd = [sys.executable, str(RESOURCE_DIR / "main.py")]
    subprocess.Popen(cmd, env=env, close_fds=True)


def cleanup() -> None:
    """Delete the previous .exe. It may still be closing, so retry for a while."""
    if not FROZEN:
        return
    current = Path(sys.executable).resolve()
    leftovers = [current.with_name(current.name + s) for s in (".old", ".new")]

    def _run():
        for _ in range(30):
            try:
                for f in leftovers:
                    f.unlink(missing_ok=True)
                return
            except OSError:
                time.sleep(1)

    threading.Thread(target=_run, daemon=True).start()
