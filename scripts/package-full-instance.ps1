param(
    [string]$InstancePath = (Join-Path $env:APPDATA '.CobblemonSMPLauncher\instances\cobblemon-smp'),
    [string]$OutputZipPath = '',
    [string]$Version = '7.0.6'
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

if (-not (Test-Path -LiteralPath $InstancePath -PathType Container)) {
    throw "Minecraft instance folder not found: $InstancePath"
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw 'Version must be numeric SemVer.' }

$root = (Resolve-Path -LiteralPath $InstancePath).Path.TrimEnd('\')
if ([string]::IsNullOrWhiteSpace($OutputZipPath)) {
    $OutputZipPath = Join-Path $env:LOCALAPPDATA "Temp\cobblemon-full\CobblemonSMP-Full-$Version.zip"
}
$output = [IO.Path]::GetFullPath($OutputZipPath)
if ($output.StartsWith($root + '\', [StringComparison]::OrdinalIgnoreCase)) {
    throw 'Output ZIP must be outside the source instance folder.'
}
if ([IO.Path]::GetFileName($output) -ne "CobblemonSMP-Full-$Version.zip") {
    throw "Output ZIP filename must be CobblemonSMP-Full-$Version.zip."
}

$files = @(Get-ChildItem -LiteralPath $root -File -Recurse -Force -ErrorAction Stop | Where-Object {
    $relative = $_.FullName.Substring($root.Length).TrimStart('\').Replace('\', '/')
    $parts = $relative.Split('/')
    if ($parts -contains '.cobblemon-smp-modpack-cache') { return $false }
    if ($relative -in @('.cobblemon-smp-pack-version', '.cobblemon-smp-managed-files.json')) { return $false }
    if ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "Refusing to package a symbolic link/reparse point: $relative"
    }
    if ($_.Name -match '(?i)(launcher_accounts\.json|accounts\.json|msa_credentials\.json|credentials\.json|auth\.json|_IAS_ACCOUNTS_DO_NOT_SEND_TO_ANYONE)') {
        throw "Possible account/session secret found; remove it before publishing: $relative"
    }
    return $true
})

if (-not ($files | Where-Object { $_.FullName.Substring($root.Length).TrimStart('\').Replace('\', '/') -match '^mods/.+\.jar$' })) {
    throw 'The instance does not contain any mods/*.jar files.'
}
foreach ($required in @('options.txt', 'servers.dat')) {
    if (-not (Test-Path -LiteralPath (Join-Path $root $required) -PathType Leaf)) {
        throw "Required full-instance file is missing: $required"
    }
}

$sourceBytes = ($files | Measure-Object -Property Length -Sum).Sum
if ($sourceBytes -gt 2GB) {
    throw "Source instance is larger than GitHub's 2 GiB release-asset limit ($([math]::Round($sourceBytes / 1GB, 2)) GiB)."
}

$outputDir = Split-Path -Parent $output
New-Item -ItemType Directory -Force -Path $outputDir | Out-Null
if (Test-Path -LiteralPath $output) { Remove-Item -LiteralPath $output -Force }

$stream = [IO.File]::Create($output)
$archive = [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Create, $false)
try {
    $index = 0
    foreach ($file in $files) {
        $relative = $file.FullName.Substring($root.Length).TrimStart('\').Replace('\', '/')
        $extension = $file.Extension.ToLowerInvariant()
        $compression = if ($extension -in @('.jar', '.zip', '.png', '.jpg', '.jpeg', '.webp', '.ogg', '.mp3', '.mp4', '.gz', '.xz')) {
            [IO.Compression.CompressionLevel]::NoCompression
        } else {
            [IO.Compression.CompressionLevel]::Optimal
        }
        $entry = $archive.CreateEntry($relative, $compression)
        $entry.LastWriteTime = $file.LastWriteTime
        $input = [IO.File]::OpenRead($file.FullName)
        $target = $entry.Open()
        try { $input.CopyTo($target) }
        finally { $target.Dispose(); $input.Dispose() }
        $index++
        if ($index % 100 -eq 0 -or $index -eq $files.Count) {
            Write-Progress -Activity 'Đóng gói toàn bộ Minecraft instance' -Status "$index / $($files.Count) tệp" -PercentComplete ([math]::Round($index * 100 / $files.Count))
        }
    }
} finally {
    $archive.Dispose()
}
Write-Progress -Activity 'Đóng gói toàn bộ Minecraft instance' -Completed

# Re-open the archive and read every entry to catch truncated data and CRC errors.
$verifyFile = [IO.File]::OpenRead($output)
$verify = [IO.Compression.ZipArchive]::new($verifyFile, [IO.Compression.ZipArchiveMode]::Read, $false)
try {
    $names = @($verify.Entries | ForEach-Object FullName)
    foreach ($required in @('options.txt', 'servers.dat')) {
        if ($required -notin $names) { throw "ZIP verification failed: $required is missing." }
    }
    if (-not ($names | Where-Object { $_ -match '^mods/.+\.jar$' })) { throw 'ZIP verification failed: no mods/*.jar entries.' }
    foreach ($entry in $verify.Entries) {
        $input = $entry.Open()
        try { $input.CopyTo([IO.Stream]::Null) }
        finally { $input.Dispose() }
    }
} finally {
    $verify.Dispose()
}

$zipFile = Get-Item -LiteralPath $output
if ($zipFile.Length -gt 2GB) { throw "Output ZIP exceeds GitHub's 2 GiB release-asset limit: $($zipFile.Length) bytes" }
$sha = (Get-FileHash -LiteralPath $output -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Host "FULL INSTANCE ZIP READY: $output" -ForegroundColor Green
Write-Host "Version: $Version"
Write-Host "Files: $($files.Count)"
Write-Host "Source size: $([math]::Round($sourceBytes / 1GB, 3)) GiB"
Write-Host "ZIP size: $([math]::Round($zipFile.Length / 1GB, 3)) GiB ($($zipFile.Length) bytes)"
Write-Host "SHA256: $sha"
