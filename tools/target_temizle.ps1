# Derle.bat calls this after a successful build: removes the build leftovers no longer in use.
#
# Cargo writes every compiled unit to target\<profile>\build\<crate>\<hash>\ and never removes
# an old <hash> when the code or the settings change, so the folder grows without end.
# Here cargo itself is asked (again, everything is up to date, so it takes seconds) which units
# this build used: --message-format=json lists every artifact with its path. Every other <hash>
# folder of the profiles this build used is deleted. The incremental cache cannot be matched to a
# unit, so its folders that this build did not write are deleted (a crate that changes later
# then compiles once without its cache).
#
# -Kip: hizli | ltosuz | tam (the Derle.bat option); -Basla: when the build started (file time).
param([string]$Kip = "hizli", [long]$Basla = 0)

$ErrorActionPreference = "Continue"
$target = Join-Path $PSScriptRoot "..\target" | Resolve-Path -ErrorAction SilentlyContinue
if (-not $target) { exit 0 }

# The commands Derle.bat ran, with the same arguments: cargo answers from its cache.
$runs = @(
    @("clippy", "--all-targets", "--message-format=json", "--", "-D", "warnings"),
    @("clippy", "--workspace", "--lib", "--bins", "--message-format=json", "--", "-D", "warnings",
      "-D", "clippy::unwrap_used", "-D", "clippy::expect_used", "-D", "clippy::panic", "-D", "clippy::unreachable"),
    @("test", "--no-run", "--message-format=json")
)
$profiles = @("debug")
switch ($Kip) {
    "hizli"  { $runs += , @("build", "-p", "pdftouch-iced", "--message-format=json") }
    "ltosuz" { $runs += , @("build", "--profile", "ltosuz", "-p", "pdftouch-iced", "--message-format=json"); $profiles += "ltosuz" }
    default  { $runs += , @("build", "--release", "--message-format=json"); $profiles += "release" }
}

$used = New-Object 'System.Collections.Generic.HashSet[string]'
foreach ($run in $runs) {
    $lines = & cargo @run 2>$null
    if ($LASTEXITCODE -ne 0) {
        Write-Output "Temizlik atlandi: cargo $($run[0]) basarisiz."
        exit 0
    }
    foreach ($line in $lines) {
        $text = $line.Replace("\\", "\").Replace("/", "\")
        foreach ($m in [regex]::Matches($text, '\\(debug|release|ltosuz)\\build\\([^\\"]+)\\([0-9a-f]{16})')) {
            [void]$used.Add(("{0}\{1}\{2}" -f $m.Groups[1].Value, $m.Groups[2].Value, $m.Groups[3].Value))
        }
    }
}
if ($used.Count -lt 100) {
    # far too few: something is wrong with the answer, delete nothing
    Write-Output "Temizlik atlandi: kullanilan birim listesi eksik ($($used.Count))."
    exit 0
}

$freed = 0L
$count = 0
foreach ($profile in $profiles) {
    $build = Join-Path $target "$profile\build"
    foreach ($crate in Get-ChildItem $build -Directory -ErrorAction SilentlyContinue) {
        # Examples and programs are reported at their copy (target\<profile>\examples, target\<profile>),
        # not at their unit folder: of each one's unit folders the two newest stay
        # (a program or an example can have two live builds: for `cargo test` and for `cargo build`)
        $groups = @{}
        foreach ($unit in Get-ChildItem $crate.FullName -Directory -ErrorAction SilentlyContinue) {
            if ($used.Contains("$profile\$($crate.Name)\$($unit.Name)")) { continue }
            $mark = Get-ChildItem (Join-Path $unit.FullName "fingerprint") -File -ErrorAction SilentlyContinue |
                Where-Object { $_.Extension -ne ".json" -and $_.Name -match '^(example|bin)-' } | Select-Object -First 1
            if ($mark) {
                if (-not $groups[$mark.Name]) { $groups[$mark.Name] = @() }
                $groups[$mark.Name] += , @{ Time = $mark.LastWriteTime; Name = $unit.Name }
            }
        }
        $keepExamples = @()
        foreach ($group in $groups.Values) {
            $keepExamples += @($group | Sort-Object { $_.Time } -Descending | Select-Object -First 2 | ForEach-Object { $_.Name })
        }
        foreach ($unit in Get-ChildItem $crate.FullName -Directory -ErrorAction SilentlyContinue) {
            if ($unit.Name -notmatch '^[0-9a-f]{16}$') { continue }
            if ($used.Contains("$profile\$($crate.Name)\$($unit.Name)")) { continue }
            if ($keepExamples -contains $unit.Name) { continue }
            $size = (Get-ChildItem $unit.FullName -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
            Remove-Item $unit.FullName -Recurse -Force -ErrorAction SilentlyContinue
            if (-not (Test-Path $unit.FullName)) { $freed += $size; $count++ }
        }
    }
    if ($Basla -gt 0) {
        $since = [DateTime]::FromFileTime($Basla)
        foreach ($dir in Get-ChildItem (Join-Path $target "$profile\incremental") -Directory -ErrorAction SilentlyContinue) {
            if ($dir.LastWriteTime -ge $since) { continue }
            $size = (Get-ChildItem $dir.FullName -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
            Remove-Item $dir.FullName -Recurse -Force -ErrorAction SilentlyContinue
            if (-not (Test-Path $dir.FullName)) { $freed += $size; $count++ }
        }
    }
}
Write-Output ("Temizlik: {0} eski klasor silindi, {1:N1} GB bosaldi." -f $count, ($freed / 1GB))
