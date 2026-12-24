param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$BundleDir = 'D:\CobblemonSMP-CargoTarget\release\bundle\nsis',
    [string]$Owner = 'kingjar367',
    [string]$Repository = 'Cobblemon-SMP-Launcher-v2',
    [string]$Branch = 'main',
    [string]$Notes = 'Cobblemon SMP Launcher update.'
)
$ErrorActionPreference = 'Stop'
if ($Version -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$') { throw 'Version must be SemVer.' }
$config = Get-Content 'src-tauri\tauri.conf.json' -Raw | ConvertFrom-Json
if ($config.version -ne $Version) { throw 'Version does not match tauri.conf.json.' }
$installer = Get-ChildItem -LiteralPath $BundleDir -Filter "*$Version*setup.exe" -File | Select-Object -First 1
if (-not $installer) { throw 'NSIS setup.exe not found.' }
$assetNamePattern = "$([regex]::Escape($Version)).*x64-setup\.exe$"
$signaturePath = "$($installer.FullName).sig"
if (-not (Test-Path -LiteralPath $signaturePath)) { throw 'Missing NSIS updater signature; refusing to publish unsigned update.' }
$signature = (Get-Content -LiteralPath $signaturePath -Raw).Trim()
$ghPath = (Get-Command gh.exe -ErrorAction SilentlyContinue).Source
if (-not $ghPath) {
    $portableGh = 'C:\Users\admin\AppData\Local\Programs\GitHubCLI\bin\gh.exe'
    if (Test-Path -LiteralPath $portableGh) { $ghPath = $portableGh }
}
$token = if ($env:GITHUB_TOKEN) { $env:GITHUB_TOKEN } elseif ($ghPath) { (& $ghPath auth token 2>$null | Select-Object -First 1) }
if (-not $token) { throw 'Authenticate with gh auth login or set GITHUB_TOKEN.' }
$headers = @{ Authorization = "Bearer $token"; Accept = 'application/vnd.github+json'; 'X-GitHub-Api-Version' = '2022-11-28'; 'User-Agent' = 'Cobblemon-SMP-Launcher-ReleasePublisher' }
$api = "https://api.github.com/repos/$Owner/$Repository"
$tag = "launcher-v$Version"
try {
    $repoInfo = Invoke-RestMethod -Uri $api -Headers $headers
    if ($repoInfo.private) { throw 'Repository must be public for updater delivery.' }
    $releases = Invoke-RestMethod -Uri "$api/releases?per_page=100" -Headers $headers
    $release = @($releases | Where-Object { $_.tag_name -eq $tag }) | Select-Object -First 1
    if ($release -and -not $release.draft) { throw "Release $tag already exists and is published." }
    if (-not $release) {
        $body = @{ tag_name=$tag; target_commitish=$Branch; name="Cobblemon SMP Launcher $Version"; body=$Notes; draft=$true; prerelease=$false; generate_release_notes=$false } | ConvertTo-Json
        $release = Invoke-RestMethod -Method Post -Uri "$api/releases" -Headers $headers -ContentType 'application/json' -Body $body
    }
    $detail = Invoke-RestMethod -Uri "$api/releases/$($release.id)" -Headers $headers
    $existingAsset = @($detail.assets | Where-Object { $_.size -eq $installer.Length -and $_.name -match $assetNamePattern }) | Select-Object -First 1
    if (-not $existingAsset) {
        $upload = "https://uploads.github.com/repos/$Owner/$Repository/releases/$($release.id)/assets?name=$([Uri]::EscapeDataString($installer.Name))"
        Invoke-RestMethod -Method Post -Uri $upload -Headers $headers -ContentType 'application/octet-stream' -InFile $installer.FullName | Out-Null
    }
    $detail = Invoke-RestMethod -Uri "$api/releases/$($release.id)" -Headers $headers
    $asset = @($detail.assets | Where-Object { $_.size -eq $installer.Length -and $_.name -match $assetNamePattern }) | Select-Object -First 1
    if (-not $asset) { throw 'Uploaded release asset verification failed.' }
    if ($detail.draft) {
        $publish = @{ draft=$false } | ConvertTo-Json
        Invoke-RestMethod -Method Patch -Uri "$api/releases/$($release.id)" -Headers $headers -ContentType 'application/json' -Body $publish | Out-Null
    }
    # Refresh after publishing: GitHub changes draft asset URLs from untagged-* to the release tag.
    $published = Invoke-RestMethod -Uri "$api/releases/$($release.id)" -Headers $headers
    $asset = @($published.assets | Where-Object { $_.size -eq $installer.Length -and $_.name -match $assetNamePattern }) | Select-Object -First 1
    if (-not $asset) { throw 'Published installer asset could not be reloaded.' }
    $latest = @{ version=$Version; notes=$Notes; pub_date=[DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ'); platforms=@{ 'windows-x86_64'=@{ signature=$signature; url=$asset.browser_download_url } }; installer_url=$asset.browser_download_url; installer_size=$asset.size } | ConvertTo-Json -Depth 8
    $contentBytes = [Text.Encoding]::UTF8.GetBytes($latest)
    $contentPath = 'updates/stable/latest.json'
    $sha = $null
    try { $existing = Invoke-RestMethod -Uri "$api/contents/$contentPath`?ref=$Branch" -Headers $headers; $sha=$existing.sha } catch { if ($_.Exception.Response.StatusCode.value__ -ne 404) { throw } }
    $payload = @{ message="Publish launcher updater manifest v$Version"; content=[Convert]::ToBase64String($contentBytes); branch=$Branch }
    if ($sha) { $payload.sha=$sha }
    $json = $payload | ConvertTo-Json -Depth 5
    Invoke-RestMethod -Method Put -Uri "$api/contents/$contentPath" -Headers $headers -ContentType 'application/json' -Body $json | Out-Null
    $check = Invoke-RestMethod -Uri "https://raw.githubusercontent.com/$Owner/$Repository/$Branch/$contentPath`?v=$Version" -Headers $headers
    if ($check.version -ne $Version -or $check.platforms.'windows-x86_64'.url -ne $asset.browser_download_url) { throw 'Public updater manifest verification failed.' }
    Write-Host "PUBLISHED: $($published.html_url)"
    Write-Host "UPDATER: $($asset.browser_download_url)"
    Write-Host "MANIFEST: https://raw.githubusercontent.com/$Owner/$Repository/$Branch/$contentPath"
} finally { $token=$null; $headers=$null }
