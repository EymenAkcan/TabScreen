@echo off
rem Usage: run.bat [--monitor N] [--width 1280] [--height 800] [--fps 30] [--bitrate 16000000]
rem 1280x800 @ 30 fps varsayilan: tam panel, iki dilim. 720p tek dilim + olcekleme. 40 fps tavan.
setlocal
cd /d "%~dp0"
if not exist "target\release\tabscreen.exe" (
  echo target\release\tabscreen.exe yok, once build.bat calistir.
  exit /b 1
)
target\release\tabscreen.exe %*
endlocal
