@echo off
rem Cift tiklanir: denetim + testler + tam release. Tek cikti: Portable\ (exe + pdfium.dll + lisanslar);
rem bu klasor oldugu gibi baska bir yere ya da bilgisayara kopyalaninca calisir.
rem Hicbir yerde tus beklenmez. Ajan --qe ile cagirir: yeni pencere yok, sonda program acilmaz.
rem QuickEdit kapali yeni pencere: QuickEdit acikken pencereye tiklamak cikti yazan her sureci
rem (cargo) bir tusa basilana kadar dondurur. Ayar yalnizca bu pencere basligi icin yazilir.
if not "%~1"=="--qe" if not "%~1"=="--pencere" (
    reg add "HKCU\Console\PDF Touch+ Derle" /v QuickEdit /t REG_DWORD /d 0 /f >nul 2>&1
    start "PDF Touch+ Derle" cmd /c ""%~f0" --pencere"
    exit /b 0
)
chcp 65001 >nul
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
set "PORT=%~dp0Portable"
for /f %%t in ('powershell -NoProfile -Command "(Get-Date).ToFileTime()"') do set "BASLA=%%t"

rem vendor\ git'e girmez: baska bilgisayarda pdfium.dll eksik ya da eski kalabilir, o zaman
rem sayfalar bembeyaz acilir. Beklenen surum Cargo.toml'daki pdfium_NNNN ozelligidir.
powershell -NoProfile -Command "$w = [int][regex]::Match((Get-Content -Raw 'crates\pdftouch-pdfium\Cargo.toml'), 'pdfium_(\d+)').Groups[1].Value; $f = Get-Item 'vendor\pdfium.dll' -ErrorAction SilentlyContinue; if (-not $f) { Write-Output ('vendor\pdfium.dll yok (gereken surum: ' + $w + ').'); exit 1 }; if ($f.VersionInfo.FileBuildPart -lt $w) { Write-Output ('vendor\pdfium.dll eski: ' + $f.VersionInfo.FileBuildPart + ', gereken: ' + $w + '.'); exit 1 }"
if errorlevel 1 (
    echo Bu dosya olmadan sayfalar bos gorunur. Dogru pdfium.dll'i vendor klasorune koyup yeniden calistirin.
    goto :dur
)

rem Acik programi duzgunce kapat (kaydedilmemis belge varsa program sorar), 60 sn bekle.
call :running
if errorlevel 1 goto :derle
echo PDFTouch kapatiliyor ^(kaydedilmemis belge varsa programdaki soruyu yanitlayin^)...
taskkill /IM pdftouch.exe >nul 2>&1
for /L %%i in (1,1,60) do (
    call :running
    if errorlevel 1 goto :derle
    ping -n 2 127.0.0.1 >nul
)
echo PDFTouch kapanmadi. Programi kapatip Tam-Derle'yi yeniden calistirin.
goto :dur

:derle
call "%~dp0Debug.bat" --denetim
if errorlevel 1 goto :dur

echo.
echo === Release derlemesi ===
rem crt-static: exe, Visual C++ calisma kitapligi kurulu olmayan bilgisayarda da acilir.
cargo rustc --release -p pdftouch-iced --bin pdftouch -- -C target-feature=+crt-static
if errorlevel 1 (
    echo.
    echo Derleme basarisiz.
    goto :dur
)

echo.
echo === Portable klasoru ===
if not exist "%PORT%\LICENSES" mkdir "%PORT%\LICENSES"
copy /Y "target\release\pdftouch.exe" "%PORT%\pdftouch.exe" >nul
if errorlevel 1 (
    echo Portable\pdftouch.exe yazilamadi ^(program acik mi?^).
    goto :dur
)
copy /Y "vendor\pdfium.dll" "%PORT%\pdfium.dll" >nul
if errorlevel 1 (
    echo Portable\pdfium.dll yazilamadi.
    goto :dur
)
if exist "vendor\BUILD_LICENSES" xcopy /E /I /Q /Y "vendor\BUILD_LICENSES" "%PORT%\LICENSES" >nul
copy /Y "assets\icons\LICENSE.txt" "%PORT%\LICENSES\icons-LICENSE.txt" >nul

rem Masaustu ve kokteki PDF Touch+ kisayolu bu klasordeki exe'yi acar.
powershell -NoProfile -Command "$s = New-Object -ComObject WScript.Shell; $exe = '%PORT%\pdftouch.exe'; foreach ($p in @((Join-Path ([Environment]::GetFolderPath('Desktop')) 'PDF Touch+.lnk'), '%~dp0PDF Touch+.lnk')) { $l = $s.CreateShortcut($p); $l.TargetPath = $exe; $l.WorkingDirectory = Split-Path $exe; $l.IconLocation = $exe + ',0'; $l.Save() }"

echo.
echo === Eski derleme artiklari siliniyor ===
powershell -NoProfile -ExecutionPolicy Bypass -File "tools\target_temizle.ps1" -Kip tam -Basla %BASLA%
rem Calistirilacak tek kopya Portable'dadir.
del /Q "target\release\pdftouch.exe" >nul 2>&1

echo.
echo Hazir: %PORT%
if "%~1"=="--qe" exit /b 0
start "" "%PORT%\pdftouch.exe"
ping -n 6 127.0.0.1 >nul
exit /b 0

:running
tasklist /FI "IMAGENAME eq pdftouch.exe" | "%SystemRoot%\System32\find.exe" /I "pdftouch.exe" >nul
if errorlevel 1 exit /b 1
exit /b 0

rem Hata: tus beklenmez; mesaj okunabilsin diye pencere 30 sn acik kalir, sonra kendiliginden kapanir.
:dur
if "%~1"=="--qe" exit /b 1
echo.
echo Pencere 30 sn sonra kendiliginden kapanacak.
ping -n 31 127.0.0.1 >nul
exit /b 1
