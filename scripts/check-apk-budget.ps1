<#
.SYNOPSIS
    Verifies RtMaga Android APK size budget compliance.
.DESCRIPTION
    Asserts:
      1. Total APK size <= 125 MB (131,072,000 bytes, aligned with build.gradle.kts)
      2. Zero *.gguf files bundled anywhere inside the APK
#>
[CmdletBinding()]
param(
    [string]$ApkPath
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName System.IO.Compression.FileSystem

$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot '..')
if ([string]::IsNullOrWhiteSpace($ApkPath)) {
    $candidates = @(
        (Join-Path $RepoRoot 'src-tauri\gen\android\app\build\outputs\apk\universal\release\app-universal-release.apk'),
        (Join-Path $RepoRoot 'src-tauri\gen\android\app\build\outputs\apk\arm64\release\app-arm64-release.apk'),
        (Join-Path $RepoRoot 'src-tauri\gen\android\app\build\outputs\apk\universal\debug\app-universal-debug.apk')
    )
    $found = $candidates | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    if (-not $found) {
        $discovered = Get-ChildItem -Path (Join-Path $RepoRoot 'src-tauri\gen\android\app\build\outputs\apk') -Filter '*.apk' -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($discovered) {
            $found = $discovered.FullName
        }
    }
    if (-not $found) {
        throw 'No APK found. Pass -ApkPath <path-to-apk>.'
    }
    $ApkPath = $found
}

if (-not (Test-Path -LiteralPath $ApkPath -PathType Leaf)) {
    throw "APK not found at '$ApkPath'."
}

$MaxApkBytes = 125L * 1024L * 1024L

$ApkSize = (Get-Item -LiteralPath $ApkPath).Length
$ApkMb = [Math]::Round($ApkSize / 1MB, 2)

$GgufEntries = New-Object System.Collections.Generic.List[string]

$Zip = [System.IO.Compression.ZipFile]::OpenRead($ApkPath)
try {
    foreach ($entry in $Zip.Entries) {
        $name = $entry.FullName.Replace('\', '/')
        $lower = $name.ToLowerInvariant()

        if ($lower.EndsWith('.gguf')) {
            $GgufEntries.Add($name)
        }
    }
} finally {
    $Zip.Dispose()
}

Write-Host "APK: $ApkPath"
Write-Host ("Total APK size     : {0:N0} B ({1} MB / 125 MB limit)" -f $ApkSize, $ApkMb)

$Failures = New-Object System.Collections.Generic.List[string]
if ($ApkSize -gt $MaxApkBytes) {
    $Failures.Add("APK size ($ApkSize B) exceeds 125 MB limit ($MaxApkBytes B).")
}
if ($GgufEntries.Count -gt 0) {
    $Failures.Add("Forbidden .gguf model weights bundled in APK: $($GgufEntries -join ', ').")
}

if ($Failures.Count -gt 0) {
    foreach ($f in $Failures) {
        Write-Error $f
    }
    exit 1
}

Write-Host '[PASS] APK budget check passed.'
exit 0
