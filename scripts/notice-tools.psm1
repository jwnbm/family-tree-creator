function ConvertTo-NormalizedLicense {
    param([string]$License)
    # Historical Cargo slash syntax means an alternative, not conjunction.
    return (($License.Trim() -replace '\s*/\s*', ' OR ') -replace '\s+', ' ')
}

function Get-CrateNoticeFiles {
    param([string]$Root)
    $absolute = (Resolve-Path -LiteralPath $Root).Path.TrimEnd('\', '/')
    foreach ($file in Get-ChildItem -LiteralPath $absolute -Recurse -File -Force) {
        $relative = $file.FullName.Substring($absolute.Length + 1).Replace('\', '/')
        if ($file.Name -match '(?i)licen[cs]e|^(COPYING|NOTICE|COPYRIGHT|AUTHORS)([._-]|$)|^REUSE\.toml$|^dep5$' -or
            $relative -match '(?i)(^|/)LICENSES/|(^|/)fonts/[^/]+\.txt$|^sqlite3/sqlite3\.h$') {
            [pscustomobject]@{ Source = $file.FullName; RelativePath = $relative }
        }
    }
}

function Test-LicenseNoticeCandidate {
    param([string]$RelativePath, [switch]$DeclaredLicenseFile)
    $path = $RelativePath.Replace('\', '/')
    $base = ($path -split '/')[-1]
    # Attribution/SPDX metadata is retained, but does not supply permission text.
    if ($base -match '(?i)^AUTHORS([._-]|$)|^REUSE\.toml$|^dep5$') { return $false }
    if ($DeclaredLicenseFile) { return $true }
    return $base -match '(?i)licen[cs]e|^(COPYING|NOTICE|COPYRIGHT)([._-]|$)' -or
        $path -match '(?i)(^|/)LICENSES/|(^|/)fonts/[^/]+\.txt$|^sqlite3/sqlite3\.h$'
}

function Resolve-NewPackagePath {
    param([string]$ProjectRoot, [string]$Name)
    if ($Name -notmatch '^[a-zA-Z0-9][a-zA-Z0-9._-]*$') {
        throw 'Package name must be one plain directory name; traversal/absolute paths are forbidden.'
    }
    $project = (Resolve-Path -LiteralPath $ProjectRoot).Path.TrimEnd('\', '/')
    $parent = [IO.Path]::GetFullPath((Join-Path $project 'workspace/acceptance-package'))
    $target = [IO.Path]::GetFullPath((Join-Path $parent $Name))
    if (-not $target.StartsWith($parent + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Package target escapes the acceptance workspace.'
    }
    # Inspect existing ancestors top-down: never step through a redirected parent.
    $ancestors = @()
    $ancestor = $parent
    while ($ancestor) {
        $ancestors = @($ancestor) + $ancestors
        $next = Split-Path -Path $ancestor -Parent
        if ($next -eq $ancestor) { break }
        $ancestor = $next
    }
    foreach ($ancestor in $ancestors) {
        if (Test-Path -LiteralPath $ancestor) {
            $item = Get-Item -LiteralPath $ancestor -Force
            if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
                throw ('Package ancestor is a reparse point; refusing redirected output: ' + $ancestor)
            }
        }
    }
    if (Test-Path -LiteralPath $target) { throw ('Refusing to overwrite existing package: ' + $target) }
    return $target
}

function Get-MissingNoticeLinks {
    param([string]$PackageRoot)
    $root = (Resolve-Path -LiteralPath $PackageRoot).Path.TrimEnd('\', '/')
    foreach ($file in Get-ChildItem -LiteralPath $root -Recurse -File -Filter '*.md') {
        $content = Get-Content -LiteralPath $file.FullName -Raw -Encoding UTF8
        foreach ($match in [regex]::Matches($content, '\[[^\]]*\]\((?<target>[^)]+)\)')) {
            $target = $match.Groups['target'].Value.Trim('<', '>')
            if ($target -match '^[a-zA-Z][a-zA-Z0-9+.-]*:|^#') { continue }
            $path = $target.Split('#')[0]
            $resolved = [IO.Path]::GetFullPath((Join-Path $file.DirectoryName $path))
            if (-not $resolved.StartsWith($root + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase) -or
                -not (Test-Path -LiteralPath $resolved)) {
                [pscustomobject]@{ Source = $file.FullName.Substring($root.Length + 1).Replace('\', '/'); Target = $target }
            }
        }
    }
}

function Get-UpstreamNoticePath {
    param([string]$RepositoryPath, [string]$CratePath)
    $prefix = $CratePath.Trim('/') + '/'
    if ($CratePath -and $RepositoryPath.StartsWith($prefix)) {
        return 'upstream-crate/' + $RepositoryPath.Substring($prefix.Length)
    }
    return 'upstream/' + $RepositoryPath
}

function Copy-VerifiedNotice {
    param([string]$Source, [string]$Destination, [string]$ExpectedSha256)
    if ((Get-FileHash -LiteralPath $Source -Algorithm SHA256).Hash -ne $ExpectedSha256) { throw 'Cached source notice checksum mismatch.' }
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $Destination) -Force
    Copy-Item -LiteralPath $Source -Destination $Destination
    if ((Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash -ne $ExpectedSha256) { throw 'Copied notice checksum mismatch.' }
}
