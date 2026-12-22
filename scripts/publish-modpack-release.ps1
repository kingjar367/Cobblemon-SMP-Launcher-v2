param(
    [string]$ZipPath = 'C:\Users\admin\Downloads\modpack\Cobblemon SMP VinaMC-7.0.0.zip',
    [string]$Owner = 'kingjar367',
    [string]$Repository = 'Cobblemon-SMP-Launcher-v2',
    [string]$Tag = 'modpack-v7.0.0',
    [string]$ReleaseName = 'Cobblemon SMP 7.0.0'
)

$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

if (-not (Test-Path -LiteralPath $ZipPath -PathType Leaf)) {
    throw "Modpack ZIP not found: $ZipPath"
}

$file = Get-Item -LiteralPath $ZipPath
if ($file.Length -lt 1MB) {
    throw "ZIP file is unexpectedly small ($($file.Length) bytes); refusing to publish."
}

$assetName = 'Cobblemon-SMP-7.0.0.zip'
$sha256 = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
Write-Host "File:   $($file.FullName)"
Write-Host "Size:   $($file.Length) bytes"
Write-Host "SHA256: $sha256"
Write-Host "Repo:   https://github.com/$Owner/$Repository"
Write-Host "Tag:    $Tag"
Write-Host ''

$secureToken = Read-Host 'GitHub fine-grained PAT (Contents: Read and write; this repository only)' -AsSecureString
$ptr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secureToken)
try {
    $token = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr)
} finally {
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr)
}
if ([string]::IsNullOrWhiteSpace($token)) { throw 'GitHub token is empty.' }

$headers = @{
    Authorization = "Bearer $token"
    Accept = 'application/vnd.github+json'
    'X-GitHub-Api-Version' = '2022-11-28'
    'User-Agent' = 'Cobblemon-SMP-Launcher-ReleasePublisher'
}
$api = "https://api.github.com/repos/$Owner/$Repository"

try {
    $repoInfo = Invoke-RestMethod -Method Get -Uri $api -Headers $headers
    if ($repoInfo.private) { throw 'Repository is private; refusing to publish a public modpack release.' }

    $existing = $null
    try {
        $existing = Invoke-RestMethod -Method Get -Uri "$api/releases/tags/$Tag" -Headers $headers
    } catch {
        $statusCode = 0
        if ($_.Exception.Response -and $_.Exception.Response.StatusCode) {
            $statusCode = [int]$_.Exception.Response.StatusCode
        }
        if ($statusCode -ne 404) { throw }
        # A 404 here means the release tag does not exist yet, which is expected.
    }
    if ($existing) { throw "Tag/release '$Tag' already exists; refusing to overwrite or duplicate it." }

    $releaseBody = @{
        tag_name = $Tag
        target_commitish = 'main'
        name = $ReleaseName
        body = [string]::Join("`n", @(
            'Official Cobblemon SMP client modpack.'
            ''
            '- Minecraft: 1.21.1'
            '- Fabric Loader: 0.20.1'
            '- Distributed by Cobblemon SMP Launcher.'
            '- GitHub SHA-256 digest is verified by the launcher before installation.'
        ))
        draft = $true
        prerelease = $false
        generate_release_notes = $false
    } | ConvertTo-Json -Depth 5

    Write-Host 'Creating GitHub Release...'
    $release = Invoke-RestMethod -Method Post -Uri "$api/releases" -Headers $headers -ContentType 'application/json' -Body $releaseBody

    $uploadUri = "https://uploads.github.com/repos/$Owner/$Repository/releases/$($release.id)/assets?name=$([Uri]::EscapeDataString($assetName))"
    Write-Host 'Uploading ZIP to GitHub (about 192 MB)...'
    $uploaded = Invoke-RestMethod -Method Post -Uri $uploadUri -Headers $headers -ContentType 'application/zip' -InFile $ZipPath

    $verified = Invoke-RestMethod -Method Get -Uri "$api/releases/$($release.id)" -Headers $headers
    $asset = @($verified.assets | Where-Object { $_.name -eq $assetName }) | Select-Object -First 1
    if (-not $asset) { throw 'Uploaded asset is missing from the release.' }
    if ($asset.size -ne $file.Length) { throw "Asset size mismatch: GitHub=$($asset.size), local=$($file.Length)." }
    if (-not $asset.digest -or $asset.digest -notmatch '^sha256:') {
        throw 'GitHub did not return a SHA-256 asset digest. The launcher requires it; release is not considered complete.'
    }
    if ($asset.digest.ToLowerInvariant() -ne "sha256:$sha256") {
        throw "SHA-256 mismatch. Local=$sha256; GitHub=$($asset.digest)."
    }

    $publishBody = @{ draft = $false } | ConvertTo-Json
    $published = Invoke-RestMethod -Method Patch -Uri "$api/releases/$($release.id)" -Headers $headers -ContentType 'application/json' -Body $publishBody
    $latest = Invoke-RestMethod -Method Get -Uri "$api/releases/latest" -Headers $headers
    if ($latest.id -ne $release.id -or $latest.draft -or $latest.assets.Count -lt 1) {
        throw 'Release was published, but the latest-release endpoint did not return the expected release and asset.'
    }

    Write-Host ''
    Write-Host 'RELEASE PUBLISHED AND VERIFIED' -ForegroundColor Green
    Write-Host "Release: $($published.html_url)"
    Write-Host "Asset:   $($asset.browser_download_url)"
    Write-Host "Size:    $($asset.size) bytes"
    Write-Host "Digest:  $($asset.digest)"
} finally {
    $token = $null
    $headers = $null
    $secureToken = $null
}
