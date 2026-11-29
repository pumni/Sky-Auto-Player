param([string]$ArtifactRoot)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$case = Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'
$pwsh = Join-Path $PSHOME 'pwsh.exe'
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('wp1-negative-' + [guid]::NewGuid().ToString('N'))
$output = $temporary
$manifestPath = Join-Path $temporary 'manifest.json'
if ($ArtifactRoot) {
    $manifestPath = Join-Path $ArtifactRoot 'manifest.json'
    $manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $output = $manifest.output_root
    if (Test-Path -LiteralPath $output) { throw 'WP1 gate tests require an unused plan output root' }
}
$fixed = @('-QualificationProfile', 'LeanNativePlaybackWp1V1', '-Scenario', 'chord-width-pilot-v1',
    '-Workload', 'chord-width-pilot-v1', '-GameFps', '60', '-PilotChordWidth', '1',
    '-TimingMarginUs', '500', '-TimingObserverForQualification', '-SampleSeconds', '15',
    '-HarnessManifestPath', $manifestPath, '-OutputRoot', $output)

function Assert-Rejected([string[]]$Options, [string]$Message) {
    $result = & $pwsh -NoProfile -File $case @Options 2>&1
    if ($LASTEXITCODE -eq 0 -or ($result -join ' ') -notmatch [regex]::Escape($Message) -or
        (Test-Path -LiteralPath $output)) {
        throw "WP1 expected rejection without outputs: $Message. Actual: $result"
    }
}
$row = @('-Wp1Row', 'w1-p1-WinForms')
Assert-Rejected ($fixed + $row) 'requires scoped owner approval'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-OwnerApprovedReceiveOnlyRun')) 'cannot be combined'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-HistoricalSourceAllowed')) 'unexpected options'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-QpcReadCountingEvidenceOnly')) 'unexpected options'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-HarnessPath', 'arbitrary.exe')) 'unexpected options'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-CpuContention')) 'quiet-only'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-HolStallUs', '10')) 'no HOL overrides'
Assert-Rejected ($fixed + $row + @('-ConfirmedImeState', 'composition', '-OwnerApprovedReceiveOnlyRun')) 'non-composition'
if ($ArtifactRoot) {
    $planPath = Join-Path $ArtifactRoot 'plan.json'
    $approved = @('-ConfirmedImeState', 'non-composition', '-OwnerApprovedReceiveOnlyRun',
        '-ApprovedPreflightPlanPath', $planPath, '-ExpectedApprovedSourceRevision', $manifest.source.revision,
        '-ExpectedApprovedSourceTree', $manifest.source.tree,
        '-ExpectedApprovedManifestSha256', (Get-FileHash $manifestPath).Hash.ToLowerInvariant(),
        '-ExpectedApprovedBinarySha256', $manifest.sender.sha256,
        '-ExpectedApprovedMinimalReceiverSha256', $manifest.minimal.sha256,
        '-ExpectedApprovedWinFormsScriptSha256', $manifest.files.'scripts/native_acceptance_sink.ps1',
        '-ExpectedApprovedWinFormsHostSha256', $manifest.winforms_host.sha256,
        '-ExpectedApprovedPreflightPlanSha256', (Get-FileHash $planPath).Hash.ToLowerInvariant())
    Assert-Rejected ($fixed + @('-PreflightOnly', '-Wp1Row', 'w5-p1-Minimal')) 'mismatched width'
    Assert-Rejected ($fixed + @('-PreflightOnly', '-Wp1Row', 'arbitrary')) 'unknown row'
    for ($i = 6; $i -lt $approved.Count; $i += 2) {
        $modified = [string[]]$approved.Clone()
        $modified[$i] = '0' * $modified[$i].Length
        Assert-Rejected ($fixed + $row + $modified) 'independently supplied approval'
    }
    # Complete approved inputs for a later row still cannot spawn anything before row 1.
    Assert-Rejected ($fixed + @('-Wp1Row', 'w1-p1-Minimal') + $approved) 'prior row missing'
}
Write-Output 'LeanNativePlaybackWp1V1 negative case gates PASS'
