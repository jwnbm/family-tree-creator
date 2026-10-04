param([string]$MetadataPath, [string]$CandidateExe, [string]$PackageName, [switch]$FetchMissing, [string]$NoticeCachePackage)
$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'notice-tools.psm1') -Force -DisableNameChecking
$project = (Resolve-Path -LiteralPath (Split-Path -Parent $PSScriptRoot)).Path
if (-not $PackageName) { $PackageName = 'slint-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0, 8) }
$output = Resolve-NewPackagePath $project $PackageName
if (-not $CandidateExe) { $CandidateExe = Join-Path $project 'target/release/family-tree-creator.exe' }
$exe = (Resolve-Path -LiteralPath $CandidateExe).Path
if ($MetadataPath) {
    $metadataFile = (Resolve-Path -LiteralPath $MetadataPath).Path
    $metadata = Get-Content -LiteralPath $metadataFile -Raw -Encoding UTF8 | ConvertFrom-Json
    $metadataBase = Split-Path -Parent $metadataFile
    $method = 'supplied metadata; not a fresh locked Cargo verification'
} else {
    Push-Location -LiteralPath $project
    try {
        $raw = & cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-msvc
        if ($LASTEXITCODE -ne 0) { throw 'Locked offline Windows Cargo metadata failed.' }
        $metadata = $raw | ConvertFrom-Json
    } finally { Pop-Location }
    $metadataBase = $project
    $method = 'cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-msvc'
}
$commit = (& git -c ('safe.directory=' + $project.Replace('\', '/')) -C $project rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0) { throw 'Cannot record source commit.' }
$lock = Join-Path $project 'Cargo.lock'
$lockHash = (Get-FileHash -LiteralPath $lock -Algorithm SHA256).Hash
$cacheInventory = @{}
$cacheIssues = @{}
if ($NoticeCachePackage) {
    $cacheRoot = (Resolve-Path -LiteralPath $NoticeCachePackage).Path
    $cacheManifest = Get-Content -LiteralPath (Join-Path $cacheRoot 'MANIFEST.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($cacheManifest.cargo_lock_sha256 -ne $lockHash) { throw 'Notice cache Cargo.lock differs; refusing unqualified reuse.' }
    foreach ($entry in (Get-Content -LiteralPath (Join-Path $cacheRoot 'docs/dependency-notices/inventory.json') -Raw -Encoding UTF8 | ConvertFrom-Json)) { $cacheInventory[$entry.crate] = $entry }
    foreach ($issue in $cacheManifest.unresolved) { $cacheIssues[$issue.crate] = $issue }
}
$lockChecksums = @{}
foreach ($block in (Get-Content -LiteralPath $lock -Raw -Encoding UTF8) -split '\[\[package\]\]') {
    if ($block -match '(?m)^name = "([^"]+)"') { $name = $Matches[1] } else { continue }
    if ($block -match '(?m)^version = "([^"]+)"') { $version = $Matches[1] } else { continue }
    if ($block -match '(?m)^checksum = "([^"]+)"') { $lockChecksums[$name + '@' + $version] = $Matches[1] }
}
$null = New-Item -ItemType Directory -Path $output
$bundle = Join-Path $output 'docs/dependency-notices'
$null = New-Item -ItemType Directory -Path $bundle -Force
function Copy-PackageFile([string]$Source, [string]$Relative) {
    $destination = Join-Path $output $Relative
    Copy-VerifiedNotice $Source $destination (Get-FileHash -LiteralPath $Source -Algorithm SHA256).Hash
}
foreach ($relative in @('LICENSE', 'THIRD_PARTY_NOTICES.md', 'docs/slint-distribution.md', 'docs/dependency-notice-inventory.md', 'docs/acceptance/slint-parity-checklist.md', 'docs/performance-baseline.md')) {
    Copy-PackageFile (Join-Path $project $relative) $relative
}
foreach ($file in Get-ChildItem -LiteralPath (Join-Path $project 'docs/licenses') -File) {
    Copy-PackageFile $file.FullName ('docs/licenses/' + $file.Name)
}
Copy-PackageFile $exe 'family-tree-creator.exe'
Copy-PackageFile $lock 'docs/dependency-notices/Cargo.lock'
$trees = @{}
$downloads = @{}
$inventory = @()
$unresolved = @()
$utf8 = New-Object Text.UTF8Encoding($false)
foreach ($package in $metadata.packages | Sort-Object name, version) {
    $key = $package.name + '@' + $package.version
    $relativeRoot = 'docs/dependency-notices/crates/' + $package.name + '-' + $package.version
    $manifestPath = $package.manifest_path
    if (-not [IO.Path]::IsPathRooted($manifestPath)) { $manifestPath = Join-Path $metadataBase $manifestPath }
    $crate = Split-Path -Parent (Resolve-Path -LiteralPath $manifestPath).Path
    $vcs = $null
    if (Test-Path -LiteralPath (Join-Path $crate '.cargo_vcs_info.json')) {
        $vcs = Get-Content -LiteralPath (Join-Path $crate '.cargo_vcs_info.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    }
    $notices = @()
    if (-not $package.source) {
        $supplied = @([pscustomobject]@{Source=(Join-Path $crate 'LICENSE'); RelativePath='LICENSE'})
    } else { $supplied = @(Get-CrateNoticeFiles $crate | Sort-Object RelativePath) }
    $declaredLicensePaths = @()
    if ($package.license_file) {
        $explicit = [IO.Path]::GetFullPath((Join-Path $crate $package.license_file))
        if (-not $explicit.StartsWith($crate + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw ('license_file escapes crate: ' + $key) }
        $declaredRelative = $explicit.Substring($crate.Length + 1).Replace('\', '/')
        $declaredLicensePaths = @($declaredRelative, (($vcs.path_in_vcs + '/' + $declaredRelative).TrimStart('/')))
        if (Test-Path -LiteralPath $explicit) {
            $supplied += [pscustomobject]@{Source=$explicit; RelativePath=$declaredRelative}
        }
    }
    foreach ($file in $supplied | Sort-Object RelativePath -Unique) {
        $destination = $relativeRoot + '/' + $file.RelativePath
        Copy-PackageFile $file.Source $destination
        $notices += [pscustomobject]@{origin='cached-crate'; source_relative=$file.RelativePath; source_url=$null; packaged_path=$destination; sha256=(Get-FileHash -LiteralPath $file.Source).Hash}
    }
    $ownText = @($supplied | Where-Object {
        $declared = $declaredLicensePaths -contains $_.RelativePath
        ($declared -or $_.RelativePath -match '(?i)^(LICENSES?/|LICENCE|LICENSE|COPYING|NOTICE|COPYRIGHT)') -and
            (Test-LicenseNoticeCandidate $_.RelativePath -DeclaredLicenseFile:$declared)
    }).Count -gt 0
    $fallbackError = $null
    $priorLookupExhausted = $false
    if (-not $ownText -and $cacheInventory.ContainsKey($key)) {
        $cached = $cacheInventory[$key]
        if ($cached.manifest_sha256 -ne (Get-FileHash -LiteralPath $manifestPath).Hash -or $cached.license_original -ne $package.license) { throw ('Notice cache provenance differs: ' + $key) }
        foreach ($notice in $cached.notices | Where-Object origin -eq 'exact-publish-commit') {
            $source = [IO.Path]::GetFullPath((Join-Path $cacheRoot $notice.packaged_path))
            if (-not $source.StartsWith($cacheRoot + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Notice cache path escapes its package.' }
            $relative = $relativeRoot + '/' + (Get-UpstreamNoticePath $notice.source_relative $vcs.path_in_vcs)
            Copy-VerifiedNotice $source (Join-Path $output $relative) $notice.sha256
            $notices += [pscustomobject]@{origin=$notice.origin; source_relative=$notice.source_relative; source_url=$notice.source_url; packaged_path=$relative; sha256=$notice.sha256}
        }
        $ownText = $cached.notice_status -ne 'unresolved' -and @($notices | Where-Object {
            $_.origin -eq 'exact-publish-commit' -and
                (Test-LicenseNoticeCandidate $_.source_relative -DeclaredLicenseFile:($declaredLicensePaths -contains $_.source_relative))
        }).Count -gt 0
        if (-not $ownText -and $cacheIssues.ContainsKey($key) -and (-not $cacheIssues[$key].detail -or $cacheIssues[$key].detail -like 'Exact publish-commit Git tree*')) {
            $priorLookupExhausted = $true
            $fallbackError = 'Exact publish-commit Git tree had no separate license/NOTICE text; prior bounded lookup retained, not retried.'
        }
    }
    if (-not $ownText -and $FetchMissing -and -not $priorLookupExhausted) {
        # Only exact publish commits from .cargo_vcs_info; never floating tags/main.
        $repository = $package.repository
        if (-not $repository -and $package.name -in @('zune-core', 'zune-inflate')) { $repository = 'https://github.com/etemesi254/zune-image' }
        if ($repository -match '^https://github\.com/([^/]+)/([^/]+)' -and $vcs.git.sha1 -match '^[0-9a-f]{40}$') {
            $repoMatch = [regex]::Match($repository, '^https://github\.com/([^/]+)/([^/]+)')
            $repoName = $repoMatch.Groups[1].Value + '/' + ($repoMatch.Groups[2].Value -replace '\.git$', '')
            $sha = $vcs.git.sha1
            $treeUrl = 'https://api.github.com/repos/' + $repoName + '/git/trees/' + $sha + '?recursive=1'
            try {
                if (-not $trees.ContainsKey($treeUrl)) {
                    $trees[$treeUrl] = (Invoke-WebRequest -UseBasicParsing -Uri $treeUrl -TimeoutSec 30).Content | ConvertFrom-Json
                }
                $tree = $trees[$treeUrl]
                if ($tree.truncated) { throw 'Exact upstream Git tree is truncated; cannot establish notice coverage.' }
                $subpath = ([string]$vcs.path_in_vcs).Trim('/')
                $entries = @($tree.tree | Where-Object {
                    if ($_.type -ne 'blob') { return $false }
                    $path = $_.path
                    $base = ($path -split '/')[-1]
                    $declared = $declaredLicensePaths -contains $path
                    $isNotice = $declared -or $base -match '(?i)licen[cs]e|^(COPYING|NOTICE|COPYRIGHT|AUTHORS)([._-]|$)|^REUSE\.toml$|^dep5$|^(OFL|UFL)\.txt$' -or $path -match '(?i)(^|/)LICENSES/|(^|/)fonts/[^/]+\.txt$'
                    $relevant = $declared -or $path -notmatch '/' -or $path -match '(?i)^(LICENSES|licenses|\.reuse)/' -or ($subpath -and $path.StartsWith($subpath + '/'))
                    return $isNotice -and $relevant
                })
                foreach ($entry in $entries | Sort-Object path) {
                    $url = 'https://raw.githubusercontent.com/' + $repoName + '/' + $sha + '/' + $entry.path
                    $relative = $relativeRoot + '/' + (Get-UpstreamNoticePath $entry.path $subpath)
                    $destination = Join-Path $output $relative
                    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $destination) -Force
                    if ($downloads.ContainsKey($url)) { Copy-PackageFile $downloads[$url] $relative }
                    else { Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $destination -TimeoutSec 30; $downloads[$url] = $destination }
                    $notices += [pscustomobject]@{origin='exact-publish-commit'; source_relative=$entry.path; source_url=$url; packaged_path=$relative; sha256=(Get-FileHash -LiteralPath $destination).Hash}
                }
                $ownText = @($entries | Where-Object {
                    Test-LicenseNoticeCandidate $_.path -DeclaredLicenseFile:($declaredLicensePaths -contains $_.path)
                }).Count -gt 0
                if (-not $ownText) { $fallbackError = 'Exact publish-commit Git tree contains no separate license/NOTICE text.' }
            } catch { $fallbackError = $_.Exception.Message.Replace($output, '<package>') }
        } else { $fallbackError = 'No supported official GitHub repository/exact publish commit; no guessed version or generic license substituted.' }
    }
    if (-not $ownText) {
        $unresolved += [pscustomobject]@{crate=$key; license=$package.license; repository=$package.repository; publish_commit=$vcs.git.sha1; path_in_vcs=$vcs.path_in_vcs; needed='Crate copyright/permission/NOTICE text matching this exact version'; detail=$fallbackError}
    }
    $features = @()
    if ($metadata.resolve) { $node = $metadata.resolve.nodes | Where-Object id -eq $package.id; if ($node) { $features = @($node.features) } }
    $inventory += [pscustomobject]@{crate=$key; name=$package.name; version=$package.version; source=$package.source; cargo_checksum=$lockChecksums[$key]; manifest_sha256=(Get-FileHash -LiteralPath $manifestPath).Hash; license_original=$package.license; license_normalized=(ConvertTo-NormalizedLicense $package.license); repository=$package.repository; publish_commit=$vcs.git.sha1; path_in_vcs=$vcs.path_in_vcs; resolved_features=$features; notice_status=$(if($ownText){'texts-collected-not-legal-signoff'}else{'unresolved'}); notices=@($notices)}
}
[IO.File]::WriteAllText((Join-Path $bundle 'inventory.json'), (ConvertTo-Json -InputObject $inventory -Depth 20), $utf8)
$index = @('# Conservative locked Windows dependency notices', '', 'Pre-cutover superset: runtime, build, dev, optional, and legacy packages. All supplied alternatives are preserved; this is not a legal completeness certificate. Slint uses the separately documented Royalty-free 2.0 desktop route; GPL is not selected merely because its text is present.', '', '[Exact inventory and hashes](inventory.json), [locked Cargo graph](Cargo.lock).', '')
foreach ($entry in $inventory) {
    $index += ('## ' + $entry.crate + ' - ' + $entry.license_normalized)
    $index += ('Status: ' + $entry.notice_status + '. Publish commit: ' + $entry.publish_commit + '.'); $index += ''
    foreach ($notice in $entry.notices) { $index += ('- [' + $notice.source_relative + '](' + $notice.packaged_path.Substring('docs/dependency-notices/'.Length) + ') — SHA256 ' + $notice.sha256) }
    $index += ''
}
[IO.File]::WriteAllText((Join-Path $bundle 'INDEX.md'), ($index -join "`n"), $utf8)
$missingLinks = @(Get-MissingNoticeLinks $output)
if ($missingLinks.Count) { throw ('Package local notice/document links are missing: ' + (ConvertTo-Json -InputObject $missingLinks -Compress)) }
$manifest = [ordered]@{format_version=1; created_utc=[DateTime]::UtcNow.ToString('o'); source_commit=$commit; target='x86_64-pc-windows-msvc'; profile='existing release candidate, no rebuild'; scope='conservative pre-cutover Cargo superset, not exact executable linkage'; metadata_method=$method; collector_sha256=(Get-FileHash -LiteralPath $PSCommandPath).Hash; module_sha256=(Get-FileHash -LiteralPath (Join-Path $PSScriptRoot 'notice-tools.psm1')).Hash; cargo_lock_sha256=$lockHash; executable_sha256=(Get-FileHash -LiteralPath $exe).Hash; executable_bytes=(Get-Item -LiteralPath $exe).Length; package_count=$inventory.Count; notice_count=@($inventory | ForEach-Object notices).Count; unresolved=@($unresolved); manual_acceptance='PENDING'; final_distribution_approval='BLOCKED while unresolved notices or manual acceptance remain'}
[IO.File]::WriteAllText((Join-Path $output 'MANIFEST.json'), (ConvertTo-Json -InputObject $manifest -Depth 20), $utf8)
$checksums = foreach ($file in Get-ChildItem -LiteralPath $output -File -Recurse | Sort-Object FullName) { (Get-FileHash -LiteralPath $file.FullName).Hash + '  ' + $file.FullName.Substring($output.Length + 1).Replace('\', '/') }
[IO.File]::WriteAllText((Join-Path $output 'SHA256SUMS.txt'), ($checksums -join "`n"), $utf8)
Write-Host ('Local package: ' + $output)
Write-Host ('Inventory packages=' + $inventory.Count + ' notice texts=' + $manifest.notice_count + ' unresolved crates=' + $unresolved.Count + '; local links complete, copies hashed; manual/final approval PENDING.')
