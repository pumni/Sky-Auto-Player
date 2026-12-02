param(
    [Parameter(Mandatory)]
    [string]$OutputRoot,
    [ValidateSet('frozen')]
    [string]$GuardMode = 'frozen',
    [switch]$QpcReadCounting,
    [ValidateSet('DispatchCore', 'Scheduler', 'FrameSnapshot', 'DispatchCleanupM3', 'DispatchSessionRedesignM3', 'PlaybackCoreLifecycle', 'PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3', 'PlaybackCoreLifecycleV4', 'NativeInputLifecycleV1')]
    [string]$QualificationProfile = 'DispatchCore',
    [ValidateSet('Baseline', 'Candidate')]
    [string]$SourceRole,
    [string]$SourceRoot
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Import-Module (Join-Path $PSScriptRoot 'dispatch_harness_manifest.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'dispatch_qualification_profiles.psm1') -Force
$targetTriple = 'x86_64-pc-windows-msvc'
$profile = 'dist'
$isDispatchCleanupM3 = $QualificationProfile -eq 'DispatchCleanupM3'
$isSessionRedesignProfile = $QualificationProfile -eq 'DispatchSessionRedesignM3'
$isPlaybackCoreLifecycle = $QualificationProfile -in @('PlaybackCoreLifecycle', 'PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3', 'PlaybackCoreLifecycleV4', 'NativeInputLifecycleV1')
$isPlaybackCoreLifecycleV4 = $QualificationProfile -eq 'PlaybackCoreLifecycleV4'
$isNativeInputLifecycleV1 = $QualificationProfile -eq 'NativeInputLifecycleV1'
$usesSessionQualificationContracts = $isDispatchCleanupM3 -or $isSessionRedesignProfile -or $isPlaybackCoreLifecycle
$dispatchCleanupM3 = if ($isDispatchCleanupM3) { Get-DispatchCleanupM3Profile } else { $null }
$sessionRedesignProfile = if ($isSessionRedesignProfile) { Get-DispatchSessionRedesignM3Profile } else { $null }
$playbackCoreProfile = if ($isPlaybackCoreLifecycle) { Get-PlaybackCoreLifecycleProfileForName -Name $QualificationProfile } else { $null }
$sourceRootPath = if ($SourceRoot) { [System.IO.Path]::GetFullPath($SourceRoot) } else { $root }
$rustRoot = if ($isPlaybackCoreLifecycleV4 -or $isNativeInputLifecycleV1) { $sourceRootPath } else { Join-Path $sourceRootPath 'rust' }
$features = [System.Collections.Generic.List[string]]::new()
if ($isPlaybackCoreLifecycle) {
    foreach ($feature in $playbackCoreProfile.RequiredFeatures) { $features.Add([string]$feature) }
} else {
    $features.Add('real-input-acceptance')
}
if ($QpcReadCounting) { $features.Add('qpc-read-counting') }
$featureArgument = $features -join ','
$qualifiedProfile = $QualificationProfile -in @('Scheduler', 'FrameSnapshot', 'DispatchCleanupM3', 'DispatchSessionRedesignM3', 'PlaybackCoreLifecycle', 'PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3', 'PlaybackCoreLifecycleV4', 'NativeInputLifecycleV1')
$workloadVersion = if ($isDispatchCleanupM3) { $dispatchCleanupM3.WorkloadVersion } elseif ($isSessionRedesignProfile) { $sessionRedesignProfile.WorkloadVersion } elseif ($isPlaybackCoreLifecycle) { $playbackCoreProfile.WorkloadVersion } elseif ($QualificationProfile -eq 'FrameSnapshot') { 'frame-snapshot-v1' } elseif ($QualificationProfile -eq 'Scheduler') { 'scheduler-single-owner-v1' } else { 'dispatch-core-646-a1' }
$baseRevision = if ($isDispatchCleanupM3) { $dispatchCleanupM3.BaselineRevision } elseif ($isSessionRedesignProfile) { $sessionRedesignProfile.BaselineRevision } elseif ($isPlaybackCoreLifecycle) { $playbackCoreProfile.BaselineRevision } elseif ($QualificationProfile -eq 'FrameSnapshot') { '8a800ff07a5dc362a5ee3aaa59204ff40b6ae327' } elseif ($QualificationProfile -eq 'Scheduler') { 'b9ed666e3ddddc4952831626f1654e1cc9071a10' } else { '843cc0c6a1392dfff0ca4b017551bd1ffb180579' }
$baseTree = if ($isDispatchCleanupM3) { $dispatchCleanupM3.BaselineTree } elseif ($isSessionRedesignProfile) { $sessionRedesignProfile.BaselineTree } elseif ($isPlaybackCoreLifecycle) { $playbackCoreProfile.BaselineTree } elseif ($QualificationProfile -eq 'FrameSnapshot') { '48eec424c155e98fa1a81ad018bc832b6e6b964f' } elseif ($QualificationProfile -eq 'Scheduler') { 'f554c41b23a3969d02ed29842d4178f6143c9d86' } else { $null }
$expectedBranch = if ($isDispatchCleanupM3) { $dispatchCleanupM3.CandidateLineageBranch } elseif ($isSessionRedesignProfile) { $sessionRedesignProfile.CandidateLineageBranch } elseif ($isPlaybackCoreLifecycle) { $playbackCoreProfile.CandidateLineageBranch } elseif ($QualificationProfile -eq 'FrameSnapshot') { 'refactor/frame-snapshot-dispatch' } elseif ($QualificationProfile -eq 'Scheduler') { 'refactor/scheduler-single-owner-20261112' } else { 'perf/dispatch-core-20261109' }
$performanceTimingMarginUs = if ($isDispatchCleanupM3 -or $QualificationProfile -eq 'FrameSnapshot') { 0 } else { 500 }
$safetyTimingMarginUs = 500
$receiveOnlyObserverMode = if ($qualifiedProfile) { 'SchedulerQueuedV3Compat3' } else { 'LegacyInline' }
$receiveOnlyObserverVersion = if ($qualifiedProfile) { 'scheduler-receiveonly-queue-v3-compat3' } else { $null }
$destination = [System.IO.Path]::GetFullPath($OutputRoot)
$cargoTargetRoot = if ($usesSessionQualificationContracts) { Join-Path $destination 'cargo-target' } else { $null }
$runnerIdentity = $null

if ($isDispatchCleanupM3 -and $QpcReadCounting) {
    throw 'DispatchCleanupM3 does not permit qpc-read-counting outside a separately approved evidence protocol'
}

if ($qualifiedProfile) {
    if (-not $SourceRoot -or -not $SourceRole) {
        throw ($QualificationProfile + ' builds require -SourceRoot and -SourceRole Baseline|Candidate')
    }
} elseif ($SourceRoot -or $SourceRole) {
    throw '-SourceRoot and -SourceRole are available only with a qualified profile'
}

function Get-Sha256 {
    param([string]$Path)
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-SourceIdentity {
    if ($isDispatchCleanupM3) {
        $identity = Assert-DispatchCleanupM3SourceCheckout -SourceRoot $sourceRootPath -SourceRole $SourceRole -RunnerRoot $root
        return [ordered]@{
            revision = $identity.revision; tree = $identity.tree; branch = $identity.branch; root = $identity.root
            checkout = $identity.checkout; clean = $identity.clean
        }
    }
    if ($isSessionRedesignProfile) {
        $identity = Assert-DispatchSessionRedesignM3SourceCheckout -SourceRoot $sourceRootPath -SourceRole $SourceRole -RunnerRoot $root
        return [ordered]@{
            revision = $identity.revision; tree = $identity.tree; branch = $identity.branch; root = $identity.root
            checkout = $identity.checkout; clean = $identity.clean
        }
    }
    if ($isPlaybackCoreLifecycle) {
        $identity = Assert-PlaybackCoreLifecycleSourceCheckout -SourceRoot $sourceRootPath -SourceRole $SourceRole -RunnerRoot $root -ProfileVersion $playbackCoreProfile.Version
        return [ordered]@{
            revision = $identity.revision; tree = $identity.tree; branch = $identity.branch; root = $identity.root
            checkout = $identity.checkout; clean = $identity.clean
        }
    }
    $revision = (& git -C $sourceRootPath rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve source revision' }
    $tree = (& git -C $sourceRootPath rev-parse 'HEAD^{tree}').Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve source tree' }
    $branch = ((& git -C $sourceRootPath branch --show-current) -join '').Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve source branch' }
    $changes = (& git -C $sourceRootPath status --porcelain --untracked-files=all) -join ''
    if ($LASTEXITCODE -ne 0) { throw 'could not verify source tree cleanliness' }
    if (-not [string]::IsNullOrWhiteSpace($changes)) { throw 'immutable harness builds require a clean source checkout' }
    if ($qualifiedProfile -and $SourceRole -eq 'Baseline') {
        if ($revision -ne $baseRevision -or $tree -ne $baseTree -or -not [string]::IsNullOrWhiteSpace($branch)) {
            throw ($QualificationProfile + ' baseline must be a detached checkout at the pinned base revision')
        }
    } else {
        if ($branch -ne $expectedBranch) { throw ('expected branch ' + $expectedBranch + ', got ' + $branch) }
        & git -C $sourceRootPath merge-base --is-ancestor $baseRevision HEAD
        if ($LASTEXITCODE -ne 0) { throw ('source revision is not descended from ' + $baseRevision) }
    }
    [ordered]@{ revision = $revision; tree = $tree; branch = $branch; root = $sourceRootPath }
}

function ConvertTo-DispatchCleanupM3CheckoutManifest {
    param($Identity)
    [ordered]@{
        root = $Identity.root
        top_level = $Identity.checkout.top_level
        git_dir = $Identity.checkout.git_dir
        git_common_dir = $Identity.checkout.git_common_dir
        revision = $Identity.revision
        tree = $Identity.tree
        branch = $Identity.branch
        clean = $Identity.clean
    }
}

function ConvertTo-DispatchSessionRedesignM3CheckoutManifest {
    param($Identity)
    [ordered]@{
        root = $Identity.root
        top_level = $Identity.checkout.top_level
        git_dir = $Identity.checkout.git_dir
        git_common_dir = $Identity.checkout.git_common_dir
        revision = $Identity.revision
        tree = $Identity.tree
        branch = $Identity.branch
        clean = $Identity.clean
    }
}

function ConvertTo-PlaybackCoreLifecycleCheckoutManifest {
    param($Identity)
    [ordered]@{
        root = $Identity.root
        top_level = $Identity.checkout.top_level
        git_dir = $Identity.checkout.git_dir
        git_common_dir = $Identity.checkout.git_common_dir
        revision = $Identity.revision
        tree = $Identity.tree
        branch = $Identity.branch
        clean = $Identity.clean
    }
}

function Assert-PathOutsideRepository {
    param([string]$Path)
    $fullPath = [System.IO.Path]::GetFullPath($Path)
    foreach ($repositoryRoot in @($root, $sourceRootPath) | Select-Object -Unique) {
        $fullRoot = [System.IO.Path]::GetFullPath($repositoryRoot).TrimEnd('\')
        $rootPrefix = $fullRoot + '\'
        if ([string]::Equals($fullPath.TrimEnd('\'), $fullRoot, [System.StringComparison]::OrdinalIgnoreCase) -or
            $fullPath.StartsWith($rootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
            throw 'output root must be outside the source checkout'
        }
    }
}

Assert-PathOutsideRepository $destination
if (Test-Path -LiteralPath $destination) {
    if ((Get-ChildItem -LiteralPath $destination -Force | Measure-Object).Count -ne 0) {
        throw 'output root must be absent or empty'
    }
} else {
    New-Item -ItemType Directory -Path $destination | Out-Null
}

$runnerIdentity = if ($isDispatchCleanupM3) { Get-DispatchCleanupM3RunnerIdentity -RunnerRoot $root } elseif ($isSessionRedesignProfile) { Get-DispatchSessionRedesignM3RunnerIdentity -RunnerRoot $root } elseif ($isPlaybackCoreLifecycle) { Get-PlaybackCoreLifecycleRunnerIdentity -RunnerRoot $root -ProfileVersion $playbackCoreProfile.Version } else { $null }
$priorCargoTargetDir = $env:CARGO_TARGET_DIR
$source = $null
$rustcVersion = $null
$cargoVersion = $null
$cleanExit = 1
$buildExit = 1
$minimalBuildExit = if ($isPlaybackCoreLifecycleV4) { 1 } else { $null }
$cleanOutput = @()
$buildOutput = @()
$minimalBuildOutput = @()
$sourceManifest = Join-Path $rustRoot 'Cargo.toml'
$cargoCleanCommand = 'cargo clean --manifest-path "' + $sourceManifest + '" --profile ' + $profile + ' --target ' + $targetTriple
$cargoBuildCommand = 'cargo build --locked --manifest-path "' + $sourceManifest + '" -p sky_player --profile ' + $profile + ' --target ' + $targetTriple + ' --features ' + $featureArgument + ' --bin rt-native-acceptance'
$buildLog = Join-Path $destination 'build.log'
$minimalBuildLog = Join-Path $destination 'minimal-receiver-build.log'

if ($usesSessionQualificationContracts) {
    $env:CARGO_TARGET_DIR = $cargoTargetRoot
    Push-Location -LiteralPath $rustRoot
}
try {
    $source = Get-SourceIdentity
    $rustcVersion = (& rustc -Vv) -join [Environment]::NewLine
    if ($LASTEXITCODE -ne 0) { throw 'could not identify active rustc version' }
    $cargoVersion = (& cargo --version).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not identify active cargo version' }
    if ($usesSessionQualificationContracts -and
        ($rustcVersion -notmatch '(?m)^release: 1\.99\.1\r?$' -or
            $rustcVersion -notmatch '(?m)^host: x86_64-pc-windows-msvc\r?$' -or
            $cargoVersion -notmatch '^cargo 1\.99\.1(?:\s|$)')) {
        throw ($QualificationProfile + ' requires Rust/Cargo 1.99.1 for the Windows MSVC host')
    }

    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $cleanOutput = @(& cargo clean --manifest-path (Join-Path $rustRoot 'Cargo.toml') --profile $profile --target $targetTriple 2>&1)
    $cleanExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    $cleanOutput | Set-Content -LiteralPath (Join-Path $destination 'clean.log') -Encoding UTF8
    if ($cleanExit -ne 0) { throw ('cargo clean failed with exit code ' + $cleanExit) }

    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $buildOutput = @(& cargo build --locked --manifest-path (Join-Path $rustRoot 'Cargo.toml') -p sky_player --profile $profile --target $targetTriple --features $featureArgument --bin rt-native-acceptance 2>&1)
    $buildExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    $buildOutput | Set-Content -LiteralPath $buildLog -Encoding UTF8
    if ($buildExit -ne 0) { throw ('cargo build failed with exit code ' + $buildExit) }
    if ($isPlaybackCoreLifecycleV4) {
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = 'Continue'
        $minimalBuildOutput = @(& cargo build --locked --manifest-path $sourceManifest -p sky_dispatch_win32 --profile $profile --target $targetTriple --features test-support --example lean-receive-only 2>&1)
        $minimalBuildExit = $LASTEXITCODE
        $ErrorActionPreference = $prevEap
        $minimalBuildOutput | Set-Content -LiteralPath $minimalBuildLog -Encoding UTF8
        if ($minimalBuildExit -ne 0) { throw ('minimal ReceiveOnly build failed with exit code ' + $minimalBuildExit) }
    }
} finally {
    if ($usesSessionQualificationContracts) {
        Pop-Location
        $env:CARGO_TARGET_DIR = $priorCargoTargetDir
    }
}

$sourceAfterBuild = Get-SourceIdentity
if ($sourceAfterBuild.revision -ne $source.revision -or $sourceAfterBuild.tree -ne $source.tree) {
    throw 'source identity changed during immutable harness build'
}
$builtBinary = if ($usesSessionQualificationContracts) { Join-Path $cargoTargetRoot ($targetTriple + '\dist\rt-native-acceptance.exe') } else { Join-Path $rustRoot ('target\' + $targetTriple + '\dist\rt-native-acceptance.exe') }
if (-not (Test-Path -LiteralPath $builtBinary -PathType Leaf)) { throw 'cargo build did not produce the expected Windows dist harness' }
$binaryPath = Join-Path $destination 'rt-native-acceptance.exe'
Copy-Item -LiteralPath $builtBinary -Destination $binaryPath
$binaryHash = Get-Sha256 $binaryPath
$minimalBinaryPath = $null
$minimalBinaryHash = $null
if ($isPlaybackCoreLifecycleV4) {
    $builtMinimalBinary = Join-Path $cargoTargetRoot ($targetTriple + '\dist\examples\lean-receive-only.exe')
    if (-not (Test-Path -LiteralPath $builtMinimalBinary -PathType Leaf)) { throw 'cargo build did not produce the expected V4 minimal ReceiveOnly executable' }
    $minimalBinaryPath = Join-Path $destination 'lean-receive-only.exe'
    Copy-Item -LiteralPath $builtMinimalBinary -Destination $minimalBinaryPath
    $minimalBinaryHash = Get-Sha256 $minimalBinaryPath
}
$builderHash = Get-Sha256 $PSCommandPath
$builderCopy = Join-Path $destination 'build_dispatch_core_harness.ps1'
Copy-Item -LiteralPath $PSCommandPath -Destination $builderCopy
$runnerScriptProvenance = @()
if ($usesSessionQualificationContracts) {
    $runnerIdentityAfterBuild = if ($isDispatchCleanupM3) { Get-DispatchCleanupM3RunnerIdentity -RunnerRoot $root } elseif ($isSessionRedesignProfile) { Get-DispatchSessionRedesignM3RunnerIdentity -RunnerRoot $root } else { Get-PlaybackCoreLifecycleRunnerIdentity -RunnerRoot $root -ProfileVersion $playbackCoreProfile.Version }
    if ($runnerIdentityAfterBuild.revision -ne $runnerIdentity.revision -or $runnerIdentityAfterBuild.tree -ne $runnerIdentity.tree) {
        throw 'runner source identity changed during immutable harness build'
    }
    $provenanceRoot = Join-Path $destination 'runner-provenance'
    $runnerPaths = if ($isDispatchCleanupM3) { @($dispatchCleanupM3.RunnerProvenancePaths) } elseif ($isSessionRedesignProfile) { @($sessionRedesignProfile.RunnerProvenancePaths) } else { @($playbackCoreProfile.RunnerProvenancePaths) }
    foreach ($relativePath in $runnerPaths) {
        $runnerFile = Join-Path $root ($relativePath.Replace('/', '\'))
        if (-not (Test-Path -LiteralPath $runnerFile -PathType Leaf)) { throw ('runner provenance source is missing: ' + $relativePath) }
        $evidenceRelativePath = 'runner-provenance/' + $relativePath.Replace('/', '\')
        $evidenceFile = Join-Path $destination ($evidenceRelativePath.Replace('/', '\'))
        $evidenceDirectory = Split-Path -Parent $evidenceFile
        New-Item -ItemType Directory -Force -Path $evidenceDirectory | Out-Null
        Copy-Item -LiteralPath $runnerFile -Destination $evidenceFile
        $sourceHash = Get-Sha256 $runnerFile
        if ((Get-Sha256 $evidenceFile) -ne $sourceHash) { throw ('runner provenance copy changed during build: ' + $relativePath) }
        $runnerScriptProvenance += [ordered]@{
            source_path = $relativePath
            evidence_path = $evidenceRelativePath
            sha256 = $sourceHash
        }
    }
}
$manifest = [ordered]@{
    schema_version = if ($isSessionRedesignProfile) { $sessionRedesignProfile.HarnessManifestSchemaVersion } elseif ($isPlaybackCoreLifecycle) { $playbackCoreProfile.HarnessManifestSchemaVersion } else { 1 }
    binary_name = 'rt-native-acceptance.exe'
    binary_path = $binaryPath
    binary_sha256 = $binaryHash
    source_revision = $source.revision
    source_tree_sha = $source.tree
    source_branch = $source.branch
    qualification_profile = $QualificationProfile
    source_role = if ($qualifiedProfile) { $SourceRole } else { $null }
    source_root = $source.root
    base_source_revision = if ($qualifiedProfile) { $baseRevision } else { $null }
    base_source_tree_sha = if ($qualifiedProfile) { $baseTree } else { $null }
    source_tree_clean = $true
    clean_build = $true
    cargo_profile = $profile
    cargo_features = $features.ToArray()
    qpc_read_counting = [bool]$QpcReadCounting
    observer_mode = 'qualification-on'
    receiveonly_observer_mode = $receiveOnlyObserverMode
    receiveonly_observer_version = $receiveOnlyObserverVersion
    guard_mode = $GuardMode
    workload_version = $workloadVersion
    performance_timing_margin_us = $performanceTimingMarginUs
    safety_timing_margin_us = $safetyTimingMarginUs
    target = $targetTriple
    rustc_version = $rustcVersion.Trim()
    cargo_version = $cargoVersion
    cargo_clean_command = $cargoCleanCommand
    cargo_clean_exit_code = $cleanExit
    cargo_build_command = $cargoBuildCommand
    cargo_build_exit_code = $buildExit
    builder_script_path = $PSCommandPath
    builder_script_sha256 = $builderHash
    built_utc = [DateTimeOffset]::UtcNow.ToString('O')
}
$manifestPath = Join-Path $destination 'manifest.json'
if ($isDispatchCleanupM3) {
    $manifest['baseline_source_revision'] = $dispatchCleanupM3.BaselineRevision
    $manifest['baseline_source_tree_sha'] = $dispatchCleanupM3.BaselineTree
    $manifest['candidate_source_revision'] = $dispatchCleanupM3.CandidateRevision
    $manifest['candidate_source_tree_sha'] = $dispatchCleanupM3.CandidateTree
    $manifest['source_checkout_identity'] = ConvertTo-DispatchCleanupM3CheckoutManifest $source
    $manifest['output_root'] = $destination
    $manifest['cargo_target_dir'] = $cargoTargetRoot
    $manifest['target_identity'] = $targetTriple
    $manifest['receiveonly_observer_schema_version'] = $dispatchCleanupM3.ObserverSchemaVersion
    $manifest['receiveonly_observer_event_schema_version'] = $dispatchCleanupM3.ObserverEventSchemaVersion
    $manifest['runner_source_revision'] = $runnerIdentity.revision
    $manifest['runner_source_tree_sha'] = $runnerIdentity.tree
    $manifest['runner_source_branch'] = $runnerIdentity.branch
    $manifest['runner_source_root'] = $runnerIdentity.root
    $manifest['runner_source_clean'] = $runnerIdentity.clean
    $manifest['runner_source_checkout_identity'] = ConvertTo-DispatchCleanupM3CheckoutManifest $runnerIdentity
    $manifest['candidate_lineage_branch'] = $runnerIdentity.candidate_lineage_branch
    $manifest['candidate_lineage_tip_revision'] = $runnerIdentity.candidate_lineage_tip_revision
    $manifest['candidate_lineage_verified'] = $runnerIdentity.candidate_lineage_verified
    $manifest['runner_script_provenance'] = $runnerScriptProvenance
    $manifest['manifest_path'] = $manifestPath
    Assert-DispatchCleanupM3ManifestIdentity -Manifest $manifest -ExpectedRole $SourceRole -RepositoryRoot $root | Out-Null
}
if ($isSessionRedesignProfile) {
    $cargoLockPath = Join-Path $sourceRootPath 'rust\Cargo.lock'
    if (-not (Test-Path -LiteralPath $cargoLockPath -PathType Leaf)) { throw 'DispatchSessionRedesignM3 source checkout is missing rust/Cargo.lock' }
    $manifest['baseline_source_revision'] = $sessionRedesignProfile.BaselineRevision
    $manifest['baseline_source_tree_sha'] = $sessionRedesignProfile.BaselineTree
    $manifest['candidate_source_revision'] = $runnerIdentity.revision
    $manifest['candidate_source_tree_sha'] = $runnerIdentity.tree
    $manifest['source_checkout_identity'] = ConvertTo-DispatchSessionRedesignM3CheckoutManifest $source
    $manifest['output_root'] = $destination
    $manifest['cargo_target_dir'] = $cargoTargetRoot
    $manifest['target_identity'] = $targetTriple
    $manifest['cargo_lock_path'] = $cargoLockPath
    $manifest['cargo_lock_sha256'] = Get-Sha256 $cargoLockPath
    $manifest['receiveonly_observer_schema_version'] = $sessionRedesignProfile.ObserverSchemaVersion
    $manifest['receiveonly_observer_event_schema_version'] = $sessionRedesignProfile.ObserverEventSchemaVersion
    $manifest['runner_source_revision'] = $runnerIdentity.revision
    $manifest['runner_source_tree_sha'] = $runnerIdentity.tree
    $manifest['runner_source_branch'] = $runnerIdentity.branch
    $manifest['runner_source_root'] = $runnerIdentity.root
    $manifest['runner_source_clean'] = $runnerIdentity.clean
    $manifest['runner_source_checkout_identity'] = ConvertTo-DispatchSessionRedesignM3CheckoutManifest $runnerIdentity
    $manifest['candidate_lineage_branch'] = $runnerIdentity.candidate_lineage_branch
    $manifest['candidate_lineage_tip_revision'] = $runnerIdentity.candidate_lineage_tip_revision
    $manifest['candidate_lineage_verified'] = $runnerIdentity.candidate_lineage_verified
    $manifest['runner_script_provenance'] = $runnerScriptProvenance
    $manifest['manifest_path'] = $manifestPath
    Assert-DispatchSessionRedesignM3ManifestIdentity -Manifest $manifest -ExpectedRole $SourceRole -RepositoryRoot $root | Out-Null
}
if ($isPlaybackCoreLifecycle) {
    $cargoLockPath = if ($isPlaybackCoreLifecycleV4 -or $isNativeInputLifecycleV1) { Join-Path $sourceRootPath 'Cargo.lock' } else { Join-Path $sourceRootPath 'rust\Cargo.lock' }
    if (-not (Test-Path -LiteralPath $cargoLockPath -PathType Leaf)) { throw 'PlaybackCoreLifecycle source checkout is missing rust/Cargo.lock' }
    $manifest['baseline_source_revision'] = $playbackCoreProfile.BaselineRevision
    $manifest['baseline_source_tree_sha'] = $playbackCoreProfile.BaselineTree
    $manifest['candidate_source_revision'] = $runnerIdentity.revision
    $manifest['candidate_source_tree_sha'] = $runnerIdentity.tree
    $manifest['source_checkout_identity'] = ConvertTo-PlaybackCoreLifecycleCheckoutManifest $source
    $manifest['output_root'] = $destination
    $manifest['cargo_target_dir'] = $cargoTargetRoot
    $manifest['target_identity'] = $playbackCoreProfile.TargetIdentity
    $manifest['target_identity_status'] = 'NOT_RUN'
    $manifest['qualification_plan'] = [ordered]@{
        loads = @($playbackCoreProfile.LoadCells)
        performance_workloads = @($playbackCoreProfile.PerformanceWorkloads)
        safety_scenarios = @($playbackCoreProfile.SafetyScenarios)
        pair_count = $playbackCoreProfile.PairCount
        pair_order = $playbackCoreProfile.PairOrder
        sample_seconds = $playbackCoreProfile.SampleSeconds
        statistics = @($playbackCoreProfile.Statistics)
        metrics = @($playbackCoreProfile.Metrics)
        native_status = 'NOT_RUN'
        characterization_widths = @($playbackCoreProfile.CharacterizationWidths)
        characterization_runs_per_width = $playbackCoreProfile.CharacterizationRunsPerWidth
        characterization_width_order = @($playbackCoreProfile.CharacterizationWidthOrder)
        characterization_onset_count = $playbackCoreProfile.CharacterizationOnsetCount
        characterization_cadence_us = $playbackCoreProfile.CharacterizationCadenceUs
        timing_receiver = $playbackCoreProfile.TimingReceiver
        physical_execution_status = if ($isPlaybackCoreLifecycleV4) { 'LOCKED_WP4B_AUTHORIZATION_REQUIRED' } elseif ($isNativeInputLifecycleV1) { 'LOCKED_NO_EXECUTION_ENTRY' } else { 'NOT_RUN' }
        authored_stream_parity_contract = $playbackCoreProfile.AuthoredStreamParityContract
        authored_stream_parity_status = if ($isNativeInputLifecycleV1) { 'REQUIRES_BOTH_ROLE_PLAN_DIGEST_PREFLIGHT' } else { 'NOT_APPLICABLE' }
    }
    if ($isNativeInputLifecycleV1) {
        $manifest['qualification_plan'].Remove('characterization_runs_per_width')
        $manifest['qualification_plan']['characterization_pairs_per_width_load_cell'] = $playbackCoreProfile.CharacterizationPairsPerWidthLoadCell
    }
    $manifest['cargo_lock_path'] = $cargoLockPath
    $manifest['cargo_lock_sha256'] = Get-Sha256 $cargoLockPath
    if ($isPlaybackCoreLifecycleV4) {
        $manifest['minimal_receiver_path'] = $minimalBinaryPath
        $manifest['minimal_receiver_sha256'] = $minimalBinaryHash
        $manifest['minimal_receiver_build_command'] = 'cargo build --locked --manifest-path "' + $sourceManifest + '" -p sky_dispatch_win32 --profile dist --target ' + $targetTriple + ' --features test-support --example lean-receive-only'
        $manifest['minimal_receiver_build_exit_code'] = $minimalBuildExit
        $manifest['minimal_receiver_feature'] = 'test-support'
    }
    $manifest['receiveonly_observer_schema_version'] = $playbackCoreProfile.ObserverSchemaVersion
    $manifest['receiveonly_observer_event_schema_version'] = $playbackCoreProfile.ObserverEventSchemaVersion
    $manifest['runner_source_revision'] = $runnerIdentity.revision
    $manifest['runner_source_tree_sha'] = $runnerIdentity.tree
    $manifest['runner_source_branch'] = $runnerIdentity.branch
    $manifest['runner_source_root'] = $runnerIdentity.root
    $manifest['runner_source_clean'] = $runnerIdentity.clean
    $manifest['runner_source_checkout_identity'] = ConvertTo-PlaybackCoreLifecycleCheckoutManifest $runnerIdentity
    $manifest['candidate_lineage_branch'] = $runnerIdentity.candidate_lineage_branch
    $manifest['candidate_lineage_tip_revision'] = $runnerIdentity.candidate_lineage_tip_revision
    $manifest['candidate_lineage_verified'] = $runnerIdentity.candidate_lineage_verified
    if ($playbackCoreProfile.Version -eq 3) {
        $manifest['lineage_anchor_revision'] = $playbackCoreProfile.LineageAnchorRevision
        $manifest['baseline_successor_revision'] = $runnerIdentity.baseline_successor_revision
        $manifest['baseline_successor_tree_sha'] = $runnerIdentity.baseline_successor_tree_sha
        $manifest['baseline_successor_parent_revision'] = $runnerIdentity.baseline_successor_parent_revision
        $manifest['baseline_successor_ref'] = $runnerIdentity.baseline_successor_ref
        $manifest['baseline_successor_lock_sha256'] = $runnerIdentity.baseline_successor_lock_sha256
    }
    $manifest['runner_script_provenance'] = $runnerScriptProvenance
    $manifest['manifest_path'] = $manifestPath
    Assert-PlaybackCoreLifecycleManifestIdentity -Manifest $manifest -ExpectedRole $SourceRole -RepositoryRoot $root | Out-Null
}
$manifest | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $manifestPath -Encoding UTF8
$manifestHash = Get-Sha256 $manifestPath
$checksumLines = [System.Collections.Generic.List[string]]::new()
$checksumLines.Add($binaryHash + '  rt-native-acceptance.exe')
if ($minimalBinaryHash) { $checksumLines.Add($minimalBinaryHash + '  lean-receive-only.exe') }
$checksumLines.Add($manifestHash + '  manifest.json')
$checksumLines.Add($builderHash + '  build_dispatch_core_harness.ps1')
$checksumLines.Add((Get-Sha256 $buildLog) + '  build.log')
$checksumLines.Add((Get-Sha256 (Join-Path $destination 'clean.log')) + '  clean.log')
if ($isPlaybackCoreLifecycleV4) { $checksumLines.Add((Get-Sha256 $minimalBuildLog) + '  minimal-receiver-build.log') }
foreach ($entry in $runnerScriptProvenance) {
    $evidenceFile = Join-Path $destination ($entry.evidence_path.Replace('/', '\'))
    $checksumLines.Add(([string]$entry.sha256 + '  ' + [string]$entry.evidence_path.Replace('\', '/')))
}
Set-Content -LiteralPath (Join-Path $destination 'SHA256SUMS.txt') -Value $checksumLines.ToArray() -Encoding UTF8
$null = Assert-ImmutableHarnessManifestIntegrity -Manifest ($manifest | ConvertTo-Json -Depth 8 | ConvertFrom-Json) -ManifestPath $manifestPath
Write-Output ('SOURCE ' + $source.revision + ' tree=' + $source.tree)
if ($usesSessionQualificationContracts) {
    Write-Output ('RUNNER ' + $runnerIdentity.revision + ' tree=' + $runnerIdentity.tree + ' branch=' + $runnerIdentity.branch + ' candidate-lineage=' + $runnerIdentity.candidate_lineage_tip_revision)
    Write-Output ('ROLE ' + $SourceRole + ' profile=' + $QualificationProfile + ' workload=' + $workloadVersion + ' performance-margin-us=' + $performanceTimingMarginUs + ' safety-margin-us=' + $safetyTimingMarginUs)
    Write-Output ('CARGO_TARGET_DIR ' + $cargoTargetRoot)
}
Write-Output ('BINARY ' + $binaryPath + ' sha256=' + $binaryHash)
Write-Output ('MANIFEST ' + $manifestPath + ' sha256=' + $manifestHash)
