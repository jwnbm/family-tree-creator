$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $project
try {
    $raw = & cargo metadata --locked --offline --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Locked metadata failed.' }
    $metadata = $raw | ConvertFrom-Json
    $root = $metadata.packages | Where-Object name -eq 'family-tree-creator'
    $failures = 0
    $binaries = @($root.targets | Where-Object { $_.kind -contains 'bin' })
    if ($binaries.Count -eq 1 -and $binaries[0].name -eq 'family-tree-creator') {
        Write-Host 'PASS one supported main executable'
    } else {
        Write-Host ('FAIL one supported main executable; actual: ' + ($binaries.name -join ', '))
        $failures++
    }
    $graph = @(& cargo tree --locked --offline --target x86_64-pc-windows-msvc --edges normal --prefix none --format '{p}')
    if ($LASTEXITCODE -ne 0) { throw 'Locked runtime graph failed.' }
    $obsolete = @($graph | Where-Object { $_ -match '^(egui|eframe) ' })
    if ($obsolete.Count -eq 0) { Write-Host 'PASS runtime graph excludes egui and eframe' }
    else { Write-Host ('FAIL obsolete runtime dependencies: ' + ($obsolete -join ', ')); $failures++ }
    $json = @($root.dependencies | Where-Object name -eq 'serde_json')
    if ($json.Count -eq 1 -and $json[0].kind -eq 'dev') {
        Write-Host 'PASS direct serde_json is confined to serializer regression tests'
    } else { Write-Host 'FAIL direct serde_json must be dev-only'; $failures++ }
    Write-Host ('Cutover checks: ' + (3 - $failures) + ' passed, ' + $failures + ' failed')
    if ($failures) { exit 1 }
} finally { Pop-Location }
