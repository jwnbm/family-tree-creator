# This gate never deletes files or approves manual acceptance.
$ErrorActionPreference = 'Stop'
$projectRoot = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $projectRoot
try {
    $checks = @(
        @('fmt', '--all', '--', '--check'),
        @('clippy', '-j', '1', '--all-targets', '--all-features', '--', '-D', 'warnings'),
        @('test', '-j', '1', '--all-targets', '--all-features'),
        @('test', '--release', '-j', '1', '--test', 'canvas_performance', 'performance_5000', '--', '--ignored', '--nocapture'),
        @('build', '-j', '1', '--bin', 'slint_app')
    )
    foreach ($arguments in $checks) {
        Write-Host ('cargo ' + ($arguments -join ' '))
        & cargo @arguments
        if ($LASTEXITCODE -ne 0) {
            throw ('Gate failed: cargo ' + ($arguments -join ' ') + '; exit ' + $LASTEXITCODE)
        }
    }
    Write-Host 'Automated pre-deletion gate passed. Manual parity, package inspection, and representative-PC qualification remain separate requirements.'
} finally {
    Pop-Location
}
