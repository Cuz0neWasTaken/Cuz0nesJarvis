@echo off
cd /d "%~dp0"
python -m pip install -r requirements-build.txt || goto :fail
python build.py || goto :fail
echo.
echo Done: dist\Jarvis.exe
pause
exit /b 0
:fail
echo Build failed - see the messages above.
pause
exit /b 1
