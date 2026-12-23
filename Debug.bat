@echo off
rem Ajanin gunluk denemesi: bicim + clippy + cokmeme denetimi + testler + debug exe
rem (target\debug\pdftouch.exe). Portable\ klasorune dokunmaz, programi kapatmaz ya da acmaz.
rem --denetim: yalnizca denetim ve testler (Tam-Derle.bat boyle cagirir).
setlocal
chcp 65001 >nul
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>&1
if errorlevel 1 (
    echo cargo bulunamadi. Rust'i rustup ile kurun.
    exit /b 1
)
for /f %%t in ('powershell -NoProfile -Command "(Get-Date).ToFileTime()"') do set "BASLA=%%t"

echo === Bicim denetimi ===
cargo fmt --check
if errorlevel 1 (
    echo Bicim bozuk. "cargo fmt" ile duzeltin.
    exit /b 1
)

echo === Clippy ===
cargo clippy --all-targets -- -D warnings
if errorlevel 1 (
    echo Clippy uyari verdi, derleme yapilmadi.
    exit /b 1
)

echo === Cokmeme denetimi ^(uretim kodunda unwrap/expect/panic yok^) ===
cargo clippy --workspace --lib --bins -- -D warnings -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::unreachable
if errorlevel 1 (
    echo Uretim kodunda unwrap/expect/panic var, derleme yapilmadi.
    exit /b 1
)

echo === Testler ===
cargo test
if errorlevel 1 (
    echo Testler basarisiz oldu, derleme yapilmadi.
    exit /b 1
)
if "%~1"=="--denetim" exit /b 0

echo === Debug exe ===
cargo build -p pdftouch-iced
if errorlevel 1 (
    echo Derleme basarisiz.
    exit /b 1
)
powershell -NoProfile -ExecutionPolicy Bypass -File "tools\target_temizle.ps1" -Kip debug -Basla %BASLA%
echo Hazir: %~dp0target\debug\pdftouch.exe
exit /b 0
