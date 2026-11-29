param(
    [Parameter(Mandatory)][ValidateSet('PlanOnly')][string]$Mode,
    [Parameter(Mandatory)][string]$ArtifactRoot,
    [Parameter(Mandatory)][string]$OutputRoot
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
. (Join-Path $PSScriptRoot 'lean_playback_wp1.ps1')

$artifact = Get-Wp1External $ArtifactRoot
$outputPath = Get-Wp1External $OutputRoot
$relative = [IO.Path]::GetRelativePath($artifact, $outputPath)
if ($artifact -ieq $outputPath -or (-not [IO.Path]::IsPathRooted($relative) -and -not $relative.StartsWith('..\')) -or
    (Test-Path -LiteralPath $artifact) -or (Test-Path -LiteralPath $outputPath)) {
    throw 'WP1 needs fresh separate artifact and evidence roots'
}
Push-Location $root
try {
    $source = Get-Wp1Source
    $machine = Get-Wp1Machine
    [void][IO.Directory]::CreateDirectory($artifact)
    $target = Join-Path $artifact 'target'
    & cargo build --locked --profile dist --target $Wp1Target --target-dir $target -p sky_player --features real-input-acceptance --bin rt-native-acceptance
    if ($LASTEXITCODE -ne 0) { throw 'WP1 dist sender build failed' }
    & cargo build --locked --profile dist --target $Wp1Target --target-dir $target -p sky_dispatch_win32 --features test-support --example lean-receive-only
    if ($LASTEXITCODE -ne 0) { throw 'WP1 dist minimal receiver build failed' }
    if (-not (Test-Wp1Snapshot $source (Get-Wp1Source)) -or -not (Test-Wp1Snapshot $machine (Get-Wp1Machine))) {
        throw 'WP1 source or machine changed during build'
    }
    $files = [ordered]@{}
    foreach ($file in $Wp1Files) { $files[$file] = Get-Wp1Hash (Join-Path $root $file) }
    function Get-BuildArtifact([string]$Path) {
        $path = Get-Wp1External $Path
        $stream = [IO.File]::OpenRead($path)
        try { if ($stream.ReadByte() -ne 0x4d -or $stream.ReadByte() -ne 0x5a) { throw 'WP1 artifact is not PE' } }
        finally { $stream.Dispose() }
        [ordered]@{ path = $path; sha256 = Get-Wp1Hash $path }
    }
    $manifest = [ordered]@{
        schema = 1; profile = $Wp1Profile; source = $source; machine = $machine
        build_provenance = 'fresh_pinned_dist_build'; cargo_profile = 'dist'; target = $Wp1Target
        sender_features = 'real-input-acceptance'; receiver_features = 'test-support'
        artifact_root = $artifact; output_root = $outputPath; files = $files
        sender = Get-BuildArtifact (Join-Path $target "$Wp1Target\dist\rt-native-acceptance.exe")
        minimal = Get-BuildArtifact (Join-Path $target "$Wp1Target\dist\examples\lean-receive-only.exe")
        winforms_host = Get-BuildArtifact (Join-Path $PSHOME 'pwsh.exe')
    }
    $manifestPath = Join-Path $artifact 'manifest.json'
    $manifest | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $manifestPath -Encoding utf8
    $manifestHash = Get-Wp1Hash $manifestPath
    $rows = @(Get-Wp1Rows)
    $case = Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'
    $preflights = @(foreach ($row in $rows) {
        # Run the actual case authority in a child shell, then read the sole JSON result.
        $result = & (Join-Path $PSHOME 'pwsh.exe') -NoProfile -CommandWithArgs '
            & $args[0] -QualificationProfile LeanNativePlaybackWp1V1 -PreflightOnly -Scenario chord-width-pilot-v1 -Workload chord-width-pilot-v1 -GameFps 60 -PilotChordWidth ([int]$args[1]) -TimingMarginUs 500 -TimingObserverForQualification -SampleSeconds 15 -Wp1Row $args[2] -HarnessManifestPath $args[3] -OutputRoot $args[4] | ConvertTo-Json -Compress
        ' $case $row.width $row.id $manifestPath $outputPath
        if ($LASTEXITCODE -ne 0) { throw "WP1 preflight failed for $($row.id)" }
        $proof = $result | ConvertFrom-Json
        if ($proof.id -cne $row.id -or $proof.status -cne 'CASE_PREFLIGHT_ONLY PASS' -or
            $proof.output_created -ne $false -or $proof.receiver_started -ne $false -or
            $proof.harness_started -ne $false -or (Test-Path -LiteralPath $outputPath)) {
            throw "WP1 unexpected preflight result for $($row.id)"
        }
        $proof
    })
    if ($preflights.Count -ne 36) { throw 'WP1 incomplete preflights' }
    Assert-Wp1Inputs
    $plan = [ordered]@{
        schema = 1; profile = $Wp1Profile; mode = $Mode; execution_authorized = $false; native_status = 'NOT RUN'
        manifest_sha256 = $manifestHash; machine = $machine
        workload = [ordered]@{ fps = 60; hold_us = 17167; margin_us = 500; onsets = 150; cadence_us = 100000; quiet = $true }
        rows = $rows; preflights = $preflights
    }
    $planPath = Join-Path $artifact 'plan.json'
    $plan | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $planPath -Encoding utf8
    [pscustomobject]@{
        plan_path = $planPath; plan_sha256 = Get-Wp1Hash $planPath
        manifest_path = $manifestPath; manifest_sha256 = $manifestHash
        preflights = $preflights.Count; native_status = $plan.native_status
    } | ConvertTo-Json
} finally { Pop-Location }
