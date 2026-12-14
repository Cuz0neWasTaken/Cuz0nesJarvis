"""
Where things live, both from source and inside the single .exe.

RESOURCE_DIR  read-only files shipped with the app (prompt, web pages, icon).
              In the .exe this is a temp folder that is deleted on exit.
DATA_DIR      the user's key, settings and memory. Must survive updates, so in
              the .exe it is %LOCALAPPDATA%\\Jarvis. From source it is the
              project folder, same as before.
"""
import os
import platform
import shutil
import subprocess
import sys
from pathlib import Path

FROZEN = bool(getattr(sys, "frozen", False))

RESOURCE_DIR = (
    Path(sys._MEIPASS) if FROZEN else Path(__file__).resolve().parent.parent
)


def _data_dir() -> Path:
    if not FROZEN:
        return RESOURCE_DIR
    system = platform.system()
    if system == "Windows":
        base = Path(os.environ.get("LOCALAPPDATA") or Path.home() / "AppData" / "Local")
    elif system == "Darwin":
        base = Path.home() / "Library" / "Application Support"
    else:
        base = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share")
    return base / "Jarvis"


DATA_DIR  = _data_dir()
ICON_PATH = RESOURCE_DIR / "config" / "jarvis.ico"

for _sub in ("config", "memory"):
    (DATA_DIR / _sub).mkdir(parents=True, exist_ok=True)


def migrate_old_data() -> None:
    """If the .exe was dropped into an old Jarvis folder, bring its settings over."""
    if not FROZEN:
        return
    old_root = Path(sys.executable).resolve().parent
    for rel in ("config/api_keys.json", "memory/long_term.json"):
        src, dst = old_root / rel, DATA_DIR / rel
        if src.is_file() and not dst.exists():
            shutil.copy2(src, dst)


def find_python() -> str | None:
    """
    A real Python interpreter for running user code.
    Inside the .exe sys.executable is Jarvis itself, so look on the PATH.
    """
    if not FROZEN:
        return sys.executable
    for name in ("python", "python3", "py"):
        exe = shutil.which(name)
        if not exe:
            continue
        try:
            # Weeds out the Microsoft Store placeholder "python.exe".
            if subprocess.run([exe, "--version"], capture_output=True, timeout=10).returncode == 0:
                return exe
        except Exception:
            pass
    return None
