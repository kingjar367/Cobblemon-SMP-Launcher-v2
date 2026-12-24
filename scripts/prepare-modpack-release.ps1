param(
    [Parameter(Mandatory = $true)][string]$SourceZipPath,
    [Parameter(Mandatory = $true)][string]$OutputZipPath,
    [Parameter(Mandatory = $true)][string]$ServerModsPath,
    [Parameter(Mandatory = $true)][string]$ServersDatPath,
    [string]$Version = '7.0.3'
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

foreach ($path in @($SourceZipPath, $ServersDatPath, $ServerModsPath)) {
    if (-not (Test-Path -LiteralPath $path)) { throw "Required input does not exist: $path" }
}
if ([IO.Path]::GetFullPath($SourceZipPath) -eq [IO.Path]::GetFullPath($OutputZipPath)) {
    throw 'Source and output ZIP paths must be different.'
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw 'Version must be numeric SemVer.' }

# Rebuild every entry into a fresh archive before editing it. Updating a copied
# ZIP preserves untouched compressed entries verbatim, including stale/bad CRC
# metadata from an upstream pack. A fresh Create archive recalculates each CRC.
$sourceArchive = [IO.Compression.ZipFile]::OpenRead($SourceZipPath)
$outputStream = [IO.File]::Create($OutputZipPath)
$rebuiltArchive = [IO.Compression.ZipArchive]::new($outputStream, [IO.Compression.ZipArchiveMode]::Create, $false)
try {
    foreach ($entry in $sourceArchive.Entries) {
        # This upstream entry is known-bad (two-byte payload 03 00, invalid CRC)
        # and is an empty config placeholder; the mod recreates its default.
        if ($entry.FullName -eq 'overrides/config/more_cobblemon_tweaks.json') { continue }
        $newEntry = $rebuiltArchive.CreateEntry($entry.FullName, [IO.Compression.CompressionLevel]::Optimal)
        $newEntry.LastWriteTime = $entry.LastWriteTime
        $newEntry.ExternalAttributes = $entry.ExternalAttributes
        if (-not $entry.FullName.EndsWith('/')) {
            $input = $entry.Open()
            $output = $newEntry.Open()
            try { $input.CopyTo($output) }
            finally { $output.Dispose(); $input.Dispose() }
        }
    }
} finally {
    $rebuiltArchive.Dispose()
    $sourceArchive.Dispose()
}
$zip = [IO.Compression.ZipFile]::Open($OutputZipPath, [IO.Compression.ZipArchiveMode]::Update)

function Get-ZipEntryBytes([IO.Compression.ZipArchive]$Archive, [string]$Name) {
    $entry = $Archive.GetEntry($Name)
    if (-not $entry) { throw "ZIP entry not found: $Name" }
    $stream = $entry.Open()
    $memory = [IO.MemoryStream]::new()
    try { $stream.CopyTo($memory); return ,$memory.ToArray() }
    finally { $stream.Dispose(); $memory.Dispose() }
}

function Set-ZipEntryBytes([IO.Compression.ZipArchive]$Archive, [string]$Name, [byte[]]$Bytes) {
    $old = $Archive.GetEntry($Name)
    if ($old) { $old.Delete() }
    $entry = $Archive.CreateEntry($Name, [IO.Compression.CompressionLevel]::Optimal)
    $stream = $entry.Open()
    try { $stream.Write($Bytes, 0, $Bytes.Length) }
    finally { $stream.Dispose() }
}

function Remove-ZipEntry([IO.Compression.ZipArchive]$Archive, [string]$Name) {
    $entry = $Archive.GetEntry($Name)
    if ($entry) { $entry.Delete() }
}

function Update-NestedZipText([byte[]]$Bytes, [string]$EntryName, [scriptblock]$Transform) {
    $input = [IO.MemoryStream]::new($Bytes)
    $output = [IO.MemoryStream]::new()
    $source = [IO.Compression.ZipArchive]::new($input, [IO.Compression.ZipArchiveMode]::Read, $true)
    $target = [IO.Compression.ZipArchive]::new($output, [IO.Compression.ZipArchiveMode]::Create, $true)
    try {
        foreach ($entry in $source.Entries) {
            $newEntry = $target.CreateEntry($entry.FullName, [IO.Compression.CompressionLevel]::Optimal)
            $outStream = $newEntry.Open()
            $inStream = $entry.Open()
            try {
                if ($entry.FullName -eq $EntryName) {
                    $reader = [IO.StreamReader]::new($inStream, [Text.Encoding]::UTF8, $true)
                    try { $text = $reader.ReadToEnd() } finally { $reader.Dispose() }
                    $text = & $Transform $text
                    $data = [Text.Encoding]::UTF8.GetBytes($text)
                    $outStream.Write($data, 0, $data.Length)
                } else {
                    $inStream.CopyTo($outStream)
                }
            } finally { $inStream.Dispose(); $outStream.Dispose() }
        }
        if (-not ($source.Entries | Where-Object FullName -eq $EntryName)) {
            throw "Nested ZIP entry not found: $EntryName"
        }
    } finally { $target.Dispose(); $source.Dispose(); $input.Dispose() }
    return ,$output.ToArray()
}

try {
    $manifestBytes = Get-ZipEntryBytes $zip 'manifest.json'
    $manifest = [Text.Encoding]::UTF8.GetString($manifestBytes) | ConvertFrom-Json
    if ($manifest.minecraft.version -ne '1.21.1') { throw 'Source pack is not Minecraft 1.21.1.' }
    if ($manifest.minecraft.modLoaders.id -notcontains 'fabric-0.20.1') { throw 'Source pack loader is not Fabric 0.20.1.' }
    $before = @($manifest.files).Count
    $manifest.files = @($manifest.files | Where-Object { $_.projectID -notin @(1037611, 1380888) })
    if (@($manifest.files).Count -ne ($before - 2)) { throw 'Expected exactly two CurseForge dependencies (Cobbleloots and Quick Pack) to be replaced.' }
    $manifest.version = $Version
    $manifestJson = $manifest | ConvertTo-Json -Depth 30
    Set-ZipEntryBytes $zip 'manifest.json' ([Text.Encoding]::UTF8.GetBytes($manifestJson))

    foreach ($name in @('vinamc-coin-gui-1.0.0.jar', 'vinamc-coin-ui-1.0.0.jar')) {
        Remove-ZipEntry $zip "overrides/mods/$name"
    }
    # CobbleAuction is intentionally disabled on the server; do not ship its client JAR.
    Remove-ZipEntry $zip 'overrides/mods/cobbleauction-1.0.0.jar'

    $keysPath = 'overrides/mods/vinamc-premium-keys-client-0.1.0.jar'
    $keysBytes = Get-ZipEntryBytes $zip $keysPath
    $keysBytes = Update-NestedZipText $keysBytes 'fabric.mod.json' {
        param($text)
        $metadata = $text | ConvertFrom-Json
        $metadata.name = 'Cobblemon SMP Premium Keys (Assets)'
        $metadata.description = 'Client-side item models and textures for Cobblemon SMP premium crate keys.'
        return ($metadata | ConvertTo-Json -Depth 20 -Compress)
    }
    Set-ZipEntryBytes $zip $keysPath $keysBytes

    $oldPackPath = 'overrides/resourcepacks/VinaMC-Premium-Keys-1.21.1.zip'
    $newPackPath = 'overrides/resourcepacks/Cobblemon-SMP-Premium-Keys-1.21.1.zip'
    $resourcePack = Get-ZipEntryBytes $zip $oldPackPath
    $resourcePack = Update-NestedZipText $resourcePack 'pack.mcmeta' {
        param($text)
        $metadata = $text | ConvertFrom-Json
        $metadata.pack.description = 'Cobblemon SMP Premium Crate Keys'
        return ($metadata | ConvertTo-Json -Depth 10 -Compress)
    }
    Remove-ZipEntry $zip $oldPackPath
    Set-ZipEntryBytes $zip $newPackPath $resourcePack

    $options = [Text.Encoding]::UTF8.GetString((Get-ZipEntryBytes $zip 'overrides/options.txt'))
    $options = $options.Replace('file/VinaMC-Premium-Keys-1.21.1.zip', 'file/Cobblemon-SMP-Premium-Keys-1.21.1.zip')
    Set-ZipEntryBytes $zip 'overrides/options.txt' ([Text.Encoding]::UTF8.GetBytes($options))

    $serverList = [IO.File]::ReadAllBytes($ServersDatPath)
    if ($serverList.Length -lt 10 -or $serverList[0] -ne 10) { throw 'Provided servers.dat is not an uncompressed NBT root compound.' }
    $serverListText = [Text.Encoding]::UTF8.GetString($serverList)
    if (-not $serverListText.Contains('play.mineclubvn.com')) { throw 'Provided servers.dat does not contain play.mineclubvn.com.' }
    if ($serverListText.Contains('r9-2.ivnbyte.com:23043')) { throw 'Provided servers.dat still contains the retired fallback IP.' }
    Set-ZipEntryBytes $zip 'overrides/servers.dat' $serverList

    foreach ($name in @(
        'cobbleloots-fabric-1.21.1-2.5.0-alpha.2-dragonfyre.1.jar',
        'quick-pack-fabric-1.5.1+1.21.1.jar'
    )) {
        $source = Join-Path $ServerModsPath $name
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) { throw "Server-compatible mod is missing: $source" }
        Set-ZipEntryBytes $zip "overrides/mods/$name" ([IO.File]::ReadAllBytes($source))
    }
} finally {
    $zip.Dispose()
}

# Re-open and read every entry so malformed ZIP data is caught before publishing.
$verify = [IO.Compression.ZipFile]::OpenRead($OutputZipPath)
try {
    foreach ($entry in $verify.Entries) {
        $stream = $entry.Open()
        try { $stream.CopyTo([IO.Stream]::Null) } finally { $stream.Dispose() }
    }
    $names = @($verify.Entries | ForEach-Object FullName)
    foreach ($required in @(
        'overrides/servers.dat',
        'overrides/mods/cobbleloots-fabric-1.21.1-2.5.0-alpha.2-dragonfyre.1.jar',
        'overrides/mods/quick-pack-fabric-1.5.1+1.21.1.jar',
        'overrides/mods/vinamc-premium-keys-client-0.1.0.jar',
        'overrides/resourcepacks/Cobblemon-SMP-Premium-Keys-1.21.1.zip'
    )) { if ($required -notin $names) { throw "Prepared pack is missing required entry: $required" } }
    if ($names -contains 'overrides/mods/vinamc-coin-gui-1.0.0.jar' -or $names -contains 'overrides/mods/vinamc-coin-ui-1.0.0.jar' -or $names -contains 'overrides/mods/cobbleauction-1.0.0.jar') {
        throw 'Disabled or retired client mods were not removed.'
    }
} finally { $verify.Dispose() }

$file = Get-Item -LiteralPath $OutputZipPath
$sha = (Get-FileHash -LiteralPath $OutputZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Host "PACK PREPARED: $($file.FullName)"
Write-Host "VERSION: $Version"
Write-Host "SIZE: $($file.Length) bytes"
Write-Host "SHA256: $sha"
