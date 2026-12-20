@echo off
rem Konsolun QuickEdit kipi kapali yeni pencerede yeniden basla: QuickEdit acikken pencereye
rem tiklamak onu "Select" kipine alir ve cikti yazan her sureci (cargo) bir tusa basilana kadar
rem dondurur. Ayar pencere acilirken okunur, calisan pencerede degistirilemez; o yuzden bu
rem pencerenin basligina ozel anahtar (HKCU\Console\<baslik>) yazilir, genel ayara dokunulmaz.
rem Kipler: --hizli = release yok, debug exe acilir; --ltosuz = LTO'suz release (target\ltosuz);
rem arguman yoksa tam derleme (LTO + dagitim klasoru). Cift tiklaninca 15 sn'lik secim sorulur,
rem yanit gelmezse tam derleme secilir (tus beklemede takilmaz). Ajan --qe ile cagirir, soru cikmaz.
set "KIP="
if "%~1"=="--hizli" set "KIP=hizli"
if "%~2"=="--hizli" set "KIP=hizli"
if "%~1"=="--ltosuz" set "KIP=ltosuz"
if "%~2"=="--ltosuz" set "KIP=ltosuz"
if not "%~1"=="--qe" (
    set "SECIM=%*"
    if "%~1"=="" (
        echo PDF Touch+ derleme:
        echo   1 = Gunluk     ^(testler + debug exe, en hizli^)
        echo   2 = Release, LTO kapali ^(daha kisa, exe biraz yavas/buyuk^)
        echo   3 = Tam        ^(LTO + dagitim klasoru; asama bitince bu^)
        choice /C 123 /T 15 /D 3 /N /M "Seciminiz [1/2/3, 15 sn sonra 3]: "
        if errorlevel 3 (set "SECIM=") else if errorlevel 2 (set "SECIM=--ltosuz") else set "SECIM=--hizli"
    )
    reg add "HKCU\Console\PDF Touch+ Derle" /v QuickEdit /t REG_DWORD /d 0 /f >nul 2>&1
    call start "PDF Touch+ Derle" cmd /c ""%~f0" --qe %%SECIM%%"
    exit /b 0
)
rem Bicim denetimi + clippy + testler; gecerse release derlemesi, dagitim klasoru,
rem kisayollar ve program acilir. Hicbir yerde tus beklenmez.
chcp 65001 >nul
cd /d "%~dp0"

if not exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    echo cargo bulunamadi: "%USERPROFILE%\.cargo\bin\cargo.exe"
    echo Rust kurulu degil ya da baska bir yerde. rustup ile kurun.
    goto :dur
)
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
set "EXE=%~dp0target\release\pdftouch.exe"

if "%KIP%"=="hizli" set "EXE=%~dp0target\debug\pdftouch.exe"
if "%KIP%"=="ltosuz" set "EXE=%~dp0target\ltosuz\pdftouch.exe"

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
rem Derlemenin baslama zamani: sonda bu derlemenin yazmadigi artimli onbellek silinir.
for /f %%t in ('powershell -NoProfile -Command "(Get-Date).ToFileTime()"') do set "BASLA=%%t"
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

if "%KIP%"=="hizli" goto :hizli
if "%KIP%"=="ltosuz" goto :ltosuz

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
    echo Derleme bitti ama program yok: "%EXE%"
    goto :dur
)

rem pdfium.dll exe'nin yaninda olmali (pdfium-render dinamik baglanir).
if exist "%~dp0vendor\pdfium.dll" copy /Y "%~dp0vendor\pdfium.dll" "%~dp0target\release\pdfium.dll" >nul
if not exist "%~dp0target\release\pdfium.dll" echo UYARI: pdfium.dll yok, program PDF acamaz.

rem Dagitim klasoru: target\dist\PDFTouch = exe + pdfium.dll + ucuncu taraf lisanslari (tasinabilir, kurulum yok).
set "DIST=%~dp0target\dist\PDFTouch"
if exist "%DIST%" rmdir /S /Q "%DIST%"
mkdir "%DIST%" >nul 2>&1
copy /Y "%EXE%" "%DIST%\pdftouch.exe" >nul
rem MCP sunucusu da dagitimda (Claude Code / tarayici ajani buna baglanir).
if exist "%~dp0target\release\pdftouch-mcp.exe" copy /Y "%~dp0target\release\pdftouch-mcp.exe" "%DIST%\pdftouch-mcp.exe" >nul
if exist "%~dp0target\release\pdfium.dll" copy /Y "%~dp0target\release\pdfium.dll" "%DIST%\pdfium.dll" >nul
if exist "%~dp0vendor\BUILD_LICENSES" xcopy /E /I /Q /Y "%~dp0vendor\BUILD_LICENSES" "%DIST%\LICENSES" >nul
if exist "%~dp0assets\icons\LICENSE.txt" copy /Y "%~dp0assets\icons\LICENSE.txt" "%DIST%\LICENSES\icons-LICENSE.txt" >nul
powershell -NoProfile -Command "$m = Get-ChildItem '%DIST%' -Recurse -File | Measure-Object Length -Sum; '{0} dosya, {1:N1} MB' -f $m.Count, ($m.Sum / 1MB)" > "%DIST%\..\boyut.txt"
set /p BOYUT=<"%DIST%\..\boyut.txt"
echo Dagitim klasoru: %DIST% ^(%BOYUT%^)

rem Masaustu ve kokteki PDFTouch kisayolu yeni exe'yi acsin, kokte Derle ve Derle hizli kisayolu olsun.
powershell -NoProfile -Command "$s = New-Object -ComObject WScript.Shell; $exe = '%EXE%'; $desk = [Environment]::GetFolderPath('Desktop'); foreach ($p in @((Join-Path $desk 'PDF Touch+.lnk'), '%~dp0PDF Touch+.lnk')) { $l = $s.CreateShortcut($p); $l.TargetPath = $exe; $l.WorkingDirectory = Split-Path $exe; $l.IconLocation = $exe + ',0'; $l.Save() }; $l = $s.CreateShortcut('%~dp0Derle.lnk'); $l.TargetPath = '%~dp0Derle.bat'; $l.WorkingDirectory = '%~dp0'; $l.Save(); $l = $s.CreateShortcut('%~dp0Derle hizli.lnk'); $l.TargetPath = '%~dp0Derle.bat'; $l.Arguments = '--hizli'; $l.WorkingDirectory = '%~dp0'; $l.Save()"
goto :ac

rem LTO'suz release: ayri profil (Cargo.toml [profile.ltosuz]) ayri klasore derler, tam
rem release'in onbellegini bozmaz. Dagitim klasoru yalnizca tam derlemede guncellenir.
:ltosuz
echo.
echo === Release, LTO kapali ^(dagitim atlandi^) ===
cargo build --profile ltosuz -p pdftouch-iced -p pdftouch-mcp
if errorlevel 1 (
    echo.
    echo Derleme basarisiz.
    goto :dur
)
if exist "%~dp0vendor\pdfium.dll" copy /Y "%~dp0vendor\pdfium.dll" "%~dp0target\ltosuz\pdfium.dll" >nul
if not exist "%~dp0target\ltosuz\pdfium.dll" echo UYARI: pdfium.dll yok, program PDF acamaz.
goto :ac

rem Hizli: testler debug exe'yi zaten derledi; eksik kalirsa bu adim yalnizca onu baglar.
rem pdftouch-mcp.exe de derlenir: eski bir MCP exe'si yeni araclari gostermez (M-8, ocr_image).
:hizli
echo.
echo === Hizli: debug derlemesi ^(release ve dagitim atlandi^) ===
cargo build -p pdftouch-iced -p pdftouch-mcp
if errorlevel 1 (
    echo.
    echo Derleme basarisiz.
    goto :dur
)
if exist "%~dp0vendor\pdfium.dll" copy /Y "%~dp0vendor\pdfium.dll" "%~dp0target\debug\pdfium.dll" >nul
if not exist "%~dp0target\debug\pdfium.dll" echo UYARI: pdfium.dll yok, program PDF acamaz.

:ac
rem Isi biten derleme artiklarini sil: bu derlemenin kullanmadigi her birim (tools\target_temizle.ps1).
echo.
echo === Eski derleme artiklari siliniyor ===
if "%KIP%"=="" (set "TKIP=tam") else set "TKIP=%KIP%"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0tools\target_temizle.ps1" -Kip %TKIP% -Basla %BASLA%

echo.
echo Hazir: %EXE%  ^(yeni surum aciliyor^)
start "" "%EXE%"
ping -n 6 127.0.0.1 >nul
exit /b 0

:running
tasklist /FI "IMAGENAME eq pdftouch.exe" | "%SystemRoot%\System32\find.exe" /I "pdftouch.exe" >nul
if errorlevel 1 exit /b 1
exit /b 0

rem Hata: tus beklenmez; mesaj okunabilsin diye pencere 30 sn acik kalir, sonra kendiliginden kapanir.
:dur
echo.
echo Pencere 30 sn sonra kendiliginden kapanacak.
ping -n 31 127.0.0.1 >nul
exit /b 1
