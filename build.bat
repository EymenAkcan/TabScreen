@echo off
rem Builds a release binary. nasm is bundled in tools/ and gives OpenH264 a
rem ~3x faster encoder path, so put it on PATH before cargo runs.
rem The result is copied next to this file as tabscreen.exe (single file, no DLLs).
setlocal
set PATH=%~dp0tools\nasm-2.16.03;%PATH%
cargo build --release || exit /b 1
copy /y "%~dp0target\release\tabscreen.exe" "%~dp0tabscreen.exe" >nul
echo.
echo Built: %~dp0tabscreen.exe
endlocal
