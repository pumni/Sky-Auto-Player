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
# Test the same classification used by both live admission samples.
. (Join-Path $PSScriptRoot 'lean_playback_wp1.ps1')
function Assert-ReceiverFailures([hashtable]$Observation, [bool]$Minimal, [bool]$Exited, [string[]]$Expected) {
    $actual = @(Get-Wp1ReceiverGateFailures $Observation 123 456 $Minimal $Exited)
    if (($actual -join ',') -cne ($Expected -join ',')) {
        throw "WP1 receiver gate expected [$($Expected -join ',')] but got [$($actual -join ',')]"
    }
}
$good = @{ ForegroundHwnd = 123; OwnerPid = 456; ThreadId = 789; WindowClass = 'WindowsForms10.Window'; Layout = '04090409' }
Assert-ReceiverFailures $good $false $false @()
$sample = $good.Clone(); $sample.ForegroundHwnd = 0
Assert-ReceiverFailures $sample $false $false @('receiver_not_foreground')
$sample = $good.Clone(); $sample.Layout = '042a042a'
Assert-ReceiverFailures $sample $false $false @('receiver_hkl_not_eng_us')
$sample = $good.Clone(); $sample.Layout = '00000409'
Assert-ReceiverFailures $sample $false $false @('receiver_hkl_not_eng_us')
$sample = $good.Clone(); $sample.Layout = ''
Assert-ReceiverFailures $sample $false $false @('receiver_hkl_not_eng_us')
$sample = $good.Clone(); $sample.OwnerPid = 999
Assert-ReceiverFailures $sample $false $false @('receiver_window_owner_mismatch')
$sample = $good.Clone(); $sample.ThreadId = 0; $sample.Layout = ''; $sample.ForegroundHwnd = 999
Assert-ReceiverFailures $sample $false $false @('receiver_window_owner_mismatch', 'receiver_not_foreground', 'receiver_hkl_not_eng_us')
Assert-ReceiverFailures $good $false $true @('receiver_exited')
Assert-ReceiverFailures $good $true $false @('receiver_window_class_mismatch')
$minimal = $good.Clone(); $minimal.WindowClass = 'Sky Auto Player Minimal ReceiveOnly V1'
Assert-ReceiverFailures $minimal $true $false @()
$minimal.Layout = '0409040c'
Assert-ReceiverFailures $minimal $true $false @('receiver_hkl_not_eng_us')
Write-Output 'LeanNativePlaybackWp1V1 negative case gates and receiver admission PASS'
