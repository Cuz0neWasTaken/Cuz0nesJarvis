"""Build dist/Jarvis.exe (run on Windows: python build.py)."""
import importlib.util
import os
import zipfile
from pathlib import Path

import PyInstaller.__main__

ROOT = Path(__file__).resolve().parent
os.chdir(ROOT)

args = ["launcher.py", "--name=Jarvis", "--onefile", "--windowed", "--noconfirm",
        "--clean", "--icon=config/jarvis.ico"]

# Only these read-only files. Never add all of config/ (it holds your API key).
for src, dest in (("core/prompt.txt", "core"), ("dashboard/static", "dashboard/static"),
                  ("config/jarvis.ico", "config")):
    args.append(f"--add-data={ROOT / src}{os.pathsep}{dest}")

for pkg in ("actions", "core", "dashboard", "memory", "config", "uvicorn", "theme"):
    args.append(f"--collect-submodules={pkg}")
for pkg in ("google.genai", "playwright", "duckduckgo_search", "ddgs", "youtube_transcript_api",
            "pptx", "docx", "_sounddevice_data", "pywinauto", "plyer"):
    if importlib.util.find_spec(pkg):
        args.append(f"--collect-all={pkg}")
for mod in ("main", "multipart", "winsound", "win32com.client", "pythoncom",
            "plyer.platforms.win.notification", "win10toast"):
    args.append(f"--hidden-import={mod}")
# Large and unused by the app.
for mod in ("torch", "kokoro", "faster_whisper", "vosk", "matplotlib", "tkinter.test"):
    args.append(f"--exclude-module={mod}")

PyInstaller.__main__.run(args)

# The zip that people running from source update from.
SKIP = {"dist", "build", "__pycache__", ".git", "certs", "uploads"}
SECRET = {"api_keys.json", "long_term.json"}
with zipfile.ZipFile(ROOT / "dist" / "Jarvis-source.zip", "w", zipfile.ZIP_DEFLATED) as z:
    for f in ROOT.rglob("*"):
        rel = f.relative_to(ROOT)
        if (f.is_file() and not SKIP & set(rel.parts) and f.name not in SECRET
                and f.suffix not in {".key", ".crt", ".log", ".spec", ".pyc"}):
            z.write(f, rel.as_posix())
print("Built dist/Jarvis.exe and dist/Jarvis-source.zip")
