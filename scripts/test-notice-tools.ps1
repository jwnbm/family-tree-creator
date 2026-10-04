$ErrorActionPreference = 'Stop'
Import-Module (Join-Path $PSScriptRoot 'notice-tools.psm1') -Force -DisableNameChecking
$fixture = Join-Path $PSScriptRoot '../tests/fixtures/package-notices'
$failures = 0
$passed = 0
function Check([string]$Name, [scriptblock]$Body) {
    try { & $Body; Write-Host ('PASS ' + $Name); $script:passed++ }
    catch { Write-Host ('FAIL ' + $Name + ': ' + $_.Exception.Message); $script:failures++ }
}
function Equal($Actual, $Expected) {
    if ($Actual -ne $Expected) { throw ('expected [' + $Expected + '], got [' + $Actual + ']') }
}
Check 'legacy slash means OR, not an AND requirement' {
    Equal (ConvertTo-NormalizedLicense ' Apache-2.0 / MIT ') 'Apache-2.0 OR MIT'
}
Check 'conjunction and parentheses are preserved' {
    Equal (ConvertTo-NormalizedLicense '(MIT OR Apache-2.0) AND Unicode-3.0') '(MIT OR Apache-2.0) AND Unicode-3.0'
}
Check 'custom Slint alternatives are not silently mapped to GPL' {
    Equal (ConvertTo-NormalizedLicense 'GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0') 'GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0'
}
Check 'nested native notices and font permission texts are discovered' {
    $paths = @(Get-CrateNoticeFiles (Join-Path $fixture 'supplied') | ForEach-Object RelativePath)
    Equal ($paths -join ',') 'fonts/Hack-Regular.txt,LICENSES/Unicode-3.0.txt,native/NOTICE,sqlite3/sqlite3.h'
}
Check 'missing supplied notices remain missing, never replaced by SPDX labels' {
    Equal (@(Get-CrateNoticeFiles (Join-Path $fixture 'missing')).Count) 0
}
Check 'metadata evidence cannot stand in for actual license notice candidates' {
    foreach ($path in @('AUTHORS', 'REUSE.toml', '.reuse/dep5', 'LICENSES/AUTHORS', 'licenses/REUSE.toml')) {
        Equal (Test-LicenseNoticeCandidate $path) $false
    }
    foreach ($path in @('LICENSE-MIT', 'COPYING', 'COPYRIGHT', 'native/NOTICE', 'LICENSES/Unicode-3.0.txt', 'fonts/Hack-Regular.txt', 'sqlite3/sqlite3.h')) {
        Equal (Test-LicenseNoticeCandidate $path) $true
    }
    Equal (Test-LicenseNoticeCandidate 'TERMS.txt' -DeclaredLicenseFile) $true
}
Check 'safe new output stays under workspace acceptance-package' {
    $path = Resolve-NewPackagePath $fixture 'new-candidate'
    Equal $path ([IO.Path]::GetFullPath((Join-Path $fixture 'workspace/acceptance-package/new-candidate')))
}
Check 'traversal and absolute package names are rejected' {
    foreach ($name in @('../escape', 'C:/escape', 'nested/candidate')) {
        $rejected = $false
        try { $null = Resolve-NewPackagePath $fixture $name } catch { $rejected = $true }
        Equal $rejected $true
    }
}
Check 'existing package cannot be overwritten' {
    $rejected = $false
    try { $null = Resolve-NewPackagePath $fixture 'existing' } catch { $rejected = $true }
    Equal $rejected $true
}
foreach ($junctionPosition in @('workspace', 'acceptance-package')) {
    Check ('output rejects ' + $junctionPosition + ' junction ancestor before writing') {
        $project = Split-Path -Parent $PSScriptRoot
        $junctionFixtureRoot = Join-Path $project ('target/notice-tool-tests/' + [guid]::NewGuid().ToString('N'))
        $fixtureProject = Join-Path $junctionFixtureRoot 'project'
        $redirected = Join-Path $junctionFixtureRoot 'redirected'
        $null = New-Item -ItemType Directory -Path $fixtureProject, $redirected -Force
        if ($junctionPosition -eq 'workspace') { $junction = Join-Path $fixtureProject 'workspace' }
        else {
            $null = New-Item -ItemType Directory -Path (Join-Path $fixtureProject 'workspace')
            $junction = Join-Path $fixtureProject 'workspace/acceptance-package'
        }
        $null = New-Item -ItemType Junction -Path $junction -Value $redirected
        $rejected = $false
        try { $null = Resolve-NewPackagePath $fixtureProject 'candidate' } catch { $rejected = $true }
        # Inspect only the real destination, never enumerate or clean up the junction.
        Equal (@(Get-ChildItem -LiteralPath $redirected -Force)).Count 0
        Equal $rejected $true
    }
}
Check 'notice links resolve relative to each document and report missing targets' {
    $missing = @(Get-MissingNoticeLinks (Join-Path $fixture 'links'))
    Equal $missing.Count 1
    Equal $missing[0].Target 'absent.txt'
}
Check 'upstream destination is crate-relative without losing repository provenance' {
    Equal (Get-UpstreamNoticePath 'crates/epaint_default_fonts/fonts/emoji-icon-font-mit-license.txt' 'crates/epaint_default_fonts') 'upstream-crate/fonts/emoji-icon-font-mit-license.txt'
    Equal (Get-UpstreamNoticePath 'LICENSE-MIT' 'crates/epaint_default_fonts') 'upstream/LICENSE-MIT'
}
Check 'cached notice with wrong checksum is rejected before copying' {
    $destination = Join-Path (Split-Path -Parent $PSScriptRoot) ('workspace/acceptance-package/rejected-' + [guid]::NewGuid().ToString('N') + '/NOTICE')
    $rejected = $false
    try { Copy-VerifiedNotice (Join-Path $fixture 'supplied/native/NOTICE') $destination ('0' * 64) } catch { $rejected = $true }
    Equal $rejected $true
    Equal (Test-Path -LiteralPath $destination) $false
}
Check 'assembled package preserves notice bytes, reports unresolved crate and hashes executable' {
    $packageName = 'fixture-' + [guid]::NewGuid().ToString('N')
    $project = Split-Path -Parent $PSScriptRoot
    $output = Join-Path $project ('workspace/acceptance-package/' + $packageName)
    & (Join-Path $PSScriptRoot 'prepare-slint-acceptance-package.ps1') -MetadataPath (Join-Path $fixture 'metadata.json') -CandidateExe (Join-Path $fixture 'workspace/acceptance-package/existing/keep.txt') -PackageName $packageName
    Equal (Test-Path -LiteralPath (Join-Path $output 'MANIFEST.json')) $true
    $manifest = Get-Content (Join-Path $output 'MANIFEST.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    Equal $manifest.package_count 2
    Equal $manifest.unresolved.Count 1
    Equal $manifest.unresolved[0].crate 'fixture-missing@1.0.0'
    Equal $manifest.executable_sha256 (Get-FileHash (Join-Path $fixture 'workspace/acceptance-package/existing/keep.txt') -Algorithm SHA256).Hash
    Equal (Test-Path -LiteralPath (Join-Path $output 'family-tree-creator.exe')) $true
    Equal (Test-Path -LiteralPath (Join-Path $output 'slint_app.exe')) $false
    Equal (Get-FileHash (Join-Path $output 'family-tree-creator.exe')).Hash $manifest.executable_sha256
    Equal (Get-FileHash (Join-Path $output 'docs/dependency-notices/crates/fixture-notices-1.0.0/fonts/Hack-Regular.txt')).Hash (Get-FileHash (Join-Path $fixture 'supplied/fonts/Hack-Regular.txt')).Hash
    Equal (@(Get-MissingNoticeLinks $output)).Count 0
    Equal (Select-String -LiteralPath (Join-Path $output 'SHA256SUMS.txt') -Pattern 'MANIFEST.json' -Quiet) $true
    $script:cacheFixtureOutput = $output
}
Check 'cached success cannot hide absent source notices when no upstream text is reused' {
    $project = Split-Path -Parent $PSScriptRoot
    $fixtureInputRoot = Join-Path $project ('workspace/acceptance-package/input-' + [guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path $fixtureInputRoot
    Copy-Item -LiteralPath (Join-Path $fixture 'supplied/Cargo.toml') -Destination (Join-Path $fixtureInputRoot 'Cargo.toml')
    $metadata = Get-Content (Join-Path $fixture 'metadata.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $metadata.packages[0].manifest_path = Join-Path $fixtureInputRoot 'Cargo.toml'
    $metadata.packages[1].manifest_path = (Resolve-Path (Join-Path $fixture 'missing/Cargo.toml')).Path
    $metadataPath = Join-Path $fixtureInputRoot 'metadata.json'
    [IO.File]::WriteAllText($metadataPath, ($metadata | ConvertTo-Json -Depth 10), (New-Object Text.UTF8Encoding($false)))
    $packageName = 'cache-fixture-' + [guid]::NewGuid().ToString('N')
    & (Join-Path $PSScriptRoot 'prepare-slint-acceptance-package.ps1') -MetadataPath $metadataPath -CandidateExe (Join-Path $fixture 'workspace/acceptance-package/existing/keep.txt') -PackageName $packageName -NoticeCachePackage $script:cacheFixtureOutput
    $manifest = Get-Content (Join-Path $project ('workspace/acceptance-package/' + $packageName + '/MANIFEST.json')) -Raw -Encoding UTF8 | ConvertFrom-Json
    Equal $manifest.unresolved.Count 2
}
Check 'metadata-only pinned upstream fallback is retained as evidence but remains unresolved' {
    $project = Split-Path -Parent $PSScriptRoot
    $metadataOnlyRoot = Join-Path $fixture 'metadata-only'
    $cache = Join-Path $project ('target/notice-tool-tests/metadata-cache-' + [guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path (Join-Path $cache 'docs/dependency-notices') -Force
    $cacheManifest = @{cargo_lock_sha256=(Get-FileHash (Join-Path $project 'Cargo.lock')).Hash; unresolved=@()}
    $utf8 = New-Object Text.UTF8Encoding($false)
    [IO.File]::WriteAllText((Join-Path $cache 'MANIFEST.json'), ($cacheManifest | ConvertTo-Json), $utf8)
    $notices = foreach ($path in @('AUTHORS', 'REUSE.toml', '.reuse/dep5')) {
        $relative = 'evidence/' + $path
        $destination = Join-Path $cache $relative
        $null = New-Item -ItemType Directory -Path (Split-Path -Parent $destination) -Force
        Copy-Item -LiteralPath (Join-Path $metadataOnlyRoot $path) -Destination $destination
        @{origin='exact-publish-commit'; source_relative=$path; source_url=('https://example.invalid/pinned-fixture/' + $path); packaged_path=$relative; sha256=(Get-FileHash $destination).Hash}
    }
    $entry = @{crate='fixture-metadata-only@1.0.0'; license_original='MIT'; manifest_sha256=(Get-FileHash (Join-Path $metadataOnlyRoot 'Cargo.toml')).Hash; notice_status='texts-collected-not-legal-signoff'; notices=@($notices)}
    [IO.File]::WriteAllText((Join-Path $cache 'docs/dependency-notices/inventory.json'), (ConvertTo-Json -InputObject @($entry) -Depth 10), $utf8)
    $metadataPath = Join-Path $cache 'metadata.json'
    $metadata = @{packages=@(@{name='fixture-metadata-only'; version='1.0.0'; source='registry+fixture'; license='MIT'; repository=$null; license_file=$null; manifest_path=(Resolve-Path (Join-Path $metadataOnlyRoot 'Cargo.toml')).Path})}
    [IO.File]::WriteAllText($metadataPath, ($metadata | ConvertTo-Json -Depth 10), $utf8)
    $packageName = 'metadata-only-' + [guid]::NewGuid().ToString('N')
    & (Join-Path $PSScriptRoot 'prepare-slint-acceptance-package.ps1') -MetadataPath $metadataPath -CandidateExe (Join-Path $fixture 'workspace/acceptance-package/existing/keep.txt') -NoticeCachePackage $cache -PackageName $packageName
    $output = Join-Path $project ('workspace/acceptance-package/' + $packageName)
    $manifest = Get-Content (Join-Path $output 'MANIFEST.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $inventory = @(Get-Content (Join-Path $output 'docs/dependency-notices/inventory.json') -Raw -Encoding UTF8 | ConvertFrom-Json)
    Equal $inventory[0].notices.Count 6
    Equal (Get-FileHash (Join-Path $output 'docs/dependency-notices/crates/fixture-metadata-only-1.0.0/upstream/AUTHORS')).Hash (Get-FileHash (Join-Path $metadataOnlyRoot 'AUTHORS')).Hash
    Equal $manifest.unresolved.Count 1
    Equal $manifest.unresolved[0].crate 'fixture-metadata-only@1.0.0'
    Equal $inventory[0].notice_status 'unresolved'
}
Check 'supplied metadata under LICENSES cannot clear a missing-text gap' {
    $project = Split-Path -Parent $PSScriptRoot
    $source = Join-Path $project ('target/notice-tool-tests/supplied-metadata-' + [guid]::NewGuid().ToString('N'))
    $null = New-Item -ItemType Directory -Path (Join-Path $source 'LICENSES') -Force
    Copy-Item -LiteralPath (Join-Path $fixture 'metadata-only/Cargo.toml') -Destination (Join-Path $source 'Cargo.toml')
    Copy-Item -LiteralPath (Join-Path $fixture 'metadata-only/AUTHORS') -Destination (Join-Path $source 'LICENSES/AUTHORS')
    $metadataPath = Join-Path $source 'metadata.json'
    $metadata = @{packages=@(@{name='fixture-metadata-only'; version='1.0.0'; source='registry+fixture'; license='MIT'; repository=$null; license_file=$null; manifest_path=(Join-Path $source 'Cargo.toml')})}
    [IO.File]::WriteAllText($metadataPath, ($metadata | ConvertTo-Json -Depth 10), (New-Object Text.UTF8Encoding($false)))
    $packageName = 'supplied-metadata-' + [guid]::NewGuid().ToString('N')
    & (Join-Path $PSScriptRoot 'prepare-slint-acceptance-package.ps1') -MetadataPath $metadataPath -CandidateExe (Join-Path $fixture 'workspace/acceptance-package/existing/keep.txt') -PackageName $packageName
    $manifest = Get-Content (Join-Path $project ('workspace/acceptance-package/' + $packageName + '/MANIFEST.json')) -Raw -Encoding UTF8 | ConvertFrom-Json
    Equal $manifest.notice_count 1
    Equal $manifest.unresolved.Count 1
}
Write-Host ('Notice tool tests: ' + $passed + ' passed, ' + $failures + ' failed')
if ($failures) { exit 1 }
