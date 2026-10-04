# Retained command name: automated cutover gate; never approves manual acceptance.
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $projectRoot
try {
    $checks = @(
        @('fmt', '--all', '--', '--check'),
        @('clippy', '-j', '1', '--all-targets', '--all-features', '--', '-D', 'warnings'),
        @('test', '-j', '1', '--all-targets', '--all-features'),
        @('test', '--release', '-j', '1', '--test', 'canvas_performance', 'performance_5000', '--', '--ignored', '--nocapture'),
        @('build', '-j', '1', '--bin', 'family-tree-creator')
    )
    foreach ($arguments in $checks) {
        Write-Host ('cargo ' + ($arguments -join ' '))
        & cargo @arguments
        if ($LASTEXITCODE -ne 0) {
            throw ('Gate failed: cargo ' + ($arguments -join ' ') + '; exit ' + $LASTEXITCODE)
        }
    }
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'test-slint-cutover.ps1')
    if ($LASTEXITCODE -ne 0) { throw 'Entry-point/dependency cutover checks failed.' }
    Write-Host 'Automated cutover gate passed. Manual parity, package inspection, and representative-PC qualification remain separate requirements.'
} finally {
    Pop-Location
}
