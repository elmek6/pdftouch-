@echo off
rem Bicim denetimi + clippy + testler; gecerse release derlemesi yapilir.
rem Arayuz (Yol B) geldiginde exe uretilir, kisayollar yenilenir ve program acilir.
chcp 65001 >nul
cd /d "%~dp0"

if not exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    echo cargo bulunamadi: "%USERPROFILE%\.cargo\bin\cargo.exe"
    echo Rust kurulu degil ya da baska bir yerde. rustup ile kurun.
    goto :dur
)
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
set "EXE=%~dp0target\release\pdftouch.exe"

rem Acik PDFTouch'u duzgunce kapat (kaydedilmemis belge varsa program sorar), 60 sn bekle.
if exist "%EXE%" (
    call :running
    if not errorlevel 1 (
        echo PDFTouch kapatiliyor ^(kaydedilmemis belge varsa programdaki soruyu yanitlayin^)...
        taskkill /IM pdftouch.exe >nul 2>&1
        for /L %%i in (1,1,60) do (
            call :running
            if errorlevel 1 goto :derle
            ping -n 2 127.0.0.1 >nul
        )
        echo PDFTouch kapanmadi. Programi kapatip Derle'yi yeniden calistirin.
        goto :dur
    )
)

:derle
echo === Bicim denetimi ===
cargo fmt --check
if errorlevel 1 (
    echo.
    echo Bicim bozuk. "cargo fmt" ile duzeltin.
    goto :dur
)

echo === Clippy ===
cargo clippy --all-targets -- -D warnings
if errorlevel 1 (
    echo.
    echo Clippy uyari verdi, derleme yapilmadi.
    goto :dur
)

echo === Cokmeme denetimi ^(uretim kodunda unwrap/expect/panic yok^) ===
cargo clippy --workspace --lib --bins -- -D warnings -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::unreachable
if errorlevel 1 (
    echo.
    echo Uretim kodunda unwrap/expect/panic var, derleme yapilmadi.
    goto :dur
)

echo === Testler ===
cargo test
if errorlevel 1 (
    echo.
    echo Testler basarisiz oldu, derleme yapilmadi.
    goto :dur
)

echo.
echo === Release derlemesi ===
cargo build --release
if errorlevel 1 (
    echo.
    echo Derleme basarisiz.
    goto :dur
)

if not exist "%EXE%" (
    echo.
    echo Her sey yesil. Henuz bir program yok: arayuz Yol B'de yazilacak,
    echo simdilik yalnizca cekirdek kutuphane derleniyor. Ayrinti: docs\RUST_GECIS.md
    goto :bitti
)

rem pdfium.dll exe'nin yaninda olmali (pdfium-render dinamik baglanir).
if exist "%~dp0vendor\pdfium.dll" copy /Y "%~dp0vendor\pdfium.dll" "%~dp0target\release\pdfium.dll" >nul
if not exist "%~dp0target\release\pdfium.dll" echo UYARI: pdfium.dll yok, program PDF acamaz.

rem Dagitim klasoru: target\dist\PDFTouch = exe + pdfium.dll + ucuncu taraf lisanslari (tasinabilir, kurulum yok).
set "DIST=%~dp0target\dist\PDFTouch"
if exist "%DIST%" rmdir /S /Q "%DIST%"
mkdir "%DIST%" >nul 2>&1
copy /Y "%EXE%" "%DIST%\pdftouch.exe" >nul
if exist "%~dp0target\release\pdfium.dll" copy /Y "%~dp0target\release\pdfium.dll" "%DIST%\pdfium.dll" >nul
if exist "%~dp0vendor\BUILD_LICENSES" xcopy /E /I /Q /Y "%~dp0vendor\BUILD_LICENSES" "%DIST%\LICENSES" >nul
if exist "%~dp0assets\icons\LICENSE.txt" copy /Y "%~dp0assets\icons\LICENSE.txt" "%DIST%\LICENSES\icons-LICENSE.txt" >nul
powershell -NoProfile -Command "$m = Get-ChildItem '%DIST%' -Recurse -File | Measure-Object Length -Sum; '{0} dosya, {1:N1} MB' -f $m.Count, ($m.Sum / 1MB)" > "%DIST%\..\boyut.txt"
set /p BOYUT=<"%DIST%\..\boyut.txt"
echo Dagitim klasoru: %DIST% ^(%BOYUT%^)

rem Masaustu ve kokteki PDFTouch kisayolu yeni exe'yi acsin, kokte Derle kisayolu olsun.
powershell -NoProfile -Command "$s = New-Object -ComObject WScript.Shell; $exe = '%EXE%'; $desk = [Environment]::GetFolderPath('Desktop'); foreach ($p in @((Join-Path $desk 'PDF Touch+.lnk'), '%~dp0PDF Touch+.lnk')) { $l = $s.CreateShortcut($p); $l.TargetPath = $exe; $l.WorkingDirectory = Split-Path $exe; $l.IconLocation = $exe + ',0'; $l.Save() }; $l = $s.CreateShortcut('%~dp0Derle.lnk'); $l.TargetPath = '%~dp0Derle.bat'; $l.WorkingDirectory = '%~dp0'; $l.Save()"

echo.
echo Hazir: %EXE%  ^(yeni surum aciliyor^)
start "" "%EXE%"
ping -n 6 127.0.0.1 >nul
exit /b 0

:running
tasklist /FI "IMAGENAME eq pdftouch.exe" | "%SystemRoot%\System32\find.exe" /I "pdftouch.exe" >nul
if errorlevel 1 exit /b 1
exit /b 0

:bitti
echo.
echo Pencereyi kapatmak icin bir tusa basin...
pause >nul
exit /b 0

:dur
echo.
echo Pencereyi kapatmak icin bir tusa basin...
pause >nul
exit /b 1
