"""
Entry point of Jarvis.exe. Handles the background jobs that used to be
"python some_script.py", then starts the app.
"""
import multiprocessing
import os
import runpy
import sys
import traceback
from pathlib import Path


def _setup_environment():
    from core.paths import DATA_DIR
    # A windowed .exe has no console; keep a log for bug reports instead.
    if sys.stdout is None or sys.stderr is None:
        log = DATA_DIR / "jarvis.log"
        mode = "w" if log.exists() and log.stat().st_size > 2_000_000 else "a"
        stream = open(log, mode, encoding="utf-8", errors="replace", buffering=1)
        sys.stdout = sys.stdout or stream
        sys.stderr = sys.stderr or stream
    # Otherwise Playwright looks for browsers inside the temporary unpack folder.
    local = os.environ.get("LOCALAPPDATA")
    if local:
        os.environ.setdefault("PLAYWRIGHT_BROWSERS_PATH", str(Path(local) / "ms-playwright"))


def _selftest() -> int:
    """Import everything the app needs. Used to check a freshly built .exe."""
    import importlib
    modules = [
        "main", "ui", "dashboard.server", "core.updater", "core.update_ui",
        "google.genai", "sounddevice", "cv2", "mss", "numpy", "PIL.Image",
        "playwright.async_api", "uvicorn", "fastapi", "multipart", "cryptography.x509",
        "pptx", "docx", "PyPDF2", "pdfplumber", "pandas", "openpyxl", "pydub",
        "duckduckgo_search", "youtube_transcript_api", "qrcode", "send2trash",
        "pyautogui", "pyperclip", "psutil", "bs4",
    ]
    if sys.platform == "win32":
        modules += ["comtypes", "pycaw.pycaw", "win32com.client", "winsound"]
    failed = 0
    for name in modules:
        try:
            importlib.import_module(name)
        except BaseException as e:
            failed += 1
            print(f"FAIL {name}: {type(e).__name__}: {e}")
    from core.paths import RESOURCE_DIR
    for rel in ("core/prompt.txt", "dashboard/static/app.html",
                "dashboard/static/login.html", "config/jarvis.ico"):
        if not (RESOURCE_DIR / rel).is_file():
            failed += 1
            print(f"FAIL missing resource {rel}")
    print(f"selftest: {len(modules)} modules, {failed} failure(s)")
    return 1 if failed else 0


def main():
    multiprocessing.freeze_support()
    _setup_environment()
    args = sys.argv[1:]

    if args[:1] == ["--run-script"] and len(args) == 2:
        # Only Jarvis's own reminder scripts.
        script = Path(args[1]).resolve()
        if script.parent != (Path.home() / ".jarvis" / "reminders").resolve():
            sys.exit("refusing to run a script outside the reminders folder")
        runpy.run_path(str(script), run_name="__main__")
        return
    if args[:1] == ["--scheduled-game-update"]:
        from actions.game_updater import game_updater
        print(game_updater({"action": "update", "platform": "both"}))
        return
    if args[:1] == ["--install-browsers"]:
        from playwright.__main__ import main as playwright_cli
        sys.argv = ["playwright", "install", *args[1:]]
        playwright_cli()
        return
    if args[:1] == ["--selftest"]:
        sys.exit(_selftest())

    try:
        from core.paths import migrate_old_data
        from core import updater
        migrate_old_data()
        updater.cleanup()
        import main as app
        app.main()
    except Exception:
        traceback.print_exc()
        if sys.platform == "win32":
            import ctypes
            ctypes.windll.user32.MessageBoxW(
                None, f"Jarvis could not start:\n\n{traceback.format_exc()[-900:]}",
                "Jarvis", 0x10)
        sys.exit(1)


if __name__ == "__main__":
    main()
