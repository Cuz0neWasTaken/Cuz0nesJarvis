@echo off
setlocal
echo Building J.A.R.V.I.S (Rust release)...
cargo test --release || exit /b 1
cargo build --release || exit /b 1
if not exist dist mkdir dist
copy /Y target\release\Jarvis.exe dist\Jarvis.exe >nul
powershell -NoProfile -Command "Compress-Archive -Path src,assets,Cargo.toml,Cargo.lock,.github,RELEASE_NOTES.md,RELEASING.md,build.bat -DestinationPath dist\Jarvis-source.zip -Force"
echo Built dist\Jarvis.exe and dist\Jarvis-source.zip
