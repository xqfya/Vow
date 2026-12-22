@echo off
rem Builds vow.exe: first the compiler in Rust, then the one in Vow with it.
cd /d "%~dp0"
cargo build --release && target\release\vow.exe build compiler/main.vow -o vow.exe
if errorlevel 1 (
    echo.
    echo Could not build. Vow needs Rust and GCC or Clang; see README.md.
    pause
    exit /b 1
)
