param(
    [Parameter(Mandatory)]
    [ValidateSet('Canary', 'Smoke', 'Compare', 'Final')]
    [string]$Stage,
    [ValidateSet('DispatchCore', 'Scheduler', 'FrameSnapshot', 'DispatchCleanupM3', 'DispatchSessionRedesignM3', 'PlaybackCoreLifecycle', 'PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3', 'NativeInputLifecycleV1')]
    [string]$QualificationProfile = 'DispatchCore',
    [Parameter(Mandatory)]
    [string]$CandidateManifest,
    [string]$ControlManifest,
    [string]$AuthoredStreamParityEvidencePath,
    [string]$NativeInputPlanPath,
    [string]$ExpectedNativeInputPlanSha256,
    [string]$ExecutionApprovalReceiptPath,
    [string]$ExpectedExecutionApprovalReceiptSha256,
    [ValidateRange(6, 6)]
    [int]$Pairs = 6,
    [ValidateRange(15, 15)]
    [int]$SampleSeconds = 15,
    [ValidateSet(0, 500)]
    [int]$TimingMarginUs = 500,
    [Parameter(Mandatory)]
    [string]$OutputRoot,
    [switch]$PlanOnly,
    [switch]$OwnerApprovedReceiveOnlyRun
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
Set-StrictMode -Version Latest
Import-Module (Join-Path $PSScriptRoot 'dispatch_pair_screen.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'dispatch_harness_manifest.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'dispatch_qualification_profiles.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'dispatch_qualification_report.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'dispatch_qualification_orchestration.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'lib\playback_core_lifecycle_collector.psm1') -Force

$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$isDispatchCleanupM3 = $QualificationProfile -eq 'DispatchCleanupM3'
$isSessionRedesignProfile = $QualificationProfile -eq 'DispatchSessionRedesignM3'
$isPlaybackCoreLifecycle = $QualificationProfile -in @('PlaybackCoreLifecycle', 'PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3', 'NativeInputLifecycleV1')
$isNativeInputLifecycleV1 = $QualificationProfile -eq 'NativeInputLifecycleV1'
if ($isNativeInputLifecycleV1) {
    if ($PlanOnly -and ($OwnerApprovedReceiveOnlyRun -or $NativeInputPlanPath -or $ExpectedNativeInputPlanSha256 -or
        $ExecutionApprovalReceiptPath -or $ExpectedExecutionApprovalReceiptSha256)) {
        throw 'NativeInputLifecycleV1 PlanOnly rejects execution authorization and supplied execution artifacts'
    }
    if (-not $PlanOnly -and (-not $OwnerApprovedReceiveOnlyRun -or
        $Stage -notin @('Canary', 'Final') -or
        [string]::IsNullOrWhiteSpace($NativeInputPlanPath) -or
        $ExpectedNativeInputPlanSha256 -notmatch '^[0-9a-f]{64}$' -or
        [string]::IsNullOrWhiteSpace($ExecutionApprovalReceiptPath) -or
        $ExpectedExecutionApprovalReceiptSha256 -notmatch '^[0-9a-f]{64}$')) {
        throw 'NativeInputLifecycleV1 execution is default-denied; it requires the Owner gate, exact external plan/receipt paths and independent hashes, and a Canary or Final Leader order'
    }
} else {
    if (-not [string]::IsNullOrWhiteSpace($AuthoredStreamParityEvidencePath)) {
        throw '-AuthoredStreamParityEvidencePath is restricted to NativeInputLifecycleV1'
    }
    if ($NativeInputPlanPath -or $ExpectedNativeInputPlanSha256 -or $ExecutionApprovalReceiptPath -or $ExpectedExecutionApprovalReceiptSha256) {
        throw 'NativeInputLifecycleV1 plan and approval parameters are restricted to that profile'
    }
}
$qualificationReportSchemaVersion = Get-QualificationReportSchemaVersion -Profile $QualificationProfile
$usesSessionQualificationContracts = $isDispatchCleanupM3 -or $isSessionRedesignProfile
$dispatchCleanupM3 = if ($isDispatchCleanupM3) { Get-DispatchCleanupM3Profile } else { $null }
$sessionRedesignProfile = if ($isSessionRedesignProfile) { Get-DispatchSessionRedesignM3Profile } else { $null }
$playbackCoreProfile = if ($isPlaybackCoreLifecycle) { Get-PlaybackCoreLifecycleProfileForName -Name $QualificationProfile } else { $null }
$qualifiedProfile = $QualificationProfile -in @('Scheduler', 'FrameSnapshot', 'DispatchCleanupM3', 'DispatchSessionRedesignM3', 'PlaybackCoreLifecycle', 'PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3', 'NativeInputLifecycleV1')
$baseRevision = if ($isDispatchCleanupM3) { $dispatchCleanupM3.BaselineRevision } elseif ($isSessionRedesignProfile) { $sessionRedesignProfile.BaselineRevision } elseif ($isPlaybackCoreLifecycle) { $playbackCoreProfile.BaselineRevision } elseif ($QualificationProfile -eq 'FrameSnapshot') { '8a800ff07a5dc362a5ee3aaa59204ff40b6ae327' } elseif ($QualificationProfile -eq 'Scheduler') { 'b9ed666e3ddddc4952831626f1654e1cc9071a10' } else { '843cc0c6a1392dfff0ca4b017551bd1ffb180579' }
$baseTree = if ($isDispatchCleanupM3) { $dispatchCleanupM3.BaselineTree } elseif ($isSessionRedesignProfile) { $sessionRedesignProfile.BaselineTree } elseif ($isPlaybackCoreLifecycle) { $playbackCoreProfile.BaselineTree } elseif ($QualificationProfile -eq 'FrameSnapshot') { '48eec424c155e98fa1a81ad018bc832b6e6b964f' } elseif ($QualificationProfile -eq 'Scheduler') { 'f554c41b23a3969d02ed29842d4178f6143c9d86' } else { $null }
$expectedBranch = if ($isDispatchCleanupM3) { $dispatchCleanupM3.CandidateLineageBranch } elseif ($isSessionRedesignProfile) { $sessionRedesignProfile.CandidateLineageBranch } elseif ($isPlaybackCoreLifecycle) { $playbackCoreProfile.CandidateLineageBranch } elseif ($QualificationProfile -eq 'FrameSnapshot') { 'refactor/frame-snapshot-dispatch' } elseif ($QualificationProfile -eq 'Scheduler') { 'refactor/scheduler-single-owner-20261112' } else { 'perf/dispatch-core-20261109' }
$expectedWorkloadVersion = if ($isDispatchCleanupM3) { $dispatchCleanupM3.WorkloadVersion } elseif ($isSessionRedesignProfile) { $sessionRedesignProfile.WorkloadVersion } elseif ($isPlaybackCoreLifecycle) { $playbackCoreProfile.WorkloadVersion } elseif ($QualificationProfile -eq 'FrameSnapshot') { 'frame-snapshot-v1' } elseif ($QualificationProfile -eq 'Scheduler') { 'scheduler-single-owner-v1' } else { 'dispatch-core-646-a1' }
$caseRunner = Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'
$manifestBuilder = Join-Path $PSScriptRoot 'build_dispatch_core_harness.ps1'
$manifestValidator = Join-Path $PSScriptRoot 'dispatch_harness_manifest.psm1'
$reportProjectionModule = Join-Path $PSScriptRoot 'dispatch_qualification_report.psm1'
$orchestrationModule = Join-Path $PSScriptRoot 'dispatch_qualification_orchestration.psm1'
$playbackLifecycleCollectorModule = Join-Path $PSScriptRoot 'lib\playback_core_lifecycle_collector.psm1'
$candidateManifestPath = [System.IO.Path]::GetFullPath($CandidateManifest)
$controlManifestPath = if ($ControlManifest) { [System.IO.Path]::GetFullPath($ControlManifest) } else { $null }
$evidenceRoot = [System.IO.Path]::GetFullPath($OutputRoot)
$zipPath = $evidenceRoot.TrimEnd('\') + '.zip'
$runId = 'dispatch-core-' + $Stage.ToLowerInvariant() + '-' + (Get-Date -Format 'yyyyMMddTHHmmss') + '-' + [guid]::NewGuid().ToString('N').Substring(0, 8)
$sessionRoot = Join-Path $evidenceRoot 'sessions'
$runRows = [System.Collections.Generic.List[object]]::new()
$failureRows = [System.Collections.Generic.List[object]]::new()
$commandRows = [System.Collections.Generic.List[string]]::new()
$candidate = $null
$control = $null
$head = $null
$tree = $null
$runnerIdentity = $null
$exitCode = 0
$stoppedAtFirstNativeFailure = $false
$nativeExecutionAdmissionComplete = $false
$nativeCampaignAdmissionCapReached = $false
$nativeCampaignAdmissionElapsedSeconds = $null
$runnerFailureArtifacts = $null

function Get-Sha256 {
    param([string]$Path)
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-OutsideRepository {
    param([string]$Path, [string]$Label)
    $full = [System.IO.Path]::GetFullPath($Path)
    $rootFull = [System.IO.Path]::GetFullPath($root).TrimEnd('\')
    $rootPrefix = $rootFull + '\'
    if ([string]::Equals($full.TrimEnd('\'), $rootFull, [System.StringComparison]::OrdinalIgnoreCase) -or
        $full.StartsWith($rootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw ($Label + ' must be outside the source checkout')
    }
}

function Assert-AbsolutePath {
    param([string]$Path, [string]$Label)
    if (-not [System.IO.Path]::IsPathRooted($Path)) { throw ($Label + ' must be an absolute path') }
}

function Get-OptionalProperty {
    param($Object, [string]$Name)
    if ($null -eq $Object) { return $null }
    if ($Object -is [System.Collections.IDictionary]) {
        if ($Object.Contains($Name)) { return $Object[$Name] }
        return $null
    }
    $property = $Object.PSObject.Properties[$Name]
    if ($null -eq $property) { return $null }
    $property.Value
}

function Get-CurrentSourceIdentity {
    if ($isDispatchCleanupM3) {
        $script:runnerIdentity = Get-DispatchCleanupM3RunnerIdentity -RunnerRoot $root
        $script:head = $script:runnerIdentity.revision
        $script:tree = $script:runnerIdentity.tree
        return [ordered]@{
            branch = $script:runnerIdentity.branch
            revision = $script:runnerIdentity.revision
            tree = $script:runnerIdentity.tree
            clean = $script:runnerIdentity.clean
            runner_checkout_identity = $script:runnerIdentity.checkout
            candidate_lineage_branch = $script:runnerIdentity.candidate_lineage_branch
            candidate_lineage_tip_revision = $script:runnerIdentity.candidate_lineage_tip_revision
            candidate_lineage_verified = $script:runnerIdentity.candidate_lineage_verified
        }
    }
    if ($isSessionRedesignProfile) {
        $script:runnerIdentity = Get-DispatchSessionRedesignM3RunnerIdentity -RunnerRoot $root
        $script:head = $script:runnerIdentity.revision
        $script:tree = $script:runnerIdentity.tree
        return [ordered]@{
            branch = $script:runnerIdentity.branch
            revision = $script:runnerIdentity.revision
            tree = $script:runnerIdentity.tree
            clean = $script:runnerIdentity.clean
            runner_checkout_identity = $script:runnerIdentity.checkout
            candidate_lineage_branch = $script:runnerIdentity.candidate_lineage_branch
            candidate_lineage_tip_revision = $script:runnerIdentity.candidate_lineage_tip_revision
            candidate_lineage_verified = $script:runnerIdentity.candidate_lineage_verified
        }
    }
    if ($isPlaybackCoreLifecycle) {
        $script:runnerIdentity = Get-PlaybackCoreLifecycleRunnerIdentity -RunnerRoot $root -ProfileVersion $playbackCoreProfile.Version
        $script:head = $script:runnerIdentity.revision
        $script:tree = $script:runnerIdentity.tree
        return [ordered]@{
            branch = $script:runnerIdentity.branch
            revision = $script:runnerIdentity.revision
            tree = $script:runnerIdentity.tree
            clean = $script:runnerIdentity.clean
            runner_checkout_identity = $script:runnerIdentity.checkout
            candidate_lineage_branch = $script:runnerIdentity.candidate_lineage_branch
            candidate_lineage_tip_revision = $script:runnerIdentity.candidate_lineage_tip_revision
            candidate_lineage_verified = $script:runnerIdentity.candidate_lineage_verified
        }
    }
    $branch = ((& git -C $root branch --show-current) -join '').Trim()
    if ($LASTEXITCODE -ne 0 -or $branch -ne $expectedBranch) { throw ('expected branch ' + $expectedBranch + ', got ' + $branch) }
    $script:head = (& git -C $root rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve current source revision' }
    $script:tree = (& git -C $root rev-parse 'HEAD^{tree}').Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve current source tree' }
    $changes = (& git -C $root status --porcelain --untracked-files=all) -join ''
    if ($LASTEXITCODE -ne 0 -or -not [string]::IsNullOrWhiteSpace($changes)) { throw 'qualification requires a clean source checkout' }
    & git -C $root merge-base --is-ancestor $baseRevision HEAD
    if ($LASTEXITCODE -ne 0) { throw ('current revision is not descended from ' + $baseRevision) }
    [ordered]@{ branch = $branch; revision = $script:head; tree = $script:tree; clean = $true }
}

function Assert-SchedulerManifestIdentity {
    param($Manifest, [string]$Role, [string]$ExpectedBaseRevision, [string]$ExpectedBaseTree)
    $expectedSourceRole = if ($Role -eq 'candidate') { 'Candidate' } else { 'Baseline' }
    if ($Manifest.qualification_profile -ne 'Scheduler' -or $Manifest.source_role -ne $expectedSourceRole -or
        -not [bool]$Manifest.source_tree_clean -or
        $Manifest.base_source_revision -ne $ExpectedBaseRevision -or
        $Manifest.base_source_tree_sha -ne $ExpectedBaseTree) {
        throw ($Role + ' Scheduler manifest profile, role, base SHA, or source cleanliness is invalid')
    }
}

function Assert-SchedulerSourceRoot {
    param($Manifest, [string]$Role)
    if ($QualificationProfile -ne 'Scheduler') { return }
    Assert-SchedulerManifestIdentity -Manifest $Manifest -Role $Role -ExpectedBaseRevision $baseRevision -ExpectedBaseTree $baseTree
    $sourceRoot = [System.IO.Path]::GetFullPath([string]$Manifest.source_root)
    if (-not (Test-Path -LiteralPath (Join-Path $sourceRoot 'rust\Cargo.toml') -PathType Leaf)) {
        throw ($Role + ' Scheduler source root is missing the Rust workspace')
    }
    $revision = (& git -C $sourceRoot rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0) { throw ($Role + ' Scheduler source root is not a Git checkout') }
    $tree = (& git -C $sourceRoot rev-parse 'HEAD^{tree}').Trim()
    if ($LASTEXITCODE -ne 0) { throw ($Role + ' Scheduler source tree could not be resolved') }
    $branch = ((& git -C $sourceRoot branch --show-current) -join '').Trim()
    if ($LASTEXITCODE -ne 0) { throw ($Role + ' Scheduler source branch could not be resolved') }
    $changes = (& git -C $sourceRoot status --porcelain --untracked-files=all) -join ''
    if ($LASTEXITCODE -ne 0 -or -not [string]::IsNullOrWhiteSpace($changes)) {
        throw ($Role + ' Scheduler source root is not clean')
    }
    if ($revision -ne $Manifest.source_revision -or $tree -ne $Manifest.source_tree_sha) {
        throw ($Role + ' Scheduler manifest source SHA/tree differs from its checkout')
    }
    if ($Role -eq 'candidate') {
        if ($sourceRoot -ne $root -or $branch -ne $expectedBranch) {
            throw 'Scheduler candidate source must be the clean scheduler branch checkout'
        }
        & git -C $sourceRoot merge-base --is-ancestor $baseRevision HEAD
        if ($LASTEXITCODE -ne 0) { throw 'Scheduler candidate is not descended from the pinned base' }
    } elseif ($revision -ne $baseRevision -or $tree -ne $baseTree -or -not [string]::IsNullOrWhiteSpace($branch)) {
        throw 'Scheduler baseline must be a detached clean checkout at the pinned base SHA/tree'
    }
}

function Assert-FrameSnapshotSourceRoot {
    param($Manifest, [string]$Role)
    $sourceRole = if ($Role -eq 'candidate') { 'Candidate' } else { 'Baseline' }
    Assert-FrameSnapshotManifestIdentity -Manifest $Manifest -ExpectedRole $sourceRole
    $sourceRoot = [System.IO.Path]::GetFullPath([string]$Manifest.source_root)
    if (-not (Test-Path -LiteralPath (Join-Path $sourceRoot 'rust\Cargo.toml') -PathType Leaf)) {
        throw ($Role + ' FrameSnapshot source root is missing the Rust workspace')
    }
    $revision = (& git -C $sourceRoot rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0) { throw ($Role + ' FrameSnapshot source root is not a Git checkout') }
    $tree = (& git -C $sourceRoot rev-parse 'HEAD^{tree}').Trim()
    if ($LASTEXITCODE -ne 0) { throw ($Role + ' FrameSnapshot source tree could not be resolved') }
    $branch = ((& git -C $sourceRoot branch --show-current) -join '').Trim()
    if ($LASTEXITCODE -ne 0) { throw ($Role + ' FrameSnapshot source branch could not be resolved') }
    $changes = (& git -C $sourceRoot status --porcelain --untracked-files=all) -join ''
    if ($LASTEXITCODE -ne 0 -or -not [string]::IsNullOrWhiteSpace($changes)) {
        throw ($Role + ' FrameSnapshot source root is not clean')
    }
    if ($revision -ne $Manifest.source_revision -or $tree -ne $Manifest.source_tree_sha) {
        throw ($Role + ' FrameSnapshot manifest source SHA/tree differs from its checkout')
    }
    if ($Role -eq 'candidate') {
        if (-not [string]::Equals($sourceRoot, $root, [System.StringComparison]::OrdinalIgnoreCase) -or
            $branch -ne $expectedBranch) {
            throw 'FrameSnapshot candidate source must be the clean frame-snapshot branch checkout'
        }
        & git -C $sourceRoot merge-base --is-ancestor $baseRevision HEAD
        if ($LASTEXITCODE -ne 0) { throw 'FrameSnapshot candidate is not descended from the pinned base' }
    } elseif ($revision -ne $baseRevision -or $tree -ne $baseTree -or -not [string]::IsNullOrWhiteSpace($branch)) {
        throw 'FrameSnapshot baseline must be a detached clean checkout at the pinned base SHA/tree'
    }
}

function Assert-DispatchCleanupM3SourceRoot {
    param($Manifest, [string]$Role)
    $expectedRole = if ($Role -eq 'candidate') { 'Candidate' } else { 'Baseline' }
    Assert-DispatchCleanupM3ManifestIdentity -Manifest $Manifest -ExpectedRole $expectedRole -RepositoryRoot $root | Out-Null
    $sourceRoot = [System.IO.Path]::GetFullPath([string]$Manifest.source_root)
    $identity = Get-DispatchM3GitCheckoutIdentity $sourceRoot
    if (-not $identity.clean -or $identity.revision -ne $Manifest.source_revision -or
        $identity.tree -ne $Manifest.source_tree_sha -or $identity.branch -ne '' -or
        $identity.root -ne [string]$Manifest.source_checkout_identity.root -or
        $identity.checkout.top_level -ne [string]$Manifest.source_checkout_identity.top_level -or
        $identity.checkout.git_dir -ne [string]$Manifest.source_checkout_identity.git_dir -or
        $identity.checkout.git_common_dir -ne [string]$Manifest.source_checkout_identity.git_common_dir -or
        $identity.checkout.git_common_dir -ne [string]$script:runnerIdentity.checkout.git_common_dir) {
        throw ('DispatchCleanupM3 ' + $expectedRole + ' manifest source SHA/tree/checkout differs from its clean detached worktree')
    }
    Assert-DispatchCleanupM3RunnerProvenance -Manifest $Manifest -RunnerIdentity $script:runnerIdentity -RunnerRoot $root | Out-Null
}

function Assert-DispatchSessionRedesignM3SourceRoot {
    param($Manifest, [string]$Role)
    $expectedRole = if ($Role -eq 'candidate') { 'Candidate' } else { 'Baseline' }
    Assert-DispatchSessionRedesignM3ManifestIdentity -Manifest $Manifest -ExpectedRole $expectedRole -RepositoryRoot $root | Out-Null
    $sourceRoot = [System.IO.Path]::GetFullPath([string]$Manifest.source_root)
    $identity = Assert-DispatchSessionRedesignM3SourceCheckout -SourceRoot $sourceRoot -SourceRole $expectedRole -RunnerRoot $root
    if ($identity.revision -ne $Manifest.source_revision -or
        $identity.tree -ne $Manifest.source_tree_sha -or
        $identity.checkout.git_dir -ne [string]$Manifest.source_checkout_identity.git_dir -or
        $identity.checkout.git_common_dir -ne [string]$Manifest.source_checkout_identity.git_common_dir) {
        throw ('DispatchSessionRedesignM3 ' + $expectedRole + ' manifest source SHA/tree/checkout differs from its clean detached worktree')
    }
    Assert-DispatchSessionRedesignM3RunnerProvenance -Manifest $Manifest -RunnerIdentity $script:runnerIdentity -RunnerRoot $root | Out-Null
}

function Assert-PlaybackCoreLifecycleSourceRoot {
    param($Manifest, [string]$Role)
    $expectedRole = if ($Role -eq 'candidate') { 'Candidate' } else { 'Baseline' }
    Assert-PlaybackCoreLifecycleManifestIdentity -Manifest $Manifest -ExpectedRole $expectedRole -RepositoryRoot $root | Out-Null
    $sourceRoot = [System.IO.Path]::GetFullPath([string]$Manifest.source_root)
    $identity = Assert-PlaybackCoreLifecycleSourceCheckout -SourceRoot $sourceRoot -SourceRole $expectedRole -RunnerRoot $root -ProfileVersion $playbackCoreProfile.Version
    if ($identity.revision -ne $Manifest.source_revision -or
        $identity.tree -ne $Manifest.source_tree_sha -or
        $identity.checkout.git_dir -ne [string]$Manifest.source_checkout_identity.git_dir -or
        $identity.checkout.git_common_dir -ne [string]$Manifest.source_checkout_identity.git_common_dir) {
        throw ('PlaybackCoreLifecycle ' + $expectedRole + ' manifest source SHA/tree/checkout differs from its exact source')
    }
    Assert-PlaybackCoreLifecycleRunnerProvenance -Manifest $Manifest -RunnerIdentity $script:runnerIdentity -RunnerRoot $root | Out-Null
}

function Read-And-VerifyManifest {
    param([string]$Path, [string]$Role)
    Assert-AbsolutePath $Path ($Role + ' manifest')
    Assert-OutsideRepository $Path ($Role + ' manifest')
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw ($Role + ' manifest does not exist: ' + $Path) }
    $manifest = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
    $c1TimedVerified = if ($qualifiedProfile) {
        $false
    } else {
        Assert-C1TimedControlProvenance -Manifest $manifest -RepositoryRoot $root -Role $Role -AllowHistoricalControl:($Role -eq 'control')
    }
    Assert-SchedulerSourceRoot -Manifest $manifest -Role $Role
    if ($QualificationProfile -eq 'FrameSnapshot') {
        Assert-FrameSnapshotSourceRoot -Manifest $manifest -Role $Role
    }
    if ($isDispatchCleanupM3) {
        Assert-DispatchCleanupM3SourceRoot -Manifest $manifest -Role $Role
    } elseif ($isSessionRedesignProfile) {
        Assert-DispatchSessionRedesignM3SourceRoot -Manifest $manifest -Role $Role
    } elseif ($isPlaybackCoreLifecycle) {
        Assert-PlaybackCoreLifecycleSourceRoot -Manifest $manifest -Role $Role
    }
    if ($qualifiedProfile) {
        Assert-ImmutableHarnessManifestIntegrity -Manifest $manifest -ManifestPath $Path | Out-Null
    }
    $expectedManifestSchemaVersion = if ($isPlaybackCoreLifecycle) { $playbackCoreProfile.HarnessManifestSchemaVersion } else { 1 }
    if ($manifest.guard_mode -eq 'adaptive') {
        throw ($Role + ' manifest uses retired adaptive guard mode (#646); only frozen is accepted for qualification')
    }
    if ($manifest.schema_version -ne $expectedManifestSchemaVersion -or
        $manifest.source_revision -notmatch '^[0-9a-f]{40}$' -or
        $manifest.source_tree_sha -notmatch '^[0-9a-f]{40}$' -or
        $manifest.source_branch -ne $(if (($qualifiedProfile -and $Role -eq 'control') -or $usesSessionQualificationContracts -or ($isPlaybackCoreLifecycle -and $manifest.source_role -eq 'Baseline')) { '' } else { $expectedBranch }) -or
        ([bool]$manifest.source_tree_clean -ne (-not $c1TimedVerified)) -or
        -not [bool]$manifest.clean_build -or
        $manifest.cargo_profile -ne 'dist' -or
        @($manifest.cargo_features).Count -ne 1 -or
        @($manifest.cargo_features)[0] -ne 'real-input-acceptance' -or
        [bool]$manifest.qpc_read_counting -or
        $manifest.observer_mode -ne 'qualification-on' -or
        $manifest.guard_mode -ne 'frozen' -or
        $manifest.workload_version -ne $expectedWorkloadVersion -or
        $manifest.target -ne 'x86_64-pc-windows-msvc' -or
        $manifest.cargo_clean_exit_code -ne 0 -or
        $manifest.cargo_build_exit_code -ne 0 -or
        $manifest.binary_name -ne 'rt-native-acceptance.exe') {
        throw ($Role + ' manifest profile, provenance, build, or feature identity is invalid')
    }
    $binary = [System.IO.Path]::GetFullPath([string]$manifest.binary_path)
    Assert-OutsideRepository $binary ($Role + ' immutable harness')
    if (-not (Test-Path -LiteralPath $binary -PathType Leaf) -or (Get-Sha256 $binary) -ne $manifest.binary_sha256) {
        throw ($Role + ' immutable harness binary is missing or its SHA-256 does not match')
    }
    $manifest | Add-Member -NotePropertyName manifest_path -NotePropertyValue $Path -Force
    $manifest | Add-Member -NotePropertyName manifest_sha256 -NotePropertyValue (Get-Sha256 $Path) -Force
    $manifest | Add-Member -NotePropertyName resolved_binary_path -NotePropertyValue $binary -Force
    $manifest | Add-Member -NotePropertyName c1_timed_verified -NotePropertyValue $c1TimedVerified -Force
    $manifest
}

function Get-Percentiles {
    param([double[]]$Values)
    $ordered = @($Values | Sort-Object)
    $count = $ordered.Count
    $quantile = {
        param([double]$Probability)
        if ($count -eq 0) { return $null }
        $index = [Math]::Max(0, [int][Math]::Ceiling($Probability * $count) - 1)
        [double]$ordered[$index]
    }
    [ordered]@{
        p50 = & $quantile 0.50
        p95 = & $quantile 0.95
        p99 = & $quantile 0.99
        max = if ($count -gt 0) { [double]$ordered[-1] } else { $null }
        sample_count = $count
        quantile = 'nearest_rank_ceiling'
    }
}

function Get-DeadlineCrossingToPreCallSample {
    param($Record, [double]$QpcFrequencyHz)
    $crossingAvailable = [bool](Get-OptionalProperty $Record 'waiter_deadline_crossing_qpc_available')
    $crossingProvenance = Get-OptionalProperty $Record 'waiter_deadline_crossing_qpc_provenance'
    $preCallAvailable = [bool](Get-OptionalProperty $Record 'pre_call_qpc_available')
    $preCallProvenance = Get-OptionalProperty $Record 'pre_call_qpc_provenance'
    if (-not $crossingAvailable -or $crossingProvenance -ne 'measured' -or
        -not $preCallAvailable -or $preCallProvenance -ne 'measured' -or $QpcFrequencyHz -le 0) {
        return [pscustomobject]@{ available = $false; negative_order = $false; value_us = $null }
    }
    $delta = [double]$Record.pre_call_qpc_ticks - [double]$Record.waiter_deadline_crossing_qpc_ticks
    if ($delta -lt 0) {
        return [pscustomobject]@{ available = $false; negative_order = $true; value_us = $null }
    }
    [pscustomobject]@{
        available = $true
        negative_order = $false
        value_us = ($delta * 1000000.0) / $QpcFrequencyHz
    }
}

function Get-TelemetryDownChordIdentity {
    param($Record, [int]$SchemaVersion)
    $identity = switch ($SchemaVersion) {
        25 { [pscustomobject]@{ kind = 'compiled_packet_index_v25'; available_field = 'compiled_packet_index_available'; value_field = 'compiled_packet_index' } }
        26 { [pscustomobject]@{ kind = 'authored_down_chord_index_v26'; available_field = 'authored_down_chord_index_available'; value_field = 'authored_down_chord_index' } }
        27 { [pscustomobject]@{ kind = 'authored_down_chord_index_v27'; available_field = 'authored_down_chord_index_available'; value_field = 'authored_down_chord_index' } }
        28 { [pscustomobject]@{ kind = 'authored_down_chord_index_v28'; available_field = 'authored_down_chord_index_available'; value_field = 'authored_down_chord_index' } }
        default { [pscustomobject]@{ kind = 'unsupported_schema_v' + $SchemaVersion; available_field = $null; value_field = $null } }
    }
    $available = $false
    $value = $null
    if ($null -ne $identity.available_field) {
        $available = [bool](Get-OptionalProperty $Record $identity.available_field)
        if ($available) { $value = Get-OptionalProperty $Record $identity.value_field }
    }
    [pscustomobject]@{
        available = $available
        value = $value
        kind = $identity.kind
        schema_version = $SchemaVersion
    }
}

function Get-TimingMetrics {
    param($Report)
    $details = Get-OptionalProperty $Report 'details'
    $telemetry = Get-OptionalProperty $details 'native_timing_telemetry'
    if ($null -eq $telemetry) { return $null }
    $frequency = [double]$telemetry.qpc_frequency_hz
    if ($frequency -le 0) { return $null }
    $metricNames = @(
        'authored_lateness_per_chord_us', 'floor_displacement_us', 'residual_lateness_us',
        'waiter_to_pre_call_us', 'deadline_crossing_to_pre_call_us',
        'sender_envelope_per_syscall_us', 'timer_requested_delay_us',
        'timer_arm_to_return_us', 'timer_wake_residual_us', 'eligibility_minus_timer_arm_target_us',
        'realized_hold_H_us', 'realized_gap_G_us'
    )
    $values = [ordered]@{}
    foreach ($name in $metricNames) { $values[$name] = [System.Collections.Generic.List[double]]::new() }
    $kindValues = [ordered]@{}
    foreach ($kind in @('down_only', 'up_only', 'mixed')) {
        $kindValues[$kind] = [ordered]@{
            authored_lateness_us = [System.Collections.Generic.List[double]]::new()
            floor_displacement_us = [System.Collections.Generic.List[double]]::new()
            residual_lateness_us = [System.Collections.Generic.List[double]]::new()
            sender_envelope_per_syscall_us = [System.Collections.Generic.List[double]]::new()
        }
    }
    $widthValues = @{}
    $authoredDownGapValues = [ordered]@{
        hot = [System.Collections.Generic.List[double]]::new()
        cold = [System.Collections.Generic.List[double]]::new()
    }
    $lastDownCompletion = [System.Collections.Generic.Dictionary[int, double]]::new()
    $lastUpCompletion = [System.Collections.Generic.Dictionary[int, double]]::new()
    $identityRecords = [System.Collections.Generic.List[object]]::new()
    $upSlotRecords = @(Get-OptionalProperty $telemetry 'up_slot_records' | Where-Object { $null -ne $_ })
    $upSlotRecordsDropped = [long](Get-OptionalProperty $telemetry 'up_slot_records_dropped')
    $upSlotAttributionMissingPackets = @($telemetry.records | Where-Object { [bool]$_.up_slot_attribution_missing }).Count
    $counts = [ordered]@{
        trace_records = @($telemetry.records).Count
        up_slot_sidecar_records = $upSlotRecords.Count
        up_slot_sidecar_records_dropped = $upSlotRecordsDropped
        up_slot_attribution_missing_packets = $upSlotAttributionMissingPackets
        down_only_chords = 0
        up_only_events = 0
        mixed_events = 0
        down_chord_syscalls = 0
        attempted_down_send_calls = 0
        completed_down_chords = 0
        failed_down_chords = 0
        sendinput_calls = 0
        timer_arm_samples = 0
        timer_return_samples = 0
        timer_generation_matched = 0
        timer_generation_mismatch = 0
        timer_pair_unavailable = 0
        timer_target_provenance_invalid = 0
        negative_order = 0
        missing_authored = 0
        missing_floor_displacement = 0
        missing_residual = 0
        missing_waiter_to_pre_call = 0
        missing_deadline_crossing_to_pre_call = 0
        missing_sender_envelope = 0
        missing_timer_arm = 0
        missing_timer_return = 0
        missing_H_pair = 0
        missing_G_pair = 0
        duplicate_event_identity = 0
        missing_down_chord_identity = 0
    }
    $seenDownChords = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
    $lastDownAuthored = $null
    $lastDownIdentity = $null

    foreach ($record in @($telemetry.records)) {
        $kindCode = [int]$record.kind
        $kindName = switch ($kindCode) { 0 { 'down_only' } 1 { 'up_only' } 2 { 'mixed' } default { $null } }
        $downMask = [int]$record.down_mask
        $upMask = [int]$record.up_mask
        $downWidth = 0
        for ($bit = 0; $bit -lt 15; $bit++) { if (($downMask -band (1 -shl $bit)) -ne 0) { $downWidth++ } }
        if ($kindCode -eq 0) { $counts.down_only_chords++ }
        if ($kindCode -eq 1) { $counts.up_only_events++ }
        if ($kindCode -eq 2) { $counts.mixed_events++ }
        $counts.sendinput_calls += [long]$record.send_attempts
        if ($kindCode -eq 0 -or $kindCode -eq 2) {
            $counts.down_chord_syscalls++
            if ([int]$record.send_attempts -gt 0) { $counts.attempted_down_send_calls += [int]$record.send_attempts }
            if ([int]$record.send_status -eq 0 -and ([int]$record.flags -band 1) -ne 0 -and [int]$record.sent_count -eq [int]$record.requested_count) {
                $counts.completed_down_chords++
            } elseif ([int]$record.send_attempts -gt 0) { $counts.failed_down_chords++ }
            if ($downWidth -gt 0) {
                $widthKey = 'width_' + $downWidth
                if (-not $widthValues.ContainsKey($widthKey)) {
                    $widthValues[$widthKey] = [ordered]@{
                        authored_lateness_per_chord_us = [System.Collections.Generic.List[double]]::new()
                        sender_envelope_per_syscall_us = [System.Collections.Generic.List[double]]::new()
                    }
                }
            }
            $downChordIdentity = Get-TelemetryDownChordIdentity $record ([int]$telemetry.schema_version)
            $downChordIndex = if ($downChordIdentity.available) { [string]$downChordIdentity.value } else { 'none' }
            $identity = $downChordIdentity.kind + '/' + [string]$downChordIndex + '/' + [string]$record.event_index
            if ($seenDownChords.Add($identity)) {
                $identityRecords.Add([ordered]@{
                    down_chord_index = $downChordIdentity.value
                    down_chord_identity_available = $downChordIdentity.available
                    down_chord_identity_kind = $downChordIdentity.kind
                    down_chord_identity_schema_version = $downChordIdentity.schema_version
                    event_index = $record.event_index
                    source_action_index = $record.source_action_index
                    kind = $kindName
                    up_mask = $upMask
                    down_mask = $downMask
                    down_chord_width = $downWidth
                    send_attempts = $record.send_attempts
                })
                if (-not $downChordIdentity.available) { $counts.missing_down_chord_identity++ }
                if ($null -ne $lastDownAuthored -and $identity -ne $lastDownIdentity) {
                    $gapTicks = [double]$record.authored_offset_ticks - [double]$lastDownAuthored
                    if ($gapTicks -lt 0) { $counts.negative_order++ }
                    else {
                        $gapUs = ($gapTicks * 1000000.0) / $frequency
                        if ($gapUs -lt 20000.0) { $authoredDownGapValues.hot.Add($gapUs) } else { $authoredDownGapValues.cold.Add($gapUs) }
                    }
                }
                $lastDownAuthored = [double]$record.authored_offset_ticks
                $lastDownIdentity = $identity
            } else { $counts.duplicate_event_identity++ }
        }

        if ([bool]$record.authored_lateness_available) {
            $value = ([double]$record.authored_lateness_ticks * 1000000.0) / $frequency
            $values.authored_lateness_per_chord_us.Add($value)
            if ($null -ne $kindName) { $kindValues[$kindName].authored_lateness_us.Add($value) }
            if (($kindCode -eq 0 -or $kindCode -eq 2) -and $downWidth -gt 0) {
                $valuesForWidth = $widthValues['width_' + $downWidth]
                if ($null -ne $valuesForWidth) { $valuesForWidth.authored_lateness_per_chord_us.Add($value) }
            }
        } else { $counts.missing_authored++ }

        if ([bool]$record.floor_displacement_available) {
            $value = ([double]$record.physical_floor_displacement_ticks * 1000000.0) / $frequency
            $values.floor_displacement_us.Add($value)
            if ($null -ne $kindName) { $kindValues[$kindName].floor_displacement_us.Add($value) }
        } else { $counts.missing_floor_displacement++ }

        if ([bool]$record.residual_lateness_available) {
            $value = ([double]$record.residual_lateness_ticks * 1000000.0) / $frequency
            $values.residual_lateness_us.Add($value)
            if ($null -ne $kindName) { $kindValues[$kindName].residual_lateness_us.Add($value) }
            if ($value -lt 0) { $counts.negative_order++ }
        } else { $counts.missing_residual++ }

        if ([bool]$record.waiter_return_qpc_available -and [bool]$record.pre_call_qpc_available) {
            $delta = [double]$record.pre_call_qpc_ticks - [double]$record.waiter_return_qpc_ticks
            if ($delta -lt 0) { $counts.negative_order++ }
            else { $values.waiter_to_pre_call_us.Add(($delta * 1000000.0) / $frequency) }
        } else { $counts.missing_waiter_to_pre_call++ }

        $crossingSample = Get-DeadlineCrossingToPreCallSample $record $frequency
        if ($crossingSample.available) {
            $values.deadline_crossing_to_pre_call_us.Add([double]$crossingSample.value_us)
        } elseif ($crossingSample.negative_order) {
            $counts.negative_order++
        } else {
            $counts.missing_deadline_crossing_to_pre_call++
        }

        if ([bool]$record.sendinput_envelope_available) {
            $value = ([double]$record.sendinput_envelope_ticks * 1000000.0) / $frequency
            $values.sender_envelope_per_syscall_us.Add($value)
            if ($null -ne $kindName) { $kindValues[$kindName].sender_envelope_per_syscall_us.Add($value) }
            if (($kindCode -eq 0 -or $kindCode -eq 2) -and $downWidth -gt 0) {
                $valuesForWidth = $widthValues['width_' + $downWidth]
                if ($null -ne $valuesForWidth) { $valuesForWidth.sender_envelope_per_syscall_us.Add($value) }
            }
        } else { $counts.missing_sender_envelope++ }

        $armQpcAvailable = [bool](Get-OptionalProperty $record 'timer_arm_qpc_available')
        $armTargetAvailable = [bool](Get-OptionalProperty $record 'timer_arm_target_qpc_available')
        $armGenerationAvailable = [bool](Get-OptionalProperty $record 'timer_arm_generation_available')
        $armQpcProvenance = Get-OptionalProperty $record 'timer_arm_qpc_provenance'
        $armTargetProvenance = Get-OptionalProperty $record 'timer_arm_target_qpc_provenance'
        $validArmTarget = $armTargetProvenance -eq 'derived_from_timer_arm'
        if ($armTargetAvailable -and -not $validArmTarget) { $counts.timer_target_provenance_invalid++ }
        $returnAvailable = [bool](Get-OptionalProperty $record 'timer_return_qpc_available')
        $returnGenerationAvailable = [bool](Get-OptionalProperty $record 'timer_return_generation_available')
        if ($armQpcAvailable -and $armTargetAvailable -and $armGenerationAvailable) {
            $counts.timer_arm_samples++
            $armDelay = [double]$record.timer_arm_target_qpc_ticks - [double]$record.timer_arm_qpc_ticks
            if ($armDelay -lt 0) { $counts.negative_order++ }
            elseif ($validArmTarget) { $values.timer_requested_delay_us.Add(($armDelay * 1000000.0) / $frequency) }
            if ($validArmTarget -and [bool]$record.physical_eligibility_qpc_available) {
                $values.eligibility_minus_timer_arm_target_us.Add((( [double]$record.physical_eligibility_qpc_ticks - [double]$record.timer_arm_target_qpc_ticks) * 1000000.0) / $frequency)
            }
        } else { $counts.missing_timer_arm++ }
        if ($returnAvailable -and $returnGenerationAvailable) { $counts.timer_return_samples++ } else { $counts.missing_timer_return++ }
        if ($armTargetAvailable -and $returnAvailable -and $armGenerationAvailable -and $returnGenerationAvailable) {
            if ([long]$record.timer_arm_generation -eq [long]$record.timer_return_generation) {
                $counts.timer_generation_matched++
                $wakeResidual = [double]$record.timer_return_qpc_ticks - [double]$record.timer_arm_target_qpc_ticks
                if ($validArmTarget) { $values.timer_wake_residual_us.Add(($wakeResidual * 1000000.0) / $frequency) }
                if ($armQpcAvailable -and $armQpcProvenance -eq 'measured') {
                    $armToReturn = [double]$record.timer_return_qpc_ticks - [double]$record.timer_arm_qpc_ticks
                    if ($armToReturn -lt 0) { $counts.negative_order++ }
                    else { $values.timer_arm_to_return_us.Add(($armToReturn * 1000000.0) / $frequency) }
                }
            } else { $counts.timer_generation_mismatch++ }
        } else { $counts.timer_pair_unavailable++ }

        $preAvailable = [bool]$record.pre_call_qpc_available
        $completionAvailable = [bool]$record.sendinput_completion_qpc_available
        $preQpc = if ($preAvailable) { [double]$record.pre_call_qpc_ticks } else { $null }
        $completionQpc = if ($completionAvailable) { [double]$record.sendinput_completion_qpc_ticks } else { $null }
        if ($null -ne $preQpc -and $null -ne $completionQpc) {
            for ($slot = 0; $slot -lt 15; $slot++) {
                $slotMask = 1 -shl $slot
                if (($upMask -band $slotMask) -ne 0) {
                    if ($lastDownCompletion.ContainsKey($slot)) {
                        $hold = $preQpc - $lastDownCompletion[$slot]
                        if ($hold -lt 0) { $counts.negative_order++ }
                        else { $values.realized_hold_H_us.Add(($hold * 1000000.0) / $frequency) }
                        [void]$lastDownCompletion.Remove($slot)
                    } else { $counts.missing_H_pair++ }
                    $lastUpCompletion[$slot] = $completionQpc
                }
                if (($downMask -band $slotMask) -ne 0) {
                    if ($lastUpCompletion.ContainsKey($slot)) {
                        $gap = $preQpc - $lastUpCompletion[$slot]
                        if ($gap -lt 0) { $counts.negative_order++ }
                        else { $values.realized_gap_G_us.Add(($gap * 1000000.0) / $frequency) }
                    } else { $counts.missing_G_pair++ }
                    $lastDownCompletion[$slot] = $completionQpc
                }
            }
        }
    }

    $perKind = [ordered]@{}
    foreach ($kind in $kindValues.Keys) {
        $perKind[$kind] = [ordered]@{
            authored_lateness_per_chord_us = Get-Percentiles $kindValues[$kind].authored_lateness_us.ToArray()
            floor_displacement_us = Get-Percentiles $kindValues[$kind].floor_displacement_us.ToArray()
            residual_lateness_us = Get-Percentiles $kindValues[$kind].residual_lateness_us.ToArray()
            sender_envelope_per_syscall_us = Get-Percentiles $kindValues[$kind].sender_envelope_per_syscall_us.ToArray()
        }
    }
    $widthMetrics = [ordered]@{}
    foreach ($key in ($widthValues.Keys | Sort-Object)) {
        $widthMetrics[$key] = [ordered]@{
            authored_lateness_per_chord_us = Get-Percentiles $widthValues[$key].authored_lateness_per_chord_us.ToArray()
            sender_envelope_per_syscall_us = Get-Percentiles $widthValues[$key].sender_envelope_per_syscall_us.ToArray()
        }
    }
    $allMetrics = [ordered]@{}
    foreach ($name in $metricNames) { $allMetrics[$name] = Get-Percentiles $values[$name].ToArray() }
    [ordered]@{
        summary_scope = 'packet_trace_records'
        up_slot_sidecar_consumed_by_summary = $false
        per_key_authored_up_p95_p99_supported = $false
        metrics = $allMetrics
        per_kind = $perKind
        down_chord_widths = $widthMetrics
        authored_gap_hot_cold_us = [ordered]@{
            hot_threshold_us = 20000
            hot = Get-Percentiles $authoredDownGapValues.hot.ToArray()
            cold = Get-Percentiles $authoredDownGapValues.cold.ToArray()
        }
        counts = $counts
        event_chord_identities = $identityRecords.ToArray()
        telemetry_accepted = [long]$telemetry.accepted
        telemetry_dropped = [long]$telemetry.dropped
        observer_queue_dropped = [long]$telemetry.observer_queue_dropped
        telemetry_truncated = [bool]$telemetry.truncated
        telemetry_schema_version = [int]$telemetry.schema_version
        qpc_frequency_hz = [long]$frequency
        cpu = [ordered]@{
            worker_cpu_time_us = Get-OptionalProperty $details 'worker_cpu_time_us'
            process_cpu_time_us = Get-OptionalProperty $details 'process_cpu_time_us'
            spin_time_us = Get-OptionalProperty $details 'spin_time_us'
            spin_time_available = Get-OptionalProperty $details 'spin_time_available'
            spin_time_complete = Get-OptionalProperty $details 'spin_time_complete'
            spin_duty_cycle_ppm = Get-OptionalProperty $details 'spin_duty_cycle_ppm'
            spin_expected_samples = Get-OptionalProperty $details 'spin_observation_expected_samples'
            spin_dropped_samples = Get-OptionalProperty $details 'spin_observation_dropped_samples'
            spin_missing_samples = Get-OptionalProperty $details 'spin_observation_missing_samples'
        }
    }
}

function Get-PlaybackCoreLifecycleTimedRowDisposition {
    param(
        [string]$Profile,
        [int]$SampleSeconds,
        [string]$Status,
        [string]$Reason,
        $Metrics
    )
    $identityRecords = if ($null -ne $Metrics) { @($Metrics.event_chord_identities) } else { @() }
    $identityRecordCount = @($identityRecords).Count
    $downChordCount = if ($null -ne $Metrics) { [long]$Metrics.counts.down_chord_syscalls } else { 0L }
    $missingIdentityCount = if ($null -ne $Metrics) { [long]$Metrics.counts.missing_down_chord_identity } else { 0L }
    $attributedIdentityCount = @($identityRecords | Where-Object { [bool]$_.down_chord_identity_available }).Count
    $identityComplete = $false
    if ($null -ne $Metrics -and $downChordCount -gt 0 -and
        $identityRecordCount -eq $downChordCount -and
        $attributedIdentityCount -eq $downChordCount -and
        $missingIdentityCount -eq 0) {
        $identityComplete = $true
    }
    $attributionStatus = if ($identityComplete) { 'COMPLETE' } else { 'INCOMPLETE' }
    $attributionReason = if ($identityComplete) {
        $null
    } else {
        'Down chord identity attribution has ' + $attributedIdentityCount + '/' + $downChordCount +
            ' available identities and ' + $missingIdentityCount + ' missing identity records'
    }
    $rowStatus = $Status
    $rowReason = $Reason
    if ($Profile -in @('PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3') -and $SampleSeconds -gt 0 -and
        $Status -eq 'PASS' -and -not $identityComplete) {
        $rowStatus = 'INCOMPLETE'
        $rowReason = $Reason + '; attribution-dependent timed results are ineligible: ' + $attributionReason
    }
    [pscustomobject]@{
        status = $rowStatus
        reason = $rowReason
        attribution_status = $attributionStatus
        attribution_reason = $attributionReason
        attributed_down_chord_count = $attributedIdentityCount
        down_chord_identity_record_count = $identityRecordCount
        missing_down_chord_identity_count = $missingIdentityCount
        down_chord_count = $downChordCount
    }
}

function Invoke-NativeCase {
    param(
        [string]$Scenario,
        [string]$Workload,
        [string]$Role,
        $HarnessManifest,
        [string]$Load,
        [string]$CellId,
        [string]$PairId,
        [string]$Order,
        [int]$Margin,
        [int]$Fps,
        [int]$Sample,
        [bool]$Historical,
        [object]$NativeCase
    )
    if ((Get-Sha256 $HarnessManifest.resolved_binary_path) -ne $HarnessManifest.binary_sha256 -or
        (Get-Sha256 $HarnessManifest.manifest_path) -ne $HarnessManifest.manifest_sha256) {
        throw ($Role + ' immutable manifest/binary changed before ' + $Scenario)
    }
    $args = @(
        '-NoProfile', '-File', $caseRunner,
        '-QualificationProfile', $QualificationProfile,
        '-Scenario', $Scenario,
        '-TimingMarginUs', [string]$Margin,
        '-TimingObserverForQualification',
        '-HarnessPath', $HarnessManifest.resolved_binary_path,
        '-HarnessManifestPath', $HarnessManifest.manifest_path,
        '-OutputRoot', $sessionRoot,
        '-GameFps', [string]$Fps
    )
    if ($usesSessionQualificationContracts -or $isPlaybackCoreLifecycle) {
        if ([string]::IsNullOrWhiteSpace($Workload)) { throw ($QualificationProfile + ' native cases require an explicit workload identity') }
        $args += @('-Workload', $Workload)
    }
    if ($isPlaybackCoreLifecycle -and -not $isNativeInputLifecycleV1) { $args += '-OwnerApprovedReceiveOnlyRun' }
    if ($isNativeInputLifecycleV1) {
        if ($null -eq $NativeCase -or [string]$NativeCase.role -ne [string]$HarnessManifest.source_role) {
            throw 'NativeInputLifecycleV1 child argv requires a planned row whose role matches the immutable role manifest'
        }
        $args += @(Get-NativeInputLifecycleV1CaseRunnerArgumentTail -Case $NativeCase `
            -PlanPath $NativeInputPlanPath -ExpectedPlanSha256 $ExpectedNativeInputPlanSha256 `
            -Stage $Stage -ExecutionApprovalReceiptPath $ExecutionApprovalReceiptPath `
            -ExpectedExecutionApprovalReceiptSha256 $ExpectedExecutionApprovalReceiptSha256)
    }
    if ($Sample -gt 0 -and -not $isNativeInputLifecycleV1) { $args += @('-SampleSeconds', [string]$Sample) }
    if ($Load -eq 'Contention' -and -not $isNativeInputLifecycleV1) { $args += '-CpuContention' }
    if ($Historical) { $args += '-HistoricalSourceAllowed' }
    $commandText = 'pwsh -NoProfile -File scripts/run_native_acceptance_case.ps1 ' + (($args | ForEach-Object { '"' + ([string]$_).Replace('"', '\"') + '"' }) -join ' ')
    $commandText = $commandText.Replace($caseRunner, 'scripts/run_native_acceptance_case.ps1')
    $commandText = $commandText.Replace($HarnessManifest.resolved_binary_path, '<immutable-binary>')
    $commandText = $commandText.Replace($HarnessManifest.manifest_path, '<immutable-manifest>')
    $commandText = $commandText.Replace($sessionRoot, '<sessions-root>')
    if ($isNativeInputLifecycleV1) {
        $commandText = $commandText.Replace($NativeInputPlanPath, '<plan-artifact>')
        $commandText = $commandText.Replace($ExecutionApprovalReceiptPath, '<approval-receipt>')
    }
    $script:commandRows.Add($commandText)
    $started = [DateTimeOffset]::UtcNow.ToString('O')
    # Parent-side diagnostic only. The native successor's actual Armed
    # publication QPC is reported in lifecycle_measurement by the worker.
    $runnerPreChildProcessLaunchQpcTicks = [System.Diagnostics.Stopwatch]::GetTimestamp()
    $runnerPreChildProcessLaunchQpcFrequency = [System.Diagnostics.Stopwatch]::Frequency
    $output = @(& (Get-Command pwsh.exe).Source @args 2>&1)
    $caseExit = $LASTEXITCODE
    $ended = [DateTimeOffset]::UtcNow.ToString('O')
    $text = ($output | ForEach-Object { [string]$_ }) -join [Environment]::NewLine
    $evidenceLine = @($output | ForEach-Object { [string]$_ } | Where-Object { $_ -like 'EVIDENCE *' }) | Select-Object -Last 1
    $caseDirectory = if ($evidenceLine) { $evidenceLine.Substring('EVIDENCE '.Length).Trim() } else { $null }
    $report = $null
    $reportPath = if ($caseDirectory) { Join-Path $caseDirectory 'rt-native-acceptance.jsonl' } else { $null }
    if ($reportPath -and (Test-Path -LiteralPath $reportPath -PathType Leaf)) {
        try { $report = (Get-Content -LiteralPath $reportPath -Raw).Trim() | ConvertFrom-Json } catch { $report = $null }
    }
    $status = if ($null -ne $report) { [string]$report.status } elseif ($caseExit -eq 2) { 'RUNNER_FAILURE' } else { 'MISSING_REPORT' }
    $reason = if ($null -ne $report) { [string]$report.reason } elseif ($text) { $text } else { 'native runner produced no report or failure text' }
    $metrics = if ($null -ne $report) { Get-TimingMetrics $report } else { $null }
    $timedRowDisposition = Get-PlaybackCoreLifecycleTimedRowDisposition -Profile $QualificationProfile `
        -SampleSeconds $Sample -Status $status -Reason $reason -Metrics $metrics
    $status = $timedRowDisposition.status
    $reason = $timedRowDisposition.reason
    $details = if ($null -ne $report) { Get-OptionalProperty $report 'details' } else { $null }
    $invocationPath = if ($caseDirectory) { Join-Path $caseDirectory 'invocation.json' } else { $null }
    $invocation = if ($invocationPath -and (Test-Path -LiteralPath $invocationPath -PathType Leaf)) { Get-Content -LiteralPath $invocationPath -Raw | ConvertFrom-Json } else { $null }
    $runConfigPath = if ($caseDirectory) { Join-Path $caseDirectory 'run-config.json' } else { $null }
    $caseRunConfig = if ($runConfigPath -and (Test-Path -LiteralPath $runConfigPath -PathType Leaf)) { Get-Content -LiteralPath $runConfigPath -Raw | ConvertFrom-Json } else { $null }
    $nativeEvidenceProjection = $null
    if ($isNativeInputLifecycleV1) {
        try {
            if (-not $caseDirectory -or -not $invocation -or -not $caseRunConfig -or
                -not (Test-Path -LiteralPath (Join-Path $caseDirectory 'sink-event-window.json') -PathType Leaf) -or
                -not (Test-Path -LiteralPath (Join-Path $caseDirectory 'sink-observer-summary.json') -PathType Leaf)) {
                throw 'NativeInputLifecycleV1 case omitted invocation, run-config, event window, or observer summary'
            }
            $window = Get-Content -LiteralPath (Join-Path $caseDirectory 'sink-event-window.json') -Raw | ConvertFrom-Json
            $observerSummary = Get-Content -LiteralPath (Join-Path $caseDirectory 'sink-observer-summary.json') -Raw | ConvertFrom-Json
            $focusProbeEvents = @()
            $focusProbeEventsPath = Join-Path $caseDirectory 'focus-probe-events.jsonl'
            if (Test-Path -LiteralPath $focusProbeEventsPath -PathType Leaf) {
                $focusProbeEvents = @(Get-Content -LiteralPath $focusProbeEventsPath | ForEach-Object { $_ | ConvertFrom-Json } |
                    Where-Object { $_.kind -ne 'stream_start' })
            }
            $nativeRoleBinding = @($nativeExecutionPlan.role_bindings | Where-Object role -ceq [string]$NativeCase.role)
            if ($nativeRoleBinding.Count -ne 1) { throw 'NativeInputLifecycleV1 case role binding is not unique in the approved plan' }
            $nativeEvidenceProjection = Assert-NativeInputLifecycleV1RunEvidence `
                -Case $NativeCase -RunConfig $caseRunConfig -Invocation $invocation -Report $report `
                -Window $window -ObserverSummary $observerSummary -RoleBinding $nativeRoleBinding[0] `
                -FocusProbeEvents $focusProbeEvents -ExpectedStage $Stage `
                -ExpectedPlanSha256 $ExpectedNativeInputPlanSha256 `
                -ExpectedManifestSha256 ([string]$HarnessManifest.manifest_sha256) `
                -ExpectedApprovalReceiptSha256 $ExpectedExecutionApprovalReceiptSha256
        } catch {
            $status = 'EVIDENCE_REJECTED'
            $reason = $_.Exception.Message
            $caseExit = 1
        }
    }
    if ($isDispatchCleanupM3 -and $caseDirectory) {
        $runConfigPath = Join-Path $caseDirectory 'run-config.json'
        if (-not (Test-Path -LiteralPath $runConfigPath -PathType Leaf)) {
            throw 'DispatchCleanupM3 case is missing run-config.json timing provenance'
        }
        $runConfig = Get-Content -LiteralPath $runConfigPath -Raw | ConvertFrom-Json
        $verifiedFloors = Assert-DispatchCleanupM3RunConfigTiming -ExpectedScenario $Scenario `
            -RunConfig $runConfig -ExpectedWorkload $Workload -ExpectedGameFps $Fps `
            -ExpectedTimingMarginUs $Margin
        if ($null -eq $invocation -or
            [long]$invocation.configured_H_us -ne $verifiedFloors.configured_H_us) {
            throw 'DispatchCleanupM3 invocation H differs from its verified run-config'
        }
    } elseif ($isSessionRedesignProfile -and $caseDirectory) {
        $runConfigPath = Join-Path $caseDirectory 'run-config.json'
        if (-not (Test-Path -LiteralPath $runConfigPath -PathType Leaf)) {
            throw 'DispatchSessionRedesignM3 case is missing run-config.json timing provenance'
        }
        $runConfig = Get-Content -LiteralPath $runConfigPath -Raw | ConvertFrom-Json
        $verifiedFloors = Assert-DispatchSessionRedesignM3SessionIdentity -Scenario $Scenario -Workload $Workload `
            -TimingMarginUs $Margin -GameFps $Fps -SampleSeconds $Sample
        if ($null -eq $invocation -or
            [long]$runConfig.expected_hold_us -ne $verifiedFloors.expected_hold_us -or
            [long]$runConfig.configured_H_us -ne $verifiedFloors.configured_H_us -or
            [long]$invocation.configured_H_us -ne $verifiedFloors.configured_H_us) {
            throw 'DispatchSessionRedesignM3 invocation H differs from its verified run-config'
        }
    }
    $row = [pscustomobject]@{
        sequence_index = $script:runRows.Count
        run_id = if ($null -ne $report) { [string]$report.run_id } else { $null }
        case_id = if ($NativeCase) { [string]$NativeCase.case_id } else { $null }
        case_kind = if ($NativeCase) { [string]$NativeCase.case_kind } else { $null }
        pilot_chord_width = if ($NativeCase) { [int]$NativeCase.pilot_chord_width } else { $null }
        stage = $Stage
        cell_id = $CellId
        pair_id = $PairId
        pair_order = $Order
        role = $Role
        source_revision = $HarnessManifest.source_revision
        source_tree_sha = $HarnessManifest.source_tree_sha
        runner_source_revision = Get-OptionalProperty $HarnessManifest 'runner_source_revision'
        runner_source_tree_sha = Get-OptionalProperty $HarnessManifest 'runner_source_tree_sha'
        runner_source_branch = Get-OptionalProperty $HarnessManifest 'runner_source_branch'
        candidate_lineage_tip_revision = Get-OptionalProperty $HarnessManifest 'candidate_lineage_tip_revision'
        control_kind = Get-OptionalProperty $HarnessManifest 'control_kind'
        control_label = Get-QualificationReportRowLabel -Profile $QualificationProfile -Role $Role -Manifest $HarnessManifest
        base_source_revision = Get-OptionalProperty $HarnessManifest 'base_source_revision'
        base_source_tree_sha = Get-OptionalProperty $HarnessManifest 'base_source_tree_sha'
        base_source_archive_sha256 = Get-OptionalProperty $HarnessManifest 'base_source_archive_sha256'
        base_source_file_sha256 = Get-OptionalProperty $HarnessManifest 'base_source_file_sha256'
        overlay_sha256 = Get-OptionalProperty $HarnessManifest 'overlay_sha256'
        derived_source_file_sha256 = Get-OptionalProperty $HarnessManifest 'derived_source_file_sha256'
        source_changes_sha256 = Get-OptionalProperty $HarnessManifest 'source_changes_sha256'
        derived_source_inventory_sha256 = Get-OptionalProperty $HarnessManifest 'derived_source_inventory_sha256'
        harness_sha256 = $HarnessManifest.binary_sha256
        manifest_sha256 = $HarnessManifest.manifest_sha256
        profile = $HarnessManifest.cargo_profile
        features = (@($HarnessManifest.cargo_features) -join ',')
        cargo_lock_sha256 = Get-OptionalProperty $HarnessManifest 'cargo_lock_sha256'
        observer_mode = $HarnessManifest.observer_mode
        receiveonly_observer_mode = Get-OptionalProperty $invocation 'receiveonly_observer_mode'
        receiveonly_observer_version = Get-OptionalProperty $invocation 'receiveonly_observer_version'
        guard_mode = $HarnessManifest.guard_mode
        workload = $Workload
        workload_version = Get-OptionalProperty $HarnessManifest 'workload_version'
        session_seed = Get-OptionalProperty $invocation 'session_seed'
        seed_mode = Get-OptionalProperty $invocation 'seed_mode'
        configured_H_us = Get-OptionalProperty $invocation 'configured_H_us'
        scenario = $Scenario
        load = $Load
        game_fps = $Fps
        timing_margin_us = $Margin
        sample_seconds = if ($Sample -gt 0) { $Sample } else { $null }
        started_utc = $started
        ended_utc = $ended
        case_exit_code = $caseExit
        status = $status
        reason = $reason
        evidence_directory = if ($caseDirectory) { [System.IO.Path]::GetRelativePath($evidenceRoot, $caseDirectory) } else { $null }
        report_path = if ($reportPath) { [System.IO.Path]::GetRelativePath($evidenceRoot, $reportPath) } else { $null }
        expected_sink_event_count = Get-OptionalProperty $details 'expected_sink_event_count'
        observed_sink_event_count = Get-OptionalProperty $details 'observed_sink_event_count'
        sink_window_match = Get-OptionalProperty $invocation 'report_window_match'
        active_count = Get-OptionalProperty $details 'active_count'
        possibly_active_count = Get-OptionalProperty $details 'possibly_active_count'
        final_release_obligation_mask = Get-OptionalProperty $details 'final_release_obligation_mask'
        production_hold_floor_violation_count = Get-OptionalProperty $details 'production_hold_floor_violation_count'
        production_forensics_anomaly_count = Get-OptionalProperty $details 'production_forensics_anomaly_count'
        production_structural_anomaly_count = Get-OptionalProperty $details 'production_structural_anomaly_count'
        production_same_key_overlap_forensics_count = Get-OptionalProperty $details 'production_same_key_overlap_forensics_count'
        production_anchor_overwrite_count = Get-OptionalProperty $details 'production_anchor_overwrite_count'
        production_unmatched_up_count = Get-OptionalProperty $details 'production_unmatched_up_count'
        missed_down_boundaries = Get-OptionalProperty $details 'missed_down_boundaries'
        missed_down_keys = Get-OptionalProperty $details 'missed_down_keys'
        missed_physical_window_boundaries = Get-OptionalProperty $details 'missed_physical_window_boundaries'
        keys_dropped = Get-OptionalProperty $details 'keys_dropped'
        generation_total = Get-OptionalProperty $details 'generation_total'
        generation_activated = Get-OptionalProperty $details 'generation_activated'
        generation_released = Get-OptionalProperty $details 'generation_released'
        generation_cancelled = Get-OptionalProperty $details 'generation_cancelled'
        generation_scheduled = Get-OptionalProperty $details 'generation_scheduled'
        chord_split_events = Get-OptionalProperty $details 'chord_split_events'
        sendinput_partial_events = Get-OptionalProperty $details 'sendinput_partial_events'
        sendinput_zero_progress_failures = Get-OptionalProperty $details 'sendinput_zero_progress_failures'
        expected_down_key_count = Get-OptionalProperty $details 'expected_down_key_count'
        expected_up_key_count = Get-OptionalProperty $details 'expected_up_key_count'
        precision_packet_attempts = Get-OptionalProperty $details 'precision_packet_attempts'
        authored_lateness_samples = Get-OptionalProperty $details 'authored_lateness_samples'
        residual_lateness_samples = Get-OptionalProperty $details 'residual_lateness_samples'
        sendinput_envelope_samples = Get-OptionalProperty $details 'sendinput_envelope_samples'
        qpc_read_count_available = Get-OptionalProperty $details 'qpc_read_count_available'
        qpc_read_count = Get-OptionalProperty $details 'qpc_read_count'
        native_timing_telemetry_available = Get-OptionalProperty $details 'native_timing_telemetry_available'
        native_timing_telemetry_unavailable_reason = Get-OptionalProperty $details 'native_timing_telemetry_unavailable_reason'
        worker_cpu_time_us = Get-OptionalProperty $details 'worker_cpu_time_us'
        process_cpu_time_us = Get-OptionalProperty $details 'process_cpu_time_us'
        spin_time_us = Get-OptionalProperty $details 'spin_time_us'
        spin_time_available = Get-OptionalProperty $details 'spin_time_available'
        spin_time_complete = Get-OptionalProperty $details 'spin_time_complete'
        spin_duty_cycle_ppm = Get-OptionalProperty $details 'spin_duty_cycle_ppm'
        spin_expected_samples = Get-OptionalProperty $details 'spin_observation_expected_samples'
        spin_dropped_samples = Get-OptionalProperty $details 'spin_observation_dropped_samples'
        spin_missing_samples = Get-OptionalProperty $details 'spin_observation_missing_samples'
        telemetry_trace_records = if ($null -ne $metrics) { $metrics.counts.trace_records } else { $null }
        observed_down_chords = if ($null -ne $metrics) { $metrics.counts.down_chord_syscalls } else { $null }
        attempted_down_send_calls = if ($null -ne $metrics) { $metrics.counts.attempted_down_send_calls } else { $null }
        completed_down_chords = if ($null -ne $metrics) { $metrics.counts.completed_down_chords } else { $null }
        failed_down_chords = if ($null -ne $metrics) { $metrics.counts.failed_down_chords } else { $null }
        actual_sendinput_calls = if ($null -ne $metrics) { $metrics.counts.sendinput_calls } else { $null }
        telemetry_generation_mismatch = if ($null -ne $metrics) { $metrics.counts.timer_generation_mismatch } else { $null }
        telemetry_negative_order = if ($null -ne $metrics) { $metrics.counts.negative_order } else { $null }
        telemetry_dropped = if ($null -ne $metrics) { $metrics.telemetry_dropped } else { $null }
        observer_queue_dropped = if ($null -ne $metrics) { $metrics.observer_queue_dropped } else { $null }
        telemetry_schema_version = if ($null -ne $metrics) { $metrics.telemetry_schema_version } else { $null }
        telemetry_down_chord_identity_attribution_status = $timedRowDisposition.attribution_status
        telemetry_down_chord_identity_attribution_reason = $timedRowDisposition.attribution_reason
        telemetry_attributed_down_chord_count = $timedRowDisposition.attributed_down_chord_count
        telemetry_missing_down_chord_identity_count = $timedRowDisposition.missing_down_chord_identity_count
        timing_metrics_json = if ($null -ne $metrics) { ConvertTo-Json -InputObject $metrics -Depth 12 -Compress } else { $null }
        timing_metrics = $metrics
        native_input_projection = $nativeEvidenceProjection
        receiver_metrics = if ($nativeEvidenceProjection) { $nativeEvidenceProjection.receiver_metrics } else { $null }
        receiver_metrics_json = if ($nativeEvidenceProjection) { ConvertTo-Json -InputObject $nativeEvidenceProjection.receiver_metrics -Depth 8 -Compress } else { $null }
        lifecycle_measurement = Get-OptionalProperty $details 'lifecycle_measurement'
        target_identity = Get-OptionalProperty $invocation 'target_identity'
        machine_name = Get-OptionalProperty $caseRunConfig 'machine_name'
        os_boot_time_utc = Get-OptionalProperty $caseRunConfig 'os_boot_time_utc'
        runner_pre_child_process_launch_qpc_ticks = $runnerPreChildProcessLaunchQpcTicks
        runner_pre_child_process_launch_qpc_frequency_hz = $runnerPreChildProcessLaunchQpcFrequency
        report = $report
        runner_output = if ($caseDirectory) { $text.Replace($caseDirectory, '<evidence-directory>').Replace($evidenceRoot, '<evidence-root>') } else { $text }
    }
    if ($usesSessionQualificationContracts -or $isPlaybackCoreLifecycle) {
        $row | Add-Member -NotePropertyName qualification_profile -NotePropertyValue $QualificationProfile
        $row | Add-Member -NotePropertyName planned_session_count -NotePropertyValue $plannedSessionCount
        $row | Add-Member -NotePropertyName attempted_session_count -NotePropertyValue $null
    }
    $script:runRows.Add($row)
    if ($caseExit -ne 0 -or $status -ne 'PASS') {
        $script:failureRows.Add([pscustomobject]@{ case_id = if ($NativeCase) { [string]$NativeCase.case_id } else { $null }; scenario = $Scenario; workload = $Workload; role = $Role; cell_id = $CellId; pair_id = $PairId; exit_code = $caseExit; status = $status; reason = $reason; evidence_directory = $caseDirectory })
        if ($caseExit -eq 2 -or $status -eq 'RUNNER_FAILURE' -or $status -eq 'MISSING_REPORT') { $script:exitCode = 2 } else { $script:exitCode = [Math]::Max($script:exitCode, 1) }
    }
    Write-Host ($Role + ' ' + $Scenario + ' [' + $Load + '] ' + $status + ' exit=' + $caseExit + $(if ($NativeCase) { ' case=' + $NativeCase.case_id } else { '' }) + $(if ($caseDirectory) { ' evidence=' + $caseDirectory } else { '' }))
    $row
}

function Invoke-NativeCaseFailStopSequence {
    param([object[]]$Cases, [scriptblock]$InvokeCase)
    $attemptedRows = [System.Collections.Generic.List[object]]::new()
    foreach ($case in $Cases) {
        # InvokeCase is synchronous: a native process completes before its row
        # is inspected, so fail-stop never interrupts an in-flight case.
        $row = & $InvokeCase $case
        if ($null -eq $row) { throw 'native case callback did not return a completed case row' }
        $attemptedRows.Add($row)
        if ([int](Get-OptionalProperty $row 'case_exit_code') -ne 0 -or
            [string](Get-OptionalProperty $row 'status') -ne 'PASS') {
            return [pscustomobject]@{
                attempted_rows = $attemptedRows.ToArray()
                stopped_at_first_native_failure = $true
            }
        }
    }
    [pscustomobject]@{
        attempted_rows = $attemptedRows.ToArray()
        stopped_at_first_native_failure = $false
    }
}

function Invoke-NativeInputLifecycleV1Campaign {
    param(
        [Parameter(Mandatory)] [object[]]$Cases,
        [Parameter(Mandatory)] [ValidateRange(1, 7200)] [int]$AdmissionCapSeconds,
        [Parameter(Mandatory)] [scriptblock]$InvokeCase
    )
    if ($Cases.Count -eq 0) { throw 'NativeInputLifecycleV1 approved campaign contains no executable rows' }
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    $attemptedRows = [System.Collections.Generic.List[object]]::new()
    $capReached = $false
    $failed = $false
    foreach ($case in $Cases) {
        if ($timer.Elapsed.TotalSeconds -ge $AdmissionCapSeconds) {
            $capReached = $true
            break
        }
        # Native rows are synchronous. Admission is checked only between rows,
        # so a running case follows its existing graceful stop and evidence path.
        $row = & $InvokeCase $case
        if ($null -eq $row) { throw 'NativeInputLifecycleV1 case callback returned no completed row' }
        $attemptedRows.Add($row)
        if ([int]$row.case_exit_code -ne 0 -or [string]$row.status -ne 'PASS') {
            $failed = $true
            break
        }
    }
    [pscustomobject]@{
        attempted_rows = $attemptedRows.ToArray()
        admission_cap_reached = $capReached
        stopped_at_first_native_failure = $failed
        elapsed_seconds = [Math]::Round($timer.Elapsed.TotalSeconds, 3)
        next_case_admitted = $false
    }
}

function Invoke-PairedWorkloads {
    param([string[]]$Workloads)
    $workloadIndex = 0
    foreach ($workload in $Workloads) {
        foreach ($load in @('Quiet', 'Contention')) {
            $cellId = $workload + '/' + $load
            for ($pair = 1; $pair -le $Pairs; $pair++) {
                $pairId = $cellId + '/' + ('{0:D2}' -f $pair)
                $order = if ($pair % 2 -eq 1) { 'AB' } else { 'BA' }
                if ($order -eq 'AB') { $roles = @('control', 'candidate') } else { $roles = @('candidate', 'control') }
                $pairRows = [System.Collections.Generic.List[object]]::new()
                foreach ($role in $roles) {
                    $isControl = $role -eq 'control'
                    $manifest = if ($isControl) { $control } else { $candidate }
                    $manifestPath = if ($isControl) { $controlManifestPath } else { $candidateManifestPath }
                    [void](Invoke-NativeCase -Scenario $workload -Workload $workload -Role $role -HarnessManifest $manifest -Load $load -CellId $cellId -PairId $pairId -Order $order -Margin $TimingMarginUs -Fps 60 -Sample $SampleSeconds -Historical $isControl)
                    $completedCase = $script:runRows[$script:runRows.Count - 1]
                    if ($completedCase.case_exit_code -ne 0 -or $completedCase.status -ne 'PASS') { $script:stoppedAtFirstNativeFailure = $true; return }
                    $pairRows.Add($completedCase)
                }
                if ($QualificationProfile -in @('PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3')) {
                    $controlRow = @($pairRows | Where-Object { $_.role -eq 'control' })[0]
                    $candidateRow = @($pairRows | Where-Object { $_.role -eq 'candidate' })[0]
                    Assert-PlaybackCoreLifecyclePairedWorkloadParity `
                        -ControlRow $controlRow -CandidateRow $candidateRow -SampleSeconds $SampleSeconds | Out-Null
                }
            }
        }
        $workloadIndex++
    }
}

function Get-MetricPath {
    param($Metrics, [string]$Path)
    $current = $Metrics
    foreach ($part in $Path.Split('.')) {
        $current = Get-OptionalProperty $current $part
        if ($null -eq $current) { return $null }
    }
    $current
}

function Get-ComparisonDescription {
param([string]$Profile, $Control, $Candidate)
if ($Profile -eq 'DispatchCleanupM3') { return 'DispatchCleanupM3 accepted M2 candidate vs pinned native A/B baseline; runner identity is recorded separately from binary source identity' }
if ($Profile -eq 'DispatchSessionRedesignM3') { return 'DispatchSessionRedesignM3 exact branch candidate vs pinned d0f65e7c412041a6d502f81f469872198db7adc5 baseline; candidate safety precedes paired native A/B observations' }
if ($Profile -eq 'PlaybackCoreLifecycle') { return 'C1-TIMED-R2 vs Candidate-R2; C0 not timed-qualified' }
if ($Profile -eq 'PlaybackCoreLifecycleV2') { return 'PlaybackCoreLifecycleV2 exact branch candidate vs pinned same-lock baseline with paired authored-stream contracts' }
if ($Profile -eq 'PlaybackCoreLifecycleV3') { return 'PlaybackCoreLifecycleV3 candidate descended from the V2 lineage anchor vs lock-only cookie-updated baseline successor with paired authored-stream contracts' }
if ($Profile -eq 'FrameSnapshot') { return 'FrameSnapshot baseline vs FrameSnapshot candidate; same frame-snapshot-v1 workload and zero-margin performance policy' }
if ($Profile -eq 'Scheduler') { return 'C0 Scheduler baseline vs Scheduler-Candidate' }
if ($Control -and $Control.guard_mode -eq 'frozen' -and $Candidate.guard_mode -eq 'adaptive') { return 'Frozen vs Adaptive' }
'C1-TIMED-R2 vs Candidate-R2; C0 not timed-qualified'
}

function Assert-QualificationTimingMargin {
    param(
        [ValidateSet('Canary', 'Smoke', 'Compare', 'Final')] [string]$RequestedStage,
        [ValidateSet('DispatchCore', 'Scheduler', 'FrameSnapshot', 'DispatchCleanupM3', 'DispatchSessionRedesignM3', 'PlaybackCoreLifecycle', 'PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3', 'NativeInputLifecycleV1')] [string]$Profile,
        [ValidateSet(0, 500)] [int]$MarginUs,
        [int]$PairCount,
        [int]$SampleDurationSeconds
    )
    if ($RequestedStage -in @('Canary', 'Smoke')) {
        if ($Profile -in @('FrameSnapshot', 'DispatchCleanupM3', 'DispatchSessionRedesignM3', 'NativeInputLifecycleV1') -and $MarginUs -ne 500) {
            throw ($Profile + ' ' + $RequestedStage + ' is a candidate safety phase and requires 500 us')
        }
        return $true
    }
    $expectedMarginUs = if ($Profile -in @('FrameSnapshot', 'DispatchCleanupM3')) { 0 } else { 500 }
    if ($PairCount -ne 6 -or $SampleDurationSeconds -ne 15 -or $MarginUs -ne $expectedMarginUs) {
        throw ($RequestedStage + ' requires exactly six paired runs, 15-second samples, and a ' + $expectedMarginUs + ' us timing margin for ' + $Profile)
    }
    $true
}

function Assert-SchedulerObserverPairMode {
    param($Control, $Candidate)
    if ($QualificationProfile -notin @('Scheduler', 'FrameSnapshot', 'DispatchCleanupM3', 'DispatchSessionRedesignM3', 'NativeInputLifecycleV1')) { return }
    $expectedVersion = 'scheduler-receiveonly-queue-v3-compat3'
    foreach ($row in @($Control, $Candidate)) {
        if ($row.receiveonly_observer_mode -ne 'SchedulerQueuedV3Compat3' -or
            $row.receiveonly_observer_version -ne $expectedVersion) {
            throw ($QualificationProfile + ' baseline and candidate must use SchedulerQueuedV3Compat3 with the same observer version')
        }
    }
}

function Get-PairedMetrics {
    $pairRows = [System.Collections.Generic.List[object]]::new()
    $metricPaths = @(
        'metrics.authored_lateness_per_chord_us', 'metrics.floor_displacement_us',
        'metrics.residual_lateness_us', 'metrics.waiter_to_pre_call_us',
        'metrics.sender_envelope_per_syscall_us', 'metrics.timer_arm_to_return_us',
        'metrics.timer_wake_residual_us',
        'metrics.realized_hold_H_us', 'metrics.realized_gap_G_us',
        'per_kind.down_only.authored_lateness_per_chord_us', 'per_kind.up_only.authored_lateness_per_chord_us',
        'per_kind.mixed.authored_lateness_per_chord_us', 'per_kind.down_only.residual_lateness_us',
        'per_kind.up_only.residual_lateness_us', 'per_kind.mixed.residual_lateness_us',
        'per_kind.down_only.sender_envelope_per_syscall_us',
        'per_kind.up_only.sender_envelope_per_syscall_us',
        'per_kind.mixed.sender_envelope_per_syscall_us'
    )
    foreach ($group in ($runRows | Where-Object { $_.pair_id } | Group-Object pair_id)) {
        $baseline = @($group.Group | Where-Object role -eq 'control') | Select-Object -First 1
        $next = @($group.Group | Where-Object role -eq 'candidate') | Select-Object -First 1
        if ($null -eq $baseline -or $null -eq $next) { continue }
        Assert-SchedulerObserverPairMode -Control $baseline -Candidate $next
        foreach ($metricPath in $metricPaths) {
            $controlMetric = if ($baseline.status -eq 'PASS') { Get-MetricPath $baseline.timing_metrics $metricPath } else { $null }
            $candidateMetric = if ($next.status -eq 'PASS') { Get-MetricPath $next.timing_metrics $metricPath } else { $null }
            $controlP50 = Get-OptionalProperty $controlMetric 'p50'
            $controlP95 = Get-OptionalProperty $controlMetric 'p95'
            $controlP99 = Get-OptionalProperty $controlMetric 'p99'
            $controlMax = Get-OptionalProperty $controlMetric 'max'
            $candidateP50 = Get-OptionalProperty $candidateMetric 'p50'
            $candidateP95 = Get-OptionalProperty $candidateMetric 'p95'
            $candidateP99 = Get-OptionalProperty $candidateMetric 'p99'
            $candidateMax = Get-OptionalProperty $candidateMetric 'max'
            $available = $null -ne $controlP95 -and $null -ne $controlP99 -and $null -ne $candidateP95 -and $null -ne $candidateP99
            $deltaP95 = if ($available) { [double]$candidateP95 - [double]$controlP95 } else { $null }
            $deltaP99 = if ($available) { [double]$candidateP99 - [double]$controlP99 } else { $null }
            $p95Limit = if ($available) { [Math]::Max(5.0, [double]$controlP95 * 0.10) } else { $null }
            $p99Limit = if ($available) { [Math]::Max(20.0, [double]$controlP99 * 0.10) } else { $null }
            $p95Regression = $available -and $deltaP95 -gt $p95Limit
            $p99Regression = $available -and $deltaP99 -gt $p99Limit
            $pairRows.Add([pscustomobject]@{
                cell_id = $baseline.cell_id
                pair_id = $group.Name
                order = $baseline.pair_order
                receiveonly_observer_version = if ($QualificationProfile -eq 'Scheduler') { $baseline.receiveonly_observer_version } else { $null }
                metric = $metricPath
                control_status = $baseline.status
                candidate_status = $next.status
                available = $available
                control_p50_us = $controlP50
                candidate_p50_us = $candidateP50
                delta_p50_us = if ($null -ne $controlP50 -and $null -ne $candidateP50) { [double]$candidateP50 - [double]$controlP50 } else { $null }
                control_p95_us = $controlP95
                candidate_p95_us = $candidateP95
                delta_p95_us = $deltaP95
                p95_regression_limit_us = $p95Limit
                p95_regression = $p95Regression
                control_p99_us = $controlP99
                candidate_p99_us = $candidateP99
                delta_p99_us = $deltaP99
                p99_regression_limit_us = $p99Limit
                p99_regression = $p99Regression
                control_max_us = $controlMax
                candidate_max_us = $candidateMax
                delta_max_us = if ($null -ne $controlMax -and $null -ne $candidateMax) { [double]$candidateMax - [double]$controlMax } else { $null }
                control_samples = Get-OptionalProperty $controlMetric 'sample_count'
                candidate_samples = Get-OptionalProperty $candidateMetric 'sample_count'
                favorable_p95 = $available -and $deltaP95 -le 0
                favorable_p99 = $available -and $deltaP99 -le 0
                regression_screen_triggered = $p95Regression -or $p99Regression
            })
        }
    }

    $cellRows = [System.Collections.Generic.List[object]]::new()
    foreach ($group in ($pairRows | Group-Object { $_.cell_id + '|' + $_.metric })) {
        $rows = @($group.Group)
        $availableRows = @($rows | Where-Object available)
        $p95Worse = @($availableRows | Where-Object p95_regression).Count
        $p99Worse = @($availableRows | Where-Object p99_regression).Count
        $triggered = @($availableRows | Where-Object regression_screen_triggered).Count
        $deltaP95 = @($availableRows | ForEach-Object { [double]$_.delta_p95_us })
        $deltaP99 = @($availableRows | ForEach-Object { [double]$_.delta_p99_us })
        $p95DeltaSummary = Get-Percentiles $deltaP95
        $p99DeltaSummary = Get-Percentiles $deltaP99
        $first = $rows | Select-Object -First 1
        $cellRows.Add([pscustomobject]@{
            cell_id = $first.cell_id
            metric = $first.metric
            attempted_pairs = $rows.Count
            available_pairs = $availableRows.Count
            favorable_p95_pairs = @($availableRows | Where-Object favorable_p95).Count
            unfavorable_p95_pairs = @($availableRows | Where-Object { -not $_.favorable_p95 }).Count
            favorable_p99_pairs = @($availableRows | Where-Object favorable_p99).Count
            unfavorable_p99_pairs = @($availableRows | Where-Object { -not $_.favorable_p99 }).Count
            p95_regression_pairs = $p95Worse
            p99_regression_pairs = $p99Worse
            pairs_with_any_tail_regression = $triggered
            screen_complete = $rows.Count -eq 6 -and $availableRows.Count -eq 6
            leader_review_prompt = Get-DispatchPairLeaderReviewPrompt -AttemptedPairs $rows.Count -AvailablePairs $availableRows.Count -P95RegressionPairs $p95Worse -P99RegressionPairs $p99Worse
            p95_delta_sample_count = $deltaP95.Count
            p95_delta_p50_us = Get-OptionalProperty $p95DeltaSummary 'p50'
            p95_delta_p95_us = Get-OptionalProperty $p95DeltaSummary 'p95'
            p95_delta_p99_us = Get-OptionalProperty $p95DeltaSummary 'p99'
            p95_delta_max_us = Get-OptionalProperty $p95DeltaSummary 'max'
            p99_delta_sample_count = $deltaP99.Count
            p99_delta_p50_us = Get-OptionalProperty $p99DeltaSummary 'p50'
            p99_delta_p95_us = Get-OptionalProperty $p99DeltaSummary 'p95'
            p99_delta_p99_us = Get-OptionalProperty $p99DeltaSummary 'p99'
            p99_delta_max_us = Get-OptionalProperty $p99DeltaSummary 'max'
            no_outlier_removed = $true
        })
    }
    [ordered]@{ paired_sessions = $pairRows.ToArray(); cell_summary = $cellRows.ToArray() }
}

function Get-NativeInputLifecycleV1MetricSnapshot {
    param($Row, [string]$MetricName)
    if ($null -eq $Row -or [string]$Row.status -ne 'PASS') { return $null }
    if ($MetricName.StartsWith('receiver.', [System.StringComparison]::Ordinal)) {
        $receiverMetrics = Get-OptionalProperty $Row 'receiver_metrics'
        $source = Get-OptionalProperty $receiverMetrics $MetricName.Substring('receiver.'.Length)
        if ($null -eq $source -or [int](Get-OptionalProperty $source 'sample_count') -le 0 -or
            $null -eq (Get-OptionalProperty $source 'p50') -or
            $null -eq (Get-OptionalProperty $source 'p95') -or
            $null -eq (Get-OptionalProperty $source 'p99') -or
            $null -eq (Get-OptionalProperty $source 'max')) { return $null }
        if ($MetricName -eq 'receiver.observer_handler_latency_us' -and
            [long](Get-OptionalProperty $source 'sample_dropped') -ne 0) { return $null }
        return [pscustomobject]@{
            kind = 'distribution'
            sample_count = [int](Get-OptionalProperty $source 'sample_count')
            p50 = [double](Get-OptionalProperty $source 'p50')
            p95 = [double](Get-OptionalProperty $source 'p95')
            p99 = [double](Get-OptionalProperty $source 'p99')
            max = [double](Get-OptionalProperty $source 'max')
            sample_dropped = Get-OptionalProperty $source 'sample_dropped'
        }
    }
    if ($MetricName -in @('spin_time_us', 'spin_duty_cycle_ppm') -and
        (-not [bool]$Row.spin_time_available -or -not [bool]$Row.spin_time_complete)) { return $null }
    $value = Get-OptionalProperty $Row $MetricName
    if ($null -eq $value) { return $null }
    [pscustomobject]@{ kind = 'session_total'; value = [double]$value; sample_count = 1 }
}

function Get-NativeInputLifecycleV1PairedDiagnostics {
    $profile = Get-PlaybackCoreLifecycleProfile -Version 5
    $schedule = New-NativeInputLifecycleV1CaseSchedule -Profile $profile
    $metricNames = @(
        'worker_cpu_time_us', 'process_cpu_time_us', 'spin_time_us', 'spin_duty_cycle_ppm',
        'receiver.per_key_receive_hold_us', 'receiver.chord_common_receive_hold_us',
        'receiver.down_chord_receive_skew_us', 'receiver.observer_handler_latency_us'
    )
    $pairedRows = [System.Collections.Generic.List[object]]::new()
    $plannedPairs = [System.Collections.Generic.List[object]]::new()
    $seenPairIds = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
    foreach ($case in $schedule.performance_sessions) {
        if ($seenPairIds.Add([string]$case.pair_id)) { $plannedPairs.Add($case) }
    }
    foreach ($plannedPair in $plannedPairs) {
        $baselineRows = @($runRows | Where-Object { $_.pair_id -ceq $plannedPair.pair_id -and $_.role -ceq 'control' })
        $candidateRows = @($runRows | Where-Object { $_.pair_id -ceq $plannedPair.pair_id -and $_.role -ceq 'candidate' })
        $baseline = if ($baselineRows.Count -eq 1) { $baselineRows[0] } else { $null }
        $candidateRow = if ($candidateRows.Count -eq 1) { $candidateRows[0] } else { $null }
        $pairObserved = $baselineRows.Count -eq 1 -and $candidateRows.Count -eq 1
        $identityValid = $pairObserved -and
            [string]$baseline.cell_id -ceq [string]$plannedPair.cell_id -and
            [string]$candidateRow.cell_id -ceq [string]$plannedPair.cell_id -and
            [string]$baseline.pair_order -ceq [string]$plannedPair.pair_order -and
            [string]$candidateRow.pair_order -ceq [string]$plannedPair.pair_order -and
            [int]$baseline.pilot_chord_width -eq [int]$plannedPair.pilot_chord_width -and
            [int]$candidateRow.pilot_chord_width -eq [int]$plannedPair.pilot_chord_width -and
            [string]$baseline.load -ceq [string]$plannedPair.load -and
            [string]$candidateRow.load -ceq [string]$plannedPair.load
        $pairComplete = $identityValid -and [string]$baseline.status -ceq 'PASS' -and [string]$candidateRow.status -ceq 'PASS'
        $pairReason = if (-not $pairObserved) {
            'missing_or_duplicate_role_row'
        } elseif (-not $identityValid) {
            'role_or_pair_identity_mismatch'
        } elseif (-not $pairComplete) {
            'one_or_both_role_rows_incomplete_or_failed'
        } else { $null }
        foreach ($metricName in $metricNames) {
            $expectedKind = if ($metricName.StartsWith('receiver.', [System.StringComparison]::Ordinal)) { 'distribution' } else { 'session_total' }
            $control = if ($pairComplete) { Get-NativeInputLifecycleV1MetricSnapshot -Row $baseline -MetricName $metricName } else { $null }
            $candidateMetric = if ($pairComplete) { Get-NativeInputLifecycleV1MetricSnapshot -Row $candidateRow -MetricName $metricName } else { $null }
            $available = $null -ne $control -and $null -ne $candidateMetric -and $control.kind -ceq $candidateMetric.kind
            $unavailableReason = if ($available) { $null } elseif ($pairReason) { $pairReason } elseif ($null -eq $control -or $null -eq $candidateMetric) { 'metric_unavailable_or_incomplete_in_one_or_both_roles' } else { 'metric_kind_mismatch' }
            $deltaP95 = if ($available -and $control.kind -eq 'distribution') { [double]$candidateMetric.p95 - [double]$control.p95 } else { $null }
            $deltaP99 = if ($available -and $control.kind -eq 'distribution') { [double]$candidateMetric.p99 - [double]$control.p99 } else { $null }
            $p95Limit = if ($available -and $control.kind -eq 'distribution') { [Math]::Max(5.0, [double]$control.p95 * 0.10) } else { $null }
            $p99Limit = if ($available -and $control.kind -eq 'distribution') { [Math]::Max(20.0, [double]$control.p99 * 0.10) } else { $null }
            $deltaValue = if ($available -and $control.kind -eq 'session_total') { [double]$candidateMetric.value - [double]$control.value } else { $null }
            $pairedRows.Add([pscustomobject]@{
                cell_id = [string]$plannedPair.cell_id
                pair_id = [string]$plannedPair.pair_id
                pair_order = [string]$plannedPair.pair_order
                pilot_chord_width = [int]$plannedPair.pilot_chord_width
                load = [string]$plannedPair.load
                pair_observed = $pairObserved
                pair_complete = $pairComplete
                pair_status = if ($pairComplete) { 'PASS' } else { 'INCOMPLETE' }
                unavailable_reason = $unavailableReason
                control_status = if ($baseline) { [string]$baseline.status } else { 'MISSING_OR_DUPLICATE' }
                candidate_status = if ($candidateRow) { [string]$candidateRow.status } else { 'MISSING_OR_DUPLICATE' }
                metric = $metricName
                metric_kind = $expectedKind
                available = $available
                control_value_us = if ($available -and $control.kind -eq 'session_total') { $control.value } else { $null }
                candidate_value_us = if ($available -and $candidateMetric.kind -eq 'session_total') { $candidateMetric.value } else { $null }
                delta_value_us = $deltaValue
                control_p50 = if ($available -and $control.kind -eq 'distribution') { $control.p50 } else { $null }
                candidate_p50 = if ($available -and $candidateMetric.kind -eq 'distribution') { $candidateMetric.p50 } else { $null }
                delta_p50 = if ($available -and $control.kind -eq 'distribution') { [double]$candidateMetric.p50 - [double]$control.p50 } else { $null }
                control_p95 = if ($available -and $control.kind -eq 'distribution') { $control.p95 } else { $null }
                candidate_p95 = if ($available -and $candidateMetric.kind -eq 'distribution') { $candidateMetric.p95 } else { $null }
                delta_p95 = $deltaP95
                control_p99 = if ($available -and $control.kind -eq 'distribution') { $control.p99 } else { $null }
                candidate_p99 = if ($available -and $candidateMetric.kind -eq 'distribution') { $candidateMetric.p99 } else { $null }
                delta_p99 = $deltaP99
                control_max = if ($available -and $control.kind -eq 'distribution') { $control.max } else { $null }
                candidate_max = if ($available -and $candidateMetric.kind -eq 'distribution') { $candidateMetric.max } else { $null }
                delta_max = if ($available -and $control.kind -eq 'distribution') { [double]$candidateMetric.max - [double]$control.max } else { $null }
                control_sample_count = if ($available) { $control.sample_count } else { $null }
                candidate_sample_count = if ($available) { $candidateMetric.sample_count } else { $null }
                p95_review_trigger = $available -and $control.kind -eq 'distribution' -and $deltaP95 -gt $p95Limit
                p99_review_trigger = $available -and $control.kind -eq 'distribution' -and $deltaP99 -gt $p99Limit
                review_trigger_is_not_a_pass_gate = $true
            })
        }
    }
    $cellSummaries = [System.Collections.Generic.List[object]]::new()
    $plannedCells = [System.Collections.Generic.List[object]]::new()
    $seenCellIds = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
    foreach ($case in $schedule.performance_sessions) {
        if ($seenCellIds.Add([string]$case.cell_id)) { $plannedCells.Add($case) }
    }
    foreach ($plannedCell in $plannedCells) {
      foreach ($metricName in $metricNames) {
        $rows = @($pairedRows | Where-Object { $_.cell_id -ceq $plannedCell.cell_id -and $_.metric -ceq $metricName })
        $availableRows = @($rows | Where-Object available)
        $summaryKind = if ($metricName.StartsWith('receiver.', [System.StringComparison]::Ordinal)) { 'distribution' } else { 'session_total' }
        $observedPairs = @($rows | Where-Object pair_observed).Count
        $scalarDeltas = @($availableRows | Where-Object metric_kind -eq 'session_total' | ForEach-Object { [double]$_.delta_value_us })
        $deltaP50 = @($availableRows | Where-Object metric_kind -eq 'distribution' | ForEach-Object { [double]$_.delta_p50 })
        $deltaP95 = @($availableRows | Where-Object metric_kind -eq 'distribution' | ForEach-Object { [double]$_.delta_p95 })
        $deltaP99 = @($availableRows | Where-Object metric_kind -eq 'distribution' | ForEach-Object { [double]$_.delta_p99 })
        $deltaMax = @($availableRows | Where-Object metric_kind -eq 'distribution' | ForEach-Object { [double]$_.delta_max })
        $cellSummaries.Add([pscustomobject]@{
            cell_id = [string]$plannedCell.cell_id; metric = $metricName; metric_kind = $summaryKind
            planned_pairs = 6; attempted_pairs = $observedPairs; observed_pairs = $observedPairs
            available_pairs = $availableRows.Count; missing_pairs = 6 - $observedPairs
            incomplete_pairs = @($rows | Where-Object { $_.pair_observed -and -not $_.available }).Count
            screen_complete = $observedPairs -eq 6 -and $availableRows.Count -eq 6
            session_total_delta = if ($summaryKind -eq 'session_total' -and $scalarDeltas.Count -gt 0) { Get-Percentiles $scalarDeltas } else { $null }
            p50_delta = if ($summaryKind -eq 'distribution' -and $deltaP50.Count -gt 0) { Get-Percentiles $deltaP50 } else { $null }
            p95_delta = if ($summaryKind -eq 'distribution' -and $deltaP95.Count -gt 0) { Get-Percentiles $deltaP95 } else { $null }
            p99_delta = if ($summaryKind -eq 'distribution' -and $deltaP99.Count -gt 0) { Get-Percentiles $deltaP99 } else { $null }
            max_delta = if ($summaryKind -eq 'distribution' -and $deltaMax.Count -gt 0) { Get-Percentiles $deltaMax } else { $null }
            p95_review_trigger_pairs = @($availableRows | Where-Object p95_review_trigger).Count
            p99_review_trigger_pairs = @($availableRows | Where-Object p99_review_trigger).Count
            review_screen = 'trigger-only; missing pairs remain unavailable and are not replaced with zero'
            no_pooling_across_cells = $true
        })
      }
    }
    [ordered]@{ paired_sessions = $pairedRows.ToArray(); cell_summary = $cellSummaries.ToArray() }
}

try {
    if ($isPlaybackCoreLifecycle) {
        if ($isNativeInputLifecycleV1) {
            if ($PlanOnly -and ($Stage -ne 'Final' -or -not $ControlManifest -or $OwnerApprovedReceiveOnlyRun)) {
                throw 'NativeInputLifecycleV1 PlanOnly requires Stage Final, both exact role manifests, and no execution authorization'
            }
            if (-not $PlanOnly -and ($Stage -notin @('Canary','Final') -or -not $ControlManifest -or -not $OwnerApprovedReceiveOnlyRun)) {
                throw 'NativeInputLifecycleV1 execution permits only the receipt-gated Canary or Final stage with both exact role manifests'
            }
        } else {
            if ($PlanOnly -and $OwnerApprovedReceiveOnlyRun) {
                throw '-OwnerApprovedReceiveOnlyRun cannot be combined with -PlanOnly'
            }
            if (-not $PlanOnly -and -not $OwnerApprovedReceiveOnlyRun) {
                throw 'PlaybackCoreLifecycle execution requires -OwnerApprovedReceiveOnlyRun after the repository owner explicitly approves this Windows machine, target receiver, and physical input scope'
            }
            if ($Stage -ne 'Final' -or -not $ControlManifest) {
                throw 'PlaybackCoreLifecycle -PlanOnly requires -Stage Final with candidate and baseline manifests'
            }
        }
    }
    if ($PlanOnly -and -not $isPlaybackCoreLifecycle) { throw '-PlanOnly is available only with PlaybackCoreLifecycle' }
    if ($isSessionRedesignProfile -and $Stage -ne 'Final') {
        throw 'DispatchSessionRedesignM3 permits only its single fail-stop Final plan; standalone Canary, Smoke, and Compare are not authorized'
    }
    if ($Stage -in @('Canary', 'Smoke') -and $ControlManifest -and -not ($isNativeInputLifecycleV1 -and $Stage -eq 'Canary')) { throw ($Stage + ' accepts only -CandidateManifest; control manifests are reserved for Compare and Final') }
    if ($Stage -eq 'Canary' -and $QualificationProfile -notin @('FrameSnapshot', 'DispatchCleanupM3', 'NativeInputLifecycleV1')) { throw 'Canary is not available for this qualification profile' }
    if ($Stage -in @('Compare', 'Final') -and -not $ControlManifest) { throw ($Stage + ' requires -ControlManifest') }
    Assert-QualificationTimingMargin -RequestedStage $Stage -Profile $QualificationProfile -MarginUs $TimingMarginUs -PairCount $Pairs -SampleDurationSeconds $SampleSeconds | Out-Null
    Assert-AbsolutePath $CandidateManifest 'candidate manifest'
    Assert-AbsolutePath $OutputRoot 'output root'
    Assert-OutsideRepository $evidenceRoot 'output root'
    if (Test-Path -LiteralPath $evidenceRoot) {
        if ((Get-ChildItem -LiteralPath $evidenceRoot -Force | Measure-Object).Count -ne 0) { throw 'output root must be absent or empty' }
    } elseif (-not $PlanOnly -and -not $isNativeInputLifecycleV1) {
        New-Item -ItemType Directory -Path $evidenceRoot | Out-Null
    }
    if (Test-Path -LiteralPath $zipPath) { throw ('evidence archive already exists: ' + $zipPath) }
    $source = Get-CurrentSourceIdentity
    $rustcVersion = (& rustc -Vv) -join [Environment]::NewLine
    if ($LASTEXITCODE -ne 0) { throw 'could not identify active rustc version' }
    $candidate = Read-And-VerifyManifest $candidateManifestPath 'candidate'
    if ($isDispatchCleanupM3) {
        if ($candidate.source_revision -ne $dispatchCleanupM3.CandidateRevision -or $candidate.source_tree_sha -ne $dispatchCleanupM3.CandidateTree -or
            $candidate.source_revision -eq $head) {
            throw 'DispatchCleanupM3 candidate must remain the accepted M2 source; runner HEAD cannot substitute as candidate binary source'
        }
    } elseif ($candidate.source_revision -ne $head -or $candidate.source_tree_sha -ne $tree) {
        throw 'candidate manifest must name the current clean source revision and tree'
    }
    if ($candidate.rustc_version -ne $rustcVersion.Trim()) { throw 'candidate manifest rustc identity differs from the active toolchain' }
    if ($Stage -in @('Compare', 'Final') -or ($isNativeInputLifecycleV1 -and $Stage -eq 'Canary')) {
        Assert-AbsolutePath $ControlManifest 'control manifest'
        $control = Read-And-VerifyManifest $controlManifestPath 'control'
        if ($isSessionRedesignProfile -and
            ($control.source_revision -ne $sessionRedesignProfile.BaselineRevision -or
                $control.source_tree_sha -ne $sessionRedesignProfile.BaselineTree)) {
            throw 'DispatchSessionRedesignM3 control manifest must use the exact pinned baseline revision and tree'
        }
        if (-not $qualifiedProfile -and $Stage -eq 'Compare' -and -not $control.c1_timed_verified -and -not ($control.guard_mode -eq 'frozen' -and $candidate.guard_mode -eq 'adaptive')) {
            throw 'Compare requires the leader-approved C1-TIMED control or a Frozen vs Adaptive comparison'
        }
        if ($Stage -eq 'Final' -and $control.c1_timed_verified) {
            throw 'C1-TIMED is authorized only for Compare A, not Final'
        }
        if ($control.rustc_version -ne $candidate.rustc_version -or $control.cargo_profile -ne $candidate.cargo_profile -or
            (@($control.cargo_features) -join ',') -ne (@($candidate.cargo_features) -join ',') -or
            $control.target -ne $candidate.target -or $control.workload_version -ne $candidate.workload_version -or
            ($qualifiedProfile -and ($control.qualification_profile -ne $candidate.qualification_profile -or
                $control.receiveonly_observer_mode -ne $candidate.receiveonly_observer_mode -or
                $control.receiveonly_observer_version -ne $candidate.receiveonly_observer_version)) -or
            ($QualificationProfile -in @('FrameSnapshot', 'DispatchCleanupM3') -and
                ($control.performance_timing_margin_us -ne 0 -or $candidate.performance_timing_margin_us -ne 0 -or
                    $control.safety_timing_margin_us -ne 500 -or $candidate.safety_timing_margin_us -ne 500)) -or
            ($isSessionRedesignProfile -and
                ($control.performance_timing_margin_us -ne 500 -or $candidate.performance_timing_margin_us -ne 500 -or
                    $control.safety_timing_margin_us -ne 500 -or $candidate.safety_timing_margin_us -ne 500 -or
                    $control.cargo_lock_sha256 -ne $candidate.cargo_lock_sha256))) {
            throw 'control and candidate manifests do not have matching compiler, target, profile, feature, and workload identities'
        }
        if (-not $isDispatchCleanupM3) {
            if ($isPlaybackCoreLifecycle) {
                Assert-PlaybackCoreLifecyclePairLineage -RepositoryRoot $root `
                    -ProfileVersion $playbackCoreProfile.Version `
                    -CandidateRevision $candidate.source_revision `
                    -RemoteTipRevision $source.candidate_lineage_tip_revision `
                    -ControlRevision $control.source_revision `
                    -ControlTree $control.source_tree_sha `
                    -CandidateLockSha256 $candidate.cargo_lock_sha256 `
                    -ControlLockSha256 $control.cargo_lock_sha256 | Out-Null
            } else {
                & git -C $root merge-base --is-ancestor $control.source_revision HEAD
                if ($LASTEXITCODE -ne 0) { throw 'control source revision is not an ancestor of the candidate checkout' }
            }
        }
    }

    if ($isNativeInputLifecycleV1 -and -not $PlanOnly) {
        Assert-AbsolutePath $NativeInputPlanPath 'NativeInputLifecycleV1 plan'
        Assert-AbsolutePath $ExecutionApprovalReceiptPath 'NativeInputLifecycleV1 Owner/Leader receipt'
        Assert-OutsideRepository ([System.IO.Path]::GetFullPath($NativeInputPlanPath)) 'NativeInputLifecycleV1 plan'
        Assert-OutsideRepository ([System.IO.Path]::GetFullPath($ExecutionApprovalReceiptPath)) 'NativeInputLifecycleV1 Owner/Leader receipt'
        if (-not (Test-Path -LiteralPath $NativeInputPlanPath -PathType Leaf) -or
            -not (Test-Path -LiteralPath $ExecutionApprovalReceiptPath -PathType Leaf)) {
            throw 'NativeInputLifecycleV1 plan and independently authorized Owner/Leader receipt must exist before output creation'
        }
        $actualPlanSha = Get-Sha256 $NativeInputPlanPath
        $actualReceiptSha = Get-Sha256 $ExecutionApprovalReceiptPath
        if ($actualPlanSha -cne $ExpectedNativeInputPlanSha256 -or
            $actualReceiptSha -cne $ExpectedExecutionApprovalReceiptSha256) {
            throw 'NativeInputLifecycleV1 exact plan or Owner/Leader receipt hash mismatch before output creation'
        }
        $nativeExecutionPlan = Get-Content -LiteralPath $NativeInputPlanPath -Raw | ConvertFrom-Json
        $nativeExecutionReceipt = Get-Content -LiteralPath $ExecutionApprovalReceiptPath -Raw | ConvertFrom-Json
        $receiverHostSha = Get-Sha256 (Get-Process -Id $PID).Path
        foreach ($plannedCase in @($nativeExecutionPlan.execution_cases)) {
            $roleManifest = if ($plannedCase.role -eq 'Baseline') { $control } else { $candidate }
            Assert-NativeInputLifecycleV1PlanBinding -Plan $nativeExecutionPlan -Manifest $roleManifest `
                -ActualPlanSha256 $actualPlanSha -ExpectedPlanSha256 $ExpectedNativeInputPlanSha256 `
                -Scenario ([string]$plannedCase.scenario) -Workload ([string]$plannedCase.workload) `
                -PilotChordWidth ([int]$plannedCase.pilot_chord_width) -CaseId ([string]$plannedCase.case_id) `
                -PairId ([string]$plannedCase.pair_id) -PairOrder ([string]$plannedCase.pair_order) `
                -LoadCondition ([string]$plannedCase.load) -PreflightOnly `
                -ActualCaseRunnerSha256 (Get-Sha256 $caseRunner) `
                -ActualQualifierSha256 (Get-Sha256 $PSCommandPath) `
                -ActualReceiverScriptSha256 (Get-Sha256 (Join-Path $PSScriptRoot 'native_acceptance_sink.ps1')) `
                -ActualReceiverHostSha256 $receiverHostSha | Out-Null
        }
        $currentMachineContext = Get-NativeInputLifecycleV1MachineContext
        foreach ($property in @('machine_name_sha256','machine_guid_sha256','windows_build','user_sid_sha256','session_id','session_name','boot_time_utc','user_interactive')) {
            if ([string]$nativeExecutionPlan.machine_session_context.$property -cne [string]$currentMachineContext[$property]) {
                throw ('NativeInputLifecycleV1 plan was prepared for a different machine/session: ' + $property)
            }
        }
        $admissionCaseId = if ($Stage -eq 'Canary') { [string]$nativeExecutionPlan.canary_case_ids[0] } else { [string]$nativeExecutionPlan.execution_cases[0].case_id }
        $verifiedIssueEvidence = Get-NativeInputLifecycleV1VerifiedIssueEvidence -Plan $nativeExecutionPlan -Receipt $nativeExecutionReceipt
        $nativeExecutionAdmission = Assert-NativeInputLifecycleV1ExecutionApproval `
            -Plan $nativeExecutionPlan -Receipt $nativeExecutionReceipt -ActualReceiptSha256 $actualReceiptSha `
            -ExpectedReceiptSha256 $ExpectedExecutionApprovalReceiptSha256 -PlanSha256 $actualPlanSha `
            -Stage $Stage -CaseId $admissionCaseId -MachineContext $currentMachineContext `
            -VerifiedIssueEvidence $verifiedIssueEvidence
        if ($head -cne [string]$nativeExecutionPlan.generated_from.source_revision -or
            $tree -cne [string]$nativeExecutionPlan.generated_from.source_tree -or
            $source.candidate_lineage_tip_revision -cne $head -or
            -not [string]::IsNullOrWhiteSpace([string](& git -C $root status --porcelain --untracked-files=all))) {
            throw 'NativeInputLifecycleV1 execution requires this clean exact pushed candidate and immutable remote tip before output creation'
        }
        $nativeExecutionPlanSha256 = $actualPlanSha
        $nativeExecutionReceiptSha256 = $actualReceiptSha
        $nativeExecutionIssueEvidence = $verifiedIssueEvidence
        $nativeExecutionCapSeconds = [int]$nativeExecutionReceipt.execution_scope.wall_clock_admission_cap_seconds
        $nativeApprovedCaseIds = @($nativeExecutionReceipt.execution_scope.case_ids | ForEach-Object { [string]$_ })
        $nativeExecutionCases = @(
            foreach ($approvedCaseId in $nativeApprovedCaseIds) {
                $matches = @($nativeExecutionPlan.execution_cases | Where-Object case_id -ceq $approvedCaseId)
                if ($matches.Count -ne 1) { throw ('NativeInputLifecycleV1 receipt case is missing or duplicated in the plan: ' + $approvedCaseId) }
                $matches[0]
            }
        )
        $nativeExecutionAdmissionComplete = $true
    }
    if (-not $PlanOnly -and $isNativeInputLifecycleV1 -and -not (Test-Path -LiteralPath $evidenceRoot)) {
        New-Item -ItemType Directory -Path $evidenceRoot | Out-Null
    }

    if ($PlanOnly) {
        if ($isNativeInputLifecycleV1) {
            if (-not $control -or $Stage -ne 'Final' -or
                [string]::IsNullOrWhiteSpace($AuthoredStreamParityEvidencePath)) {
                throw 'NativeInputLifecycleV1 PlanOnly requires Stage Final, both role manifests, and actual authored-stream parity evidence'
            }
            $parity = Assert-NativeInputLifecycleV1AuthoredStreamParityEvidence `
                -Path $AuthoredStreamParityEvidencePath -RepositoryRoot $root `
                -CandidateRevision $candidate.source_revision -CandidateTree $candidate.source_tree_sha
            $receiverHostPath = (Get-Process -Id $PID).Path
            $receiverHostSha256 = Get-Sha256 $receiverHostPath
            $machineContext = Get-NativeInputLifecycleV1MachineContext
            $roleBindings = @(
                (New-NativeInputLifecycleV1RoleBinding -Role Baseline -Manifest $control -ReceiverHostSha256 $receiverHostSha256),
                (New-NativeInputLifecycleV1RoleBinding -Role Candidate -Manifest $candidate -ReceiverHostSha256 $receiverHostSha256)
            )
            $caseSchedule = New-NativeInputLifecycleV1CaseSchedule -Profile $playbackCoreProfile
            $preflightCases = @($caseSchedule.execution_cases)
            $pairCount = $caseSchedule.performance_pair_count
            $plan = [ordered]@{
                schema_version = 2
                qualification_profile = $QualificationProfile
                workload_version = $playbackCoreProfile.WorkloadVersion
                mode = 'PlanOnly'
                plan_status = 'PLANNED_NOT_OBSERVED'
                execution_gate_status = 'REQUIRES_EXTERNAL_OWNER_RECEIPT_AND_SUBSEQUENT_LEADER_ORDER'
                physical_execution_status = 'LOCKED_NO_OWNER_AND_LEADER_AUTHORIZATION'
                generated_from = [ordered]@{
                    branch = $source.branch; source_revision = $source.revision; source_tree = $source.tree
                    remote_tip_revision = $source.candidate_lineage_tip_revision
                    remote_tip_verified = [bool]$source.candidate_lineage_verified
                }
                machine_session_context = $machineContext
                role_bindings = $roleBindings
                receiver_contract = [ordered]@{
                    role = 'ReceiveOnly'; target_class = $playbackCoreProfile.TargetIdentity.target_class
                    target_name = $playbackCoreProfile.TargetIdentity.target_name; game_target = $false
                    input_policy = 'receives_only'; observer_mode = $playbackCoreProfile.ObserverMode
                    observer_version = $playbackCoreProfile.ObserverVersion
                    event_schema_version = $playbackCoreProfile.ObserverEventSchemaVersion
                    script_sha256 = $roleBindings[1].receiver_script_sha256
                    host_sha256 = $roleBindings[1].receiver_host_sha256
                    runtime_hwnd_pid_start_filetime_event_log_id = 'CAPTURE_AND_RECHECK_AT_OWNER_AUTHORIZED_RUN'
                    foreground_policy = 'manual foreground only; no activation request'
                }
                focus_probe_contract = [ordered]@{
                    role = 'InertFocusProbe'; target_class = 'project-owned-inert-focus-probe'
                    game_target = $false; script_sha256 = $roleBindings[1].receiver_script_sha256
                    host_sha256 = $roleBindings[1].receiver_host_sha256
                    eligible_scenario = 'focus-return-no-resume'
                    runtime_identity = 'CAPTURE_AND_RECHECK_IF_SCENARIO_ADMITTED'
                }
                authored_stream_parity_status = $parity.status
                authored_stream_parity_contract = $parity.contract
                authored_stream_parity_sha256 = $parity.sha256
                authored_stream_parity_test = $parity.test_name
                authored_stream_parity_test_source_blob_sha = $parity.test_source_blob_sha
                authored_stream_width_digests = $parity.width_digests
                performance_plan = [ordered]@{
                    workload = 'chord-width-pilot-v1'
                    widths = @(1, 5, 15)
                    loads = @('Quiet', 'Contention')
                    pairs_per_width_load_cell = 6
                    pair_count = $caseSchedule.performance_pair_count
                    role_sessions = $caseSchedule.performance_role_session_count
                    pair_order_count = 6
                    pair_order = 'AB/BA alternating'
                    first_role_order = 'odd pairs Baseline then Candidate; even pairs Candidate then Baseline'
                    onset_count = $playbackCoreProfile.CharacterizationOnsetCount
                    cadence_us = $playbackCoreProfile.CharacterizationCadenceUs
                    sample_seconds = $playbackCoreProfile.SampleSeconds
                    game_fps = 60
                    timing_margin_us = 500
                    configured_H_us = 17167
                    observer_mode = $playbackCoreProfile.ObserverMode
                    observer_version = $playbackCoreProfile.ObserverVersion
                    expected_width_1_events = 300
                    expected_width_5_events = 1500
                    expected_width_15_events = 4500
                    status = 'PLANNED_NOT_OBSERVED'
                }
                safety_scenarios = @($playbackCoreProfile.SafetyScenarios)
                safety_row_count = $caseSchedule.safety_row_count
                safety_status = 'PLANNED_NOT_OBSERVED'
                performance_sessions = @($caseSchedule.performance_sessions)
                safety_cases = @($caseSchedule.safety_cases)
                execution_cases = @($caseSchedule.execution_cases)
                canary_case_ids = @($caseSchedule.canary_case_ids)
                planned_case_count = $caseSchedule.planned_case_count
                preflight_cases = $preflightCases
                metric_availability = [ordered]@{
                    status = 'SOURCE_SCHEMA_AVAILABLE_PHYSICAL_SAMPLES_NOT_RUN'
                    metrics = @(
                        [ordered]@{ name = 'eligible-to-pre-call-us'; source = 'native_timing_telemetry eligibility/deadline-crossing timestamps'; healthy_row = 'available when exact telemetry samples are complete' },
                        [ordered]@{ name = 'wait-to-pre-call-us'; source = 'native_timing_telemetry waiter-return to pre-call QPC'; healthy_row = 'available when exact telemetry samples are complete' },
                        [ordered]@{ name = 'pre-call-to-completion-us'; source = 'native_timing_telemetry SendInput envelope'; healthy_row = 'available when exact telemetry samples are complete' },
                        [ordered]@{ name = 'worker-cpu-us'; source = 'worker_cpu_time_us in lifecycle report'; healthy_row = 'available where worker snapshot exists' },
                        [ordered]@{ name = 'worker-spin-us'; source = 'spin_time_us with availability/completeness fields'; healthy_row = 'available only when spin observation is complete' },
                        [ordered]@{ name = 'receiver-key-hold-and-chord-skew-us'; source = 'ReceiveOnly observed_qpc_ticks paired by scan code and grouped by frozen chord width'; healthy_row = 'available only after exact event reconciliation; receiver arrival intervals are not sender H' },
                        [ordered]@{ name = 'receiver-handler-latency-us'; source = 'ReceiveOnly observer_summary handler latency quantiles and sample counts'; healthy_row = 'available only when observer samples are present and undropped' },
                        [ordered]@{ name = 'stop-to-worker-release-verified-us'; source = 'terminal safety lifecycle measurement'; healthy_row = 'not applicable to ordinary performance rows' },
                        [ordered]@{ name = 'raw-up-syscall-count'; source = 'TerminalSendAttemptEvidence on terminal cleanup rows'; healthy_row = 'not applicable to ordinary performance rows' },
                        [ordered]@{ name = 'worker-joined-to-next-playback-start-us'; source = 'ordered adjacent-session lifecycle measurement'; healthy_row = 'not available unless successor transition is measured' }
                    )
                    missing_mandatory_comparable_measurement = 'INCONCLUSIVE_OR_BLOCKED; never substitute zero'
                }
                raw_evidence_schema = [ordered]@{
                    event_window = 'sink-event-window.json: exact current-run ReceiveOnly events and sequence range'
                    observer = 'sink-observer-summary.json: queue totals, drops, writer failures, QPC frequency and latency samples'
                    sender = 'rt-native-acceptance.jsonl: report details and native_timing_telemetry records'
                    run_binding = 'run-config.json and invocation.json: plan/receipt/manifests/receiver identity'
                    safety_focus = 'focus-probe-events.jsonl and focus-probe ready record when the frozen row requires the inert probe'
                }
                correctness_criteria = [ordered]@{
                    performance = '150 authored onsets; 300*width ReceiveOnly key events; no unexpected, missing, duplicate, unpaired, dropped, or invalid evidence; no unreconciled cleanup obligation; verify sender completion-anchored H separately from receiver holds'
                    safety = 'scenario-specific expected disposition and terminal evidence; no blanket success requirement; preserve permitted cleanup evidence; unresolved residue or unexpected destination fails closed'
                    comparison = 'matched complete pairs only; no pooling across cells; per-session p50/p95/p99/max and paired deltas/dispersion for available metrics'
                    regression_review_trigger_only = 'p95 delta > max(5 us, 10% control p95), or p99 delta > max(20 us, 10% control p99), in at least 4 of 6 pairs in a cell; review trigger only, not automatic pass'
                }
                canary_scope = [ordered]@{
                    case_ids = @($caseSchedule.canary_case_ids)
                    performance = 'first width-1 Quiet AB pair'
                    safety = 'existing stop-cleanup row for each role'
                    wall_clock_admission_cap_seconds = 300
                    cap_semantics = 'stop admitting cases at cap; current case completes through existing graceful path; never force-kill sender'
                }
                full_campaign_scope = [ordered]@{
                    maximum_case_count = 86
                    performance_pairs = 36
                    performance_role_sessions = 72
                    safety_rows = 14
                    proposed_wall_clock_admission_cap_seconds = 6880
                    cap_basis = '86 rows x 80 seconds bounded receiver-ready/focus/sample/observer-close windows = 6880 seconds, plus no guarantee for active-row completion'
                    cap_semantics = 'stop admitting cases at cap; preserve active case evidence and complete via existing graceful path; never force-kill sender'
                }
                native_attempts = 0
                receiver_started = $false
                harness_started = $false
                sendinput_calls = 0
            }
            New-Item -ItemType Directory -Force -Path $evidenceRoot | Out-Null
            $planPath = Join-Path $evidenceRoot 'native-input-lifecycle-v1-plan.json'
            $planJson = ConvertTo-Json -InputObject $plan -Depth 10
            [System.IO.File]::WriteAllText($planPath, $planJson, [System.Text.UTF8Encoding]::new($false))
            $planSha256 = Get-Sha256 $planPath
            $preflightResults = [System.Collections.Generic.List[object]]::new()
            $caseIndex = 0
            foreach ($plannedCase in $plan.preflight_cases) {
                $caseIndex++
                $manifest = if ($plannedCase.role -eq 'Baseline') { $control } else { $candidate }
                $caseOutputRoot = Join-Path $evidenceRoot ('case-preflight-' + $caseIndex.ToString('00'))
                $caseArgs = @(
                    '-NoProfile', '-File', $caseRunner,
                    '-QualificationProfile', $QualificationProfile,
                    '-Scenario', [string]$plannedCase.scenario,
                    '-Workload', [string]$plannedCase.workload,
                    '-TimingMarginUs', [string]$plannedCase.timing_margin_us,
                    '-GameFps', [string]$plannedCase.game_fps,
                    '-TimingObserverForQualification',
                    '-HarnessPath', [string]$manifest.resolved_binary_path,
                    '-HarnessManifestPath', [string]$manifest.manifest_path,
                    '-OutputRoot', $caseOutputRoot
                )
                $caseRunnerProjection = @(Get-NativeInputLifecycleV1CaseRunnerArgumentTail -Case $plannedCase `
                    -PlanPath $planPath -ExpectedPlanSha256 $planSha256 -Stage $Stage -PreflightOnly)
                $caseArgs += $caseRunnerProjection
                $argumentProjection = @(Get-NativeInputLifecycleV1ChildArgumentTail -Case $plannedCase)
                $caseOutput = @(& (Get-Command pwsh.exe).Source @caseArgs 2>&1)
                $caseExit = $LASTEXITCODE
                $caseText = ($caseOutput | ForEach-Object { [string]$_ }) -join [Environment]::NewLine
                if ($caseExit -ne 0 -or -not $caseText.Contains('CASE_PREFLIGHT_ONLY PASS profile=NativeInputLifecycleV1') -or
                    -not $caseText.Contains('case_id=' + [string]$plannedCase.case_id) -or
                    -not $caseText.Contains('load=' + [string]$plannedCase.load) -or
                    (Test-Path -LiteralPath $caseOutputRoot)) {
                    throw ('NativeInputLifecycleV1 ' + $plannedCase.role + ' case preflight failed for ' +
                        $plannedCase.case_id + '/' + $plannedCase.scenario + '/' + $plannedCase.workload + '/' + $plannedCase.load + '/' + $plannedCase.pilot_chord_width +
                        ' (exit=' + $caseExit + '): ' + $caseText)
                }
                $preflightResults.Add([ordered]@{
                    case_id = $plannedCase.case_id; case_kind = $plannedCase.case_kind; role = $plannedCase.role
                    cell_id = $plannedCase.cell_id
                    scenario = $plannedCase.scenario; workload = $plannedCase.workload; load = $plannedCase.load
                    pair_id = $plannedCase.pair_id; pair_index = $plannedCase.pair_index; pair_order = $plannedCase.pair_order
                    execution_eligibility = $plannedCase.execution_eligibility
                    pilot_chord_width = $plannedCase.pilot_chord_width; observer_mode = $plannedCase.observer_mode
                    expected_down_events = $plannedCase.expected_down_events
                    expected_up_events = $plannedCase.expected_up_events
                    expected_total_observer_events = $plannedCase.expected_total_observer_events
                    child_argument_tail = $argumentProjection
                    case_runner_argument_tail = $caseRunnerProjection
                    output_root_created = $false
                    receiver_started = $false; harness_started = $false; exit_code = $caseExit; output = $caseText
                })
            }
            $resultsPath = Join-Path $evidenceRoot 'native-input-lifecycle-v1-case-preflight-results.json'
            [ordered]@{
                schema_version = 2; qualification_profile = $QualificationProfile
                plan_path = $planPath; plan_sha256 = $planSha256
                physical_execution_status = 'LOCKED_NO_OWNER_AND_LEADER_AUTHORIZATION'
                execution_gate_status = 'REQUIRES_EXTERNAL_OWNER_RECEIPT_AND_SUBSEQUENT_LEADER_ORDER'
                preflight_case_count = $preflightResults.Count
                all_passed = $true; results = $preflightResults.ToArray()
            } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $resultsPath -Encoding UTF8
            $preflightResultsSha256 = Get-Sha256 $resultsPath
            $summary = [ordered]@{
                schema_version = $qualificationReportSchemaVersion
                run_id = $runId
                stage = $Stage
                qualification_profile = $QualificationProfile
                source_revision = $head
                source_tree_sha = $tree
                source_tree_clean = $true
                run_count = 0
                passed_count = 0
                failure_count = 0
                failures = @()
                disposition = 'PLAN_ONLY_PREFLIGHT_PASS'
                plan_only = $true
                plan_status = 'PLANNED_NOT_OBSERVED'
                physical_execution_status = 'LOCKED_NO_OWNER_AND_LEADER_AUTHORIZATION'
                execution_gate_status = 'REQUIRES_EXTERNAL_OWNER_RECEIPT_AND_SUBSEQUENT_LEADER_ORDER'
                native_attempts = 0
                receiver_started = $false
                harness_started = $false
                sendinput_calls = 0
                baseline_manifest_sha256 = $control.manifest_sha256
                baseline_binary_sha256 = $control.binary_sha256
                candidate_manifest_sha256 = $candidate.manifest_sha256
                candidate_binary_sha256 = $candidate.binary_sha256
                plan_path = $planPath
                plan_sha256 = $planSha256
                preflight_results_path = $resultsPath
                preflight_results_sha256 = $preflightResultsSha256
                preflight_case_count = $preflightResults.Count
                preflight_all_passed = $true
                performance_pair_count = $caseSchedule.performance_pair_count
                performance_role_session_count = $caseSchedule.performance_role_session_count
                safety_row_count = $caseSchedule.safety_row_count
                canary_case_ids = $caseSchedule.canary_case_ids
                non_comparable_rows = @($plan.execution_cases | Where-Object execution_eligibility -eq 'NON_COMPARABLE' | ForEach-Object { $_.case_id })
                authored_stream_parity_contract = $parity.contract
                authored_stream_parity_status = $parity.status
                authored_stream_parity_sha256 = $parity.sha256
                performance_plan = $plan.performance_plan
                safety_scenarios = @($plan.safety_scenarios)
                safety_status = $plan.safety_status
            }
            $summaryPath = Join-Path $evidenceRoot 'summary.json'
            $summary | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $summaryPath -Encoding UTF8
            [System.IO.File]::WriteAllText(
                (Join-Path $evidenceRoot 'failures.json'),
                (ConvertTo-Json -InputObject @() -Depth 6),
                [System.Text.UTF8Encoding]::new($false)
            )
            $commandsPath = Join-Path $evidenceRoot 'commands.txt'
            $commandLines = @($commandRows.ToArray())
            if ($commandLines.Count -gt 0) {
                Set-Content -LiteralPath $commandsPath -Value $commandLines -Encoding UTF8
            } else {
                [System.IO.File]::WriteAllText($commandsPath, '', [System.Text.UTF8Encoding]::new($false))
            }
            $summaryMarkdown = @(
                '# NativeInputLifecycleV1 PlanOnly preflight',
                '',
                ('- Run: `' + $runId + '`'),
                ('- Source: `' + $head + '` tree `' + $tree + '` (clean pushed candidate)'),
                ('- Baseline manifest/binary SHA-256: `' + $control.manifest_sha256 + '` / `' + $control.binary_sha256 + '`'),
                ('- Candidate manifest/binary SHA-256: `' + $candidate.manifest_sha256 + '` / `' + $candidate.binary_sha256 + '`'),
                ('- Plan: `' + $planPath + '` SHA-256 `' + $planSha256 + '`; status `PLANNED_NOT_OBSERVED`.'),
                ('- Authored-stream parity: `' + $parity.contract + '` SHA-256 `' + $parity.sha256 + '`; PASS.'),
                ('- Nonphysical case preflights: ' + $preflightResults.Count + '/' + $preflightResults.Count + ' passed; results SHA-256 `' + $preflightResultsSha256 + '`.'),
                '- Timed sessions attempted: 0; timing and cleanup behavior were not observed.',
                '- Physical execution: `LOCKED_NO_OWNER_AND_LEADER_AUTHORIZATION`; receiver/harness not started; SendInput calls: 0.',
                '- Execution gate: external Owner receipt plus a subsequent Leader order, both bound to this exact plan, machine/session, roles, receiver and case scope.',
                '- Matrix: 72 performance role sessions / 36 pairs plus 14 safety rows; first future canary is the 4-row width-1 Quiet pair plus Stop cleanup smoke.',
                '- Full campaign eligibility: blocked by the frozen `focus-loss` row requiring automated focus activation; no alternate route is authorized.'
            )
            Set-Content -LiteralPath (Join-Path $evidenceRoot 'summary.md') -Value $summaryMarkdown -Encoding UTF8
            Write-Output ('PLAN_ONLY profile=' + $QualificationProfile + ' status=PLANNED_NOT_OBSERVED native_attempts=0')
            Write-Output ('PLAN_ARTIFACT ' + $planPath + ' sha256=' + $planSha256)
            Write-Output ('PREFLIGHT_RESULTS ' + $resultsPath + ' cases=' + $preflightResults.Count + ' status=PASS')
            Write-Output ('AUTHORED_STREAM_PARITY contract=' + $parity.contract + ' evidence_sha256=' + $parity.sha256 + ' widths=1,5,15 status=PASS')
            Write-Output 'receiver_started=false harness_started=false sendinput_calls=0 execution=LOCKED'
            return
        }
        Write-Output ('PLAN_ONLY profile=' + $QualificationProfile + ' native_attempts=0 target_capture=NOT_RUN')
        Write-Output ('BASELINE sha=' + $control.source_revision + ' tree=' + $control.source_tree_sha + ' binary_sha256=' + $control.binary_sha256)
        Write-Output ('CANDIDATE sha=' + $candidate.source_revision + ' tree=' + $candidate.source_tree_sha + ' binary_sha256=' + $candidate.binary_sha256)
        Write-Output ('TOOLCHAIN rust=' + $candidate.rustc_version + ' cargo=' + $candidate.cargo_version + ' target=' + $candidate.target + ' profile=' + $candidate.cargo_profile + ' features=' + (@($candidate.cargo_features) -join ',' ) + ' cargo_lock_sha256=' + $candidate.cargo_lock_sha256)
        Write-Output ('TARGET_IDENTITY class=' + $playbackCoreProfile.TargetIdentity.target_class + ' name="' + $playbackCoreProfile.TargetIdentity.target_name + '" game_target=false capture_status=NOT_RUN requirement="owner-approved exact project-owned ReceiveOnly HWND, PID, process start FILETIME, and event-log ID at run time"')
        Write-Output ('PAIRING loads=' + ($playbackCoreProfile.LoadCells -join ',') + ' workloads=' + ($playbackCoreProfile.PerformanceWorkloads -join ',') + ' pairs=' + $playbackCoreProfile.PairCount + ' order=' + $playbackCoreProfile.PairOrder + ' sample_seconds=' + $playbackCoreProfile.SampleSeconds)
        if ($playbackCoreProfile.AuthoredPrefixParityContract) {
            Write-Output ('AUTHORED_STREAM_PARITY contract=' + $playbackCoreProfile.AuthoredPrefixParityContract + ' measured_window_seconds=' + $playbackCoreProfile.SampleSeconds + ' tail_padding=reported_outside_window')
        }
        foreach ($load in $playbackCoreProfile.LoadCells) {
            foreach ($workload in $playbackCoreProfile.PerformanceWorkloads) {
                Write-Output ('PAIR_CELL load=' + $load + ' workload=' + $workload + ' pair_orders=' + (@(1..$playbackCoreProfile.PairCount | ForEach-Object { if ($_ % 2 -eq 1) { 'AB' } else { 'BA' } }) -join ','))
            }
        }
        Write-Output ('STATISTICS=' + ($playbackCoreProfile.Statistics -join ','))
        Write-Output ('METRICS=' + ($playbackCoreProfile.Metrics -join ','))
        Write-Output ('SAFETY_SCENARIOS_PREPARED=' + ($playbackCoreProfile.SafetyScenarios -join ',') + ' status=NOT_RUN')
        Write-Output 'ReceiveOnly and gameplay were not run.'
        return
    }

    [string[]]$scenarios = @(
        'canonical-single', 'canonical-max-chord', 'near-minimum-retrigger', 'short-up-gap-stress',
        'mixed-up-down', 'ambiguous-packet', 'preflight-user-held', 'modifier-held-final-boundary',
        'modifier-held-after-owned', 'focus-loss', 'target-hwnd-change', 'owner-mismatch',
        'owner-query-failure', 'owner-process-termination', 'pause-resume',
        'suspend-resume', 'stop-cleanup', 'skip-cleanup', 'supervisor-lease-expiry',
        'lease-age-watchdog-delayed', 'noncanonical-profile'
    )
    if ($isSessionRedesignProfile) { $scenarios = [string[]]@($sessionRedesignProfile.SafetyScenarios) }
    if ($isPlaybackCoreLifecycle) { $scenarios = [string[]]@($playbackCoreProfile.SafetyScenarios) }
    [string[]]$performanceWorkloads = @()
    if ($Stage -eq 'Compare') {
        $performanceWorkloads = [string[]]@('dense-alternating', 'mixed-up-down', 'canonical-max-chord')
    } elseif ($isSessionRedesignProfile) {
        $performanceWorkloads = [string[]]@($sessionRedesignProfile.PerformanceCase.Workload)
    } elseif ($isPlaybackCoreLifecycle) {
        $performanceWorkloads = [string[]]@($playbackCoreProfile.PerformanceWorkloads)
    } else {
        $performanceWorkloads = [string[]]@('dense-alternating', 'mixed-up-down', 'canonical-max-chord', 'near-minimum-retrigger', 'long-idle')
    }

    if ($isSessionRedesignProfile) {
        $sessionRedesignFinalControlPath = Invoke-DispatchSessionRedesignM3FinalControlPath `
            -Profile $sessionRedesignProfile -Pairs $Pairs -TimingMarginUs $TimingMarginUs `
            -SampleSeconds $SampleSeconds -OnPlan {
                param($plan)
                $plannedWorkload = $plan.PerformanceWorkloads -join ','
                Write-Output ('PLAN profile=' + $QualificationProfile + ' workload=' + $plannedWorkload + ' candidate-role=Candidate case-margin-us=' + $TimingMarginUs + ' performance-margin-us=' + $candidate.performance_timing_margin_us + ' safety-margin-us=' + $candidate.safety_timing_margin_us + ' sessions=' + $plan.CandidateSessionCount)
                Write-Output ('PLAN control-role=Baseline case-margin-us=' + $TimingMarginUs + ' performance-margin-us=' + $control.performance_timing_margin_us + ' safety-margin-us=' + $control.safety_timing_margin_us + ' sessions=' + $plan.ControlSessionCount)
            } -InvokeCase {
                param($plannedCase)
                $caseManifest = if ($plannedCase.role -eq 'control') { $control } else { $candidate }
                Invoke-NativeCase -Scenario $plannedCase.scenario -Workload $plannedCase.workload `
                    -Role $plannedCase.role -HarnessManifest $caseManifest -Load $plannedCase.load `
                    -CellId $plannedCase.cell_id -PairId $plannedCase.pair_id -Order $plannedCase.pair_order `
                    -Margin $plannedCase.margin -Fps $plannedCase.fps -Sample $plannedCase.sample `
                    -Historical $plannedCase.historical
            }
        $sessionRedesignFinalPlan = $sessionRedesignFinalControlPath.Plan
        $sessionRedesignExecution = $sessionRedesignFinalControlPath.Execution
        [string[]]$scenarios = $sessionRedesignFinalPlan.SafetyScenarios
        [string[]]$performanceWorkloads = $sessionRedesignFinalPlan.PerformanceWorkloads
        $plannedSessionCount = [int]$sessionRedesignFinalPlan.PlannedSessionCount
        $plannedControlSessionCount = [int]$sessionRedesignFinalPlan.ControlSessionCount
        $plannedCandidateSessionCount = [int]$sessionRedesignFinalPlan.CandidateSessionCount
        if ($sessionRedesignExecution.StoppedAtFirstNonPass) { $script:stoppedAtFirstNativeFailure = $true }
    } elseif ($isNativeInputLifecycleV1) {
        $plannedSessionCount = @($nativeExecutionCases).Count
        $plannedControlSessionCount = @($nativeExecutionCases | Where-Object role -ceq 'Baseline').Count
        $plannedCandidateSessionCount = @($nativeExecutionCases | Where-Object role -ceq 'Candidate').Count
        $performanceRows = @($nativeExecutionCases | Where-Object case_kind -eq 'performance')
        $safetyRowsPlanned = @($nativeExecutionCases | Where-Object case_kind -eq 'safety')
        Write-Output ('PLAN profile=' + $QualificationProfile + ' stage=' + $Stage + ' approved_rows=' + $plannedSessionCount +
            ' baseline_rows=' + $plannedControlSessionCount + ' candidate_rows=' + $plannedCandidateSessionCount +
            ' performance_rows=' + $performanceRows.Count + ' safety_rows=' + $safetyRowsPlanned.Count +
            ' admission_cap_seconds=' + $nativeExecutionCapSeconds + ' stop_on_first_failure=true automatic_retry=false')
    } elseif ($isPlaybackCoreLifecycle) {
        $plannedControlSessionCount = $performanceWorkloads.Length * $playbackCoreProfile.LoadCells.Length * $Pairs
        $plannedCandidateSessionCount = $plannedControlSessionCount + $scenarios.Length
        $plannedSessionCount = $plannedCandidateSessionCount + $plannedControlSessionCount
        Write-Output ('PLAN profile=' + $QualificationProfile + ' workload=' + ($performanceWorkloads -join ',') + ' candidate-role=Candidate case-margin-us=' + $TimingMarginUs + ' pairs=' + $Pairs + ' order=' + $playbackCoreProfile.PairOrder + ' loads=' + ($playbackCoreProfile.LoadCells -join ',') + ' candidate-safety=' + ($scenarios -join ',') + ' sessions=' + $plannedSessionCount)
        Write-Output ('PLAN control-role=Baseline paired performance sessions=' + $plannedControlSessionCount)
    } else {
        $plannedSessionCount = switch ($Stage) {
            'Canary' { 1 }
            'Smoke' { $scenarios.Length }
            'Compare' { $performanceWorkloads.Length * 2 * 6 * 2 }
            'Final' { ($performanceWorkloads.Length * 2 * 6 * 2) + ($scenarios.Length * 2) + 2 }
        }
        $plannedControlSessionCount = if ($Stage -in @('Compare', 'Final')) { $performanceWorkloads.Length * 2 * 6 } else { 0 }
        $plannedCandidateSessionCount = $plannedSessionCount - $plannedControlSessionCount
        $plannedWorkload = if ($Stage -eq 'Canary') { 'canonical-single' } elseif ($Stage -eq 'Smoke') { 'safety-smoke' } else { $performanceWorkloads -join ',' }
        Write-Output ('PLAN profile=' + $QualificationProfile + ' workload=' + $plannedWorkload + ' candidate-role=Candidate case-margin-us=' + $TimingMarginUs + ' performance-margin-us=' + $candidate.performance_timing_margin_us + ' safety-margin-us=' + $candidate.safety_timing_margin_us + ' sessions=' + $plannedCandidateSessionCount)
        if ($Stage -in @('Compare', 'Final')) {
            Write-Output ('PLAN control-role=Baseline case-margin-us=' + $TimingMarginUs + ' performance-margin-us=' + $control.performance_timing_margin_us + ' safety-margin-us=' + $control.safety_timing_margin_us + ' sessions=' + $plannedControlSessionCount)
        }
    }

    if ($isNativeInputLifecycleV1) {
        $campaignResult = Invoke-NativeInputLifecycleV1Campaign -Cases $nativeExecutionCases `
            -AdmissionCapSeconds $nativeExecutionCapSeconds -InvokeCase {
                param($plannedCase)
                $isBaseline = [string]$plannedCase.role -ceq 'Baseline'
                $roleManifest = if ($isBaseline) { $control } else { $candidate }
                $runRole = if ($isBaseline) { 'control' } else { 'candidate' }
                Invoke-NativeCase -Scenario ([string]$plannedCase.scenario) -Workload ([string]$plannedCase.workload) `
                    -Role $runRole -HarnessManifest $roleManifest -Load ([string]$plannedCase.load) `
                    -CellId ([string]$plannedCase.cell_id) -PairId ([string]$plannedCase.pair_id) `
                    -Order ([string]$plannedCase.pair_order) -Margin ([int]$plannedCase.timing_margin_us) `
                    -Fps ([int]$plannedCase.game_fps) -Sample ([int]$plannedCase.sample_seconds) `
                    -Historical $false -NativeCase $plannedCase
            }
        if ($campaignResult.stopped_at_first_native_failure) { $script:stoppedAtFirstNativeFailure = $true }
        if ($campaignResult.admission_cap_reached) {
            $nativeCampaignAdmissionCapReached = $true
            $script:exitCode = [Math]::Max($script:exitCode, 1)
            $failureRows.Add([pscustomobject]@{
                case_id = $null; scenario = 'campaign-admission-cap'; workload = 'native-campaign-admission'
                role = 'campaign'; cell_id = 'campaign'; pair_id = $null; exit_code = 1
                status = 'ADMISSION_CAP_REACHED'; reason = 'The bounded cap stopped admission between completed rows; no active row was interrupted.'
                evidence_directory = $evidenceRoot
            })
        }
        $nativeCampaignAdmissionElapsedSeconds = $campaignResult.elapsed_seconds
    } elseif ($isPlaybackCoreLifecycle) {
        Invoke-PairedWorkloads $performanceWorkloads
        if ($script:exitCode -eq 0) {
            $finalSafetyCases = @($scenarios | ForEach-Object {
                [pscustomobject]@{ scenario = $_; workload = 'safety-smoke'; cell_id = 'pcl-safety-quiet'; load = 'Quiet'; margin = $TimingMarginUs; fps = 60 }
            })
            $sequenceResult = Invoke-NativeCaseFailStopSequence -Cases $finalSafetyCases -InvokeCase {
                param($case)
                Invoke-NativeCase -Scenario $case.scenario -Workload $case.workload -Role 'candidate' -HarnessManifest $candidate -Load $case.load -CellId $case.cell_id -PairId '' -Order '' -Margin $case.margin -Fps $case.fps -Sample 0 -Historical $false
            }
            if ($sequenceResult.stopped_at_first_native_failure) { $script:stoppedAtFirstNativeFailure = $true }
        }
    } elseif (-not $isSessionRedesignProfile) {
        if ($Stage -eq 'Canary') {
            $canaryWorkload = if ($isDispatchCleanupM3) { 'canonical-single' } else { 'frame-snapshot-canary-v1' }
            $canaryCell = if ($isDispatchCleanupM3) { 'dispatch-cleanup-m3-canary-quiet' } else { 'frame-snapshot-canary' }
            [void](Invoke-NativeCase -Scenario 'canonical-single' -Workload $canaryWorkload -Role 'candidate' -HarnessManifest $candidate -Load 'Quiet' -CellId $canaryCell -PairId '' -Order '' -Margin $TimingMarginUs -Fps 60 -Sample 0 -Historical $false)
        } elseif ($Stage -eq 'Smoke') {
            $sequenceResult = Invoke-NativeCaseFailStopSequence -Cases $scenarios -InvokeCase {
                param($scenario)
                Invoke-NativeCase -Scenario $scenario -Workload 'safety-smoke' -Role 'candidate' -HarnessManifest $candidate -Load 'Quiet' -CellId 'safety-smoke' -PairId '' -Order '' -Margin $TimingMarginUs -Fps 60 -Sample 0 -Historical $false
            }
            if ($sequenceResult.stopped_at_first_native_failure) { $script:stoppedAtFirstNativeFailure = $true }
        } elseif ($Stage -eq 'Compare') {
            Invoke-PairedWorkloads $performanceWorkloads
        } else {
            Invoke-PairedWorkloads $performanceWorkloads
            if ($script:exitCode -eq 0) {
                $finalSafetyCases = @(
                    foreach ($load in @('Quiet', 'Contention')) {
                        foreach ($scenario in $scenarios) {
                            [pscustomobject]@{ scenario = $scenario; workload = 'safety-smoke'; cell_id = 'final-safety-' + $load.ToLowerInvariant(); load = $load; margin = if ($QualificationProfile -in @('FrameSnapshot', 'DispatchCleanupM3')) { $candidate.safety_timing_margin_us } else { $TimingMarginUs }; fps = 60 }
                        }
                    }
                    [pscustomobject]@{ scenario = 'timing-margin-sweep'; workload = 'boundary-60fps-margin-0'; cell_id = 'boundary-safety'; load = 'Quiet'; margin = 0; fps = 60 }
                    [pscustomobject]@{ scenario = 'timing-margin-sweep'; workload = 'boundary-120fps-margin-500'; cell_id = 'boundary-safety'; load = 'Quiet'; margin = 500; fps = 120 }
                )
                $sequenceResult = Invoke-NativeCaseFailStopSequence -Cases $finalSafetyCases -InvokeCase {
                    param($case)
                    Invoke-NativeCase -Scenario $case.scenario -Workload $case.workload -Role 'candidate' -HarnessManifest $candidate -Load $case.load -CellId $case.cell_id -PairId '' -Order '' -Margin $case.margin -Fps $case.fps -Sample 0 -Historical $false
                }
                if ($sequenceResult.stopped_at_first_native_failure) { $script:stoppedAtFirstNativeFailure = $true }
            }
        }
    }

    if ($usesSessionQualificationContracts -or $isPlaybackCoreLifecycle) {
        foreach ($row in $runRows) { $row.attempted_session_count = $runRows.Count }
    }
    $source = Get-CurrentSourceIdentity
    $os = Get-CimInstance Win32_OperatingSystem
    $cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
    $lifecycleMeasurementReport = $null
    if ($isPlaybackCoreLifecycle -and -not $isNativeInputLifecycleV1) {
        $runnerMachineName = [Environment]::MachineName
        $runnerOsBootTimeUtc = $os.LastBootUpTime.ToUniversalTime().ToString('O')
        $lifecycleMeasurementReport = New-PlaybackCoreLifecycleMeasurementReport `
            -RunRows $runRows.ToArray() `
            -CandidateRevision $candidate.source_revision `
            -CandidateTree $candidate.source_tree_sha `
            -CandidateManifestSha256 $candidate.manifest_sha256 `
            -CandidateBinarySha256 $candidate.binary_sha256 `
            -ControlManifestSha256 $(if ($control) { $control.manifest_sha256 } else { $null }) `
            -ControlBinarySha256 $(if ($control) { $control.binary_sha256 } else { $null }) `
            -RunnerMachineName $runnerMachineName `
            -RunnerOsBootTimeUtc $runnerOsBootTimeUtc `
            -ProfileVersion $playbackCoreProfile.Version
        if ($lifecycleMeasurementReport.status -ne 'COMPLETE') {
            $reason = @($lifecycleMeasurementReport.incompleteness) -join '; '
            $failureRows.Add([pscustomobject]@{ scenario = 'playback-core-lifecycle-measurements'; workload = 'lifecycle-measurement-collector'; role = 'candidate'; cell_id = 'lifecycle-metrics'; pair_id = $null; exit_code = 1; status = 'INCOMPLETE'; reason = $reason; evidence_directory = $evidenceRoot })
            $script:exitCode = [Math]::Max($script:exitCode, 1)
        }
        $lifecycleMeasurementReport | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $evidenceRoot 'lifecycle-metrics.json') -Encoding UTF8
    }
    $pairedMetrics = Get-PairedMetrics
    $nativeInputPairedDiagnostics = if ($isNativeInputLifecycleV1) { Get-NativeInputLifecycleV1PairedDiagnostics } else { $null }
    $nativeInputPairedDiagnosticsPath = if ($isNativeInputLifecycleV1) { Join-Path $evidenceRoot 'native-input-lifecycle-v1-paired-diagnostics.json' } else { $null }
    if ($isNativeInputLifecycleV1) {
        $nativeInputPairedDiagnostics | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $nativeInputPairedDiagnosticsPath -Encoding UTF8
    }
    $reportProjection = New-QualificationReportProjection `
        -Profile $QualificationProfile `
        -Candidate $candidate `
        -Control $control `
        -Stage $Stage `
        -Pairs $Pairs `
        -SampleSeconds $SampleSeconds `
        -TimingMarginUs $TimingMarginUs `
        -SafetyScenarios $scenarios `
        -PerformanceWorkloads $performanceWorkloads
    if (($usesSessionQualificationContracts -or $isNativeInputLifecycleV1) -and
        $reportProjection.StageSummary.planned_session_count -ne $plannedSessionCount) {
        throw ($QualificationProfile + ' report projection session count differs from the executable stage plan')
    }
    $comparisonDescription = if ($Stage -eq 'Compare') {
        Get-ComparisonDescription -Profile $QualificationProfile -Control $control -Candidate $candidate
    } else { $null }
    $controlLabel = $reportProjection.ControlLabel
    $candidateLabel = $reportProjection.CandidateLabel
    $passed = @($runRows | Where-Object status -eq 'PASS').Count
    $safetyRows = @($runRows | Where-Object {
        $_.workload -like '*safety*' -or $_.cell_id -eq 'boundary-safety' -or
        ($isDispatchCleanupM3 -and $Stage -eq 'Canary' -and $_.workload -eq 'canonical-single') -or
        ($isSessionRedesignProfile -and $_.workload -in @('canonical-single', 'safety-smoke', 'near-minimum-retrigger'))
    })
    $hardSafety = [ordered]@{
        invalid_or_duplicate_down = '0 expected by PASS verdict; event-window reconciliation and production forensics are recorded per run'
        unexplained_missing_chord = '0 expected by PASS verdict; chord_split_events, missed boundaries, SendInput counters, and event-window counts are recorded per run'
        production_hold_floor_violation_count = [long](@($safetyRows | ForEach-Object { [long]($_.production_hold_floor_violation_count ?? 0) } | Measure-Object -Sum).Sum)
        production_forensics_anomaly_count = [long](@($safetyRows | ForEach-Object { [long]($_.production_forensics_anomaly_count ?? 0) } | Measure-Object -Sum).Sum)
        residual_release_obligations = @($safetyRows | Where-Object { $null -ne $_.final_release_obligation_mask -and [long]$_.final_release_obligation_mask -ne 0 }).Count
        rt_allocation = 'covered by focused rt_dispatch_no_alloc test; not instrumented by the native ReceiveOnly runner'
    }
    $sessionPlan = [ordered]@{
        stage = $Stage
        workload_version = $candidate.workload_version
        planned_session_count = $plannedSessionCount
        attempted_session_count = $runRows.Count
        candidate_session_count = $plannedCandidateSessionCount
        control_session_count = $plannedControlSessionCount
        performance_margin_us = $candidate.performance_timing_margin_us
        safety_margin_us = $candidate.safety_timing_margin_us
        candidate_role = 'Candidate'
        control_role = if ($control) { 'Baseline' } else { $null }
        session_seed = $null
        seed_mode = 'none; deterministic workload definitions do not accept a PRNG seed'
        configured_H_us = if ($usesSessionQualificationContracts -or $isNativeInputLifecycleV1) { $reportProjection.StageSummary.configured_H_us } elseif ($Stage -in @('Canary', 'Smoke')) { [long][Math]::Ceiling(1000000.0 / 60) * 2 + $TimingMarginUs } elseif ($Stage -eq 'Compare') { [long][Math]::Ceiling(1000000.0 / 60) * 2 } else { $null }
    }
    if ($usesSessionQualificationContracts -or $isNativeInputLifecycleV1) {
        $sessionPlan['qualification_profile'] = $QualificationProfile
        $sessionPlan['stage_kind'] = $reportProjection.StageSummary.stage_kind
        $sessionPlan['configured_H_mode'] = $reportProjection.StageSummary.configured_H_mode
        $sessionPlan['configured_H_summary'] = $reportProjection.StageSummary.configured_H_summary
        $sessionPlan['game_fps'] = $reportProjection.StageSummary.game_fps
        $sessionPlan['game_fps_summary'] = $reportProjection.StageSummary.game_fps_summary
        $sessionPlan['timing_margin_us'] = $reportProjection.StageSummary.timing_margin_us
        $sessionPlan['timing_margin_summary'] = $reportProjection.StageSummary.timing_margin_summary
        $sessionPlan['role_scope'] = $reportProjection.StageSummary.role_scope
        $sessionPlan['workload_summary'] = $reportProjection.StageSummary.workload_summary
        $sessionPlan['workloads'] = $reportProjection.StageSummary.workloads
        $sessionPlan['scenarios'] = $reportProjection.StageSummary.scenarios
        $sessionPlan['load_cells'] = $reportProjection.StageSummary.load_cells
        $sessionPlan['pairs'] = $reportProjection.StageSummary.pairs
        $sessionPlan['pair_order'] = $reportProjection.StageSummary.pair_order
        $sessionPlan['timed_performance_sample_seconds'] = $reportProjection.StageSummary.timed_performance_sample_seconds
        $sessionPlan['timed_performance_samples'] = $reportProjection.StageSummary.timed_performance_samples
        $sessionPlan['sample_scope'] = $reportProjection.StageSummary.sample_scope
    }
    $summary = [ordered]@{
        schema_version = $qualificationReportSchemaVersion
        run_id = $runId
        stage = $Stage
        comparison = $comparisonDescription
        qualification_profile = $QualificationProfile
        receiveonly_observer = [ordered]@{ mode = if ($qualifiedProfile) { 'SchedulerQueuedV3Compat3' } else { 'LegacyInline' }; version = if ($qualifiedProfile) { 'scheduler-receiveonly-queue-v3-compat3' } else { $null } }
        source = $source
        runner_identity = if ($usesSessionQualificationContracts) { [ordered]@{
            source_revision = $runnerIdentity.revision
            source_tree_sha = $runnerIdentity.tree
            source_branch = $runnerIdentity.branch
            source_root = $runnerIdentity.root
            source_tree_clean = $runnerIdentity.clean
            candidate_lineage_branch = $runnerIdentity.candidate_lineage_branch
            candidate_lineage_tip_revision = $runnerIdentity.candidate_lineage_tip_revision
            candidate_lineage_verified = $runnerIdentity.candidate_lineage_verified
            runner_script_provenance = @($candidate.runner_script_provenance)
        } } elseif ($isPlaybackCoreLifecycle) { [ordered]@{
            source_revision = $runnerIdentity.revision
            source_tree_sha = $runnerIdentity.tree
            source_branch = $runnerIdentity.branch
            source_root = $runnerIdentity.root
            source_tree_clean = $runnerIdentity.clean
            candidate_lineage_branch = $runnerIdentity.candidate_lineage_branch
            candidate_lineage_tip_revision = $runnerIdentity.candidate_lineage_tip_revision
            candidate_lineage_verified = $runnerIdentity.candidate_lineage_verified
            runner_script_provenance = @($candidate.runner_script_provenance)
        } } else { $null }
        session_plan = $sessionPlan
        candidate = [ordered]@{ label = $candidateLabel; manifest_path = $candidate.manifest_path; manifest_sha256 = $candidate.manifest_sha256; qualification_profile = $reportProjection.CandidateQualificationProfile; source_role = Get-OptionalProperty $candidate 'source_role'; source_root = Get-OptionalProperty $candidate 'source_root'; source_revision = $candidate.source_revision; source_tree_sha = $candidate.source_tree_sha; base_source_revision = Get-OptionalProperty $candidate 'base_source_revision'; base_source_tree_sha = Get-OptionalProperty $candidate 'base_source_tree_sha'; binary_path = $candidate.resolved_binary_path; profile = $candidate.cargo_profile; features = @($candidate.cargo_features); cargo_lock_sha256 = Get-OptionalProperty $candidate 'cargo_lock_sha256'; target = $candidate.target; binary_sha256 = $candidate.binary_sha256; performance_timing_margin_us = $reportProjection.CandidateMargins.performance_timing_margin_us; safety_timing_margin_us = $reportProjection.CandidateMargins.safety_timing_margin_us }
        control = if ($control) { [ordered]@{ control_label = $controlLabel; manifest_path = $control.manifest_path; control_kind = Get-OptionalProperty $control 'control_kind'; manifest_sha256 = $control.manifest_sha256; qualification_profile = $reportProjection.ControlQualificationProfile; source_role = Get-OptionalProperty $control 'source_role'; source_root = Get-OptionalProperty $control 'source_root'; source_revision = $control.source_revision; source_tree_sha = $control.source_tree_sha; base_source_revision = Get-OptionalProperty $control 'base_source_revision'; base_source_tree_sha = Get-OptionalProperty $control 'base_source_tree_sha'; binary_path = $control.resolved_binary_path; profile = $control.cargo_profile; features = @($control.cargo_features); cargo_lock_sha256 = Get-OptionalProperty $control 'cargo_lock_sha256'; target = $control.target; binary_sha256 = $control.binary_sha256; performance_timing_margin_us = $reportProjection.ControlMargins.performance_timing_margin_us; safety_timing_margin_us = $reportProjection.ControlMargins.safety_timing_margin_us } } else { $null }
        parameters = $reportProjection.SummaryParameters
        environment = [ordered]@{ rustc_version = $rustcVersion.Trim(); windows_caption = $os.Caption; windows_version = $os.Version; windows_build = $os.BuildNumber; processor_name = $cpu.Name; processor_cores = $cpu.NumberOfCores; processor_logical_processors = $cpu.NumberOfLogicalProcessors; power_scheme = (& powercfg /getactivescheme | Out-String).Trim() }
        run_count = $runRows.Count
        passed_count = $passed
        failed_count = $failureRows.Count
        stopped_at_first_native_failure = $stoppedAtFirstNativeFailure
        hard_safety_review = $hardSafety
        performance_pairs = $pairedMetrics.paired_sessions
        performance_cells = $pairedMetrics.cell_summary
        native_input_lifecycle_v1_paired_diagnostics = $nativeInputPairedDiagnostics
        native_input_lifecycle_v1_paired_diagnostics_path = if ($nativeInputPairedDiagnosticsPath) { [System.IO.Path]::GetFileName($nativeInputPairedDiagnosticsPath) } else { $null }
        native_campaign_admission = if ($isNativeInputLifecycleV1) { [ordered]@{
            cap_seconds = $nativeExecutionCapSeconds
            cap_reached_between_rows = $nativeCampaignAdmissionCapReached
            elapsed_seconds = $nativeCampaignAdmissionElapsedSeconds
            stop_on_first_failure = $true
            automatic_retry = $false
            active_row_interrupted = $false
            execution_rows_approved = @($nativeExecutionCases | ForEach-Object { [string]$_.case_id })
            attempted_rows = @($runRows | ForEach-Object { [string]$_.case_id })
        } } else { $null }
        playback_core_lifecycle_measurements = $lifecycleMeasurementReport
        measurement_definitions = [ordered]@{
            floor_displacement = 'physical eligibility/floor QPC minus authored target'
            residual_lateness = 'sender pre-call QPC minus physical eligibility/floor QPC'
            waiter_to_pre_call = 'sender pre-call QPC minus waiter-return QPC'
            sender_envelope = 'SendInput completion QPC minus sender pre-call QPC, per syscall'
            timer_arm_target = 'only records with derived_from_timer_arm provenance are compared; target is QPC arm sample plus the relative microsecond timeout passed to SetWaitableTimer'
            timer_arm_to_return = 'timer return QPC minus matching arm QPC; timer wake residual is return QPC minus requested timer target QPC'
            realized_hold_and_transition_timing = 'per-key successful Down completion to authored Up pre-call (H); musical Up completion to next Down pre-call is measured without a fixed floor; Resume requires verified cleanup and control-plane admission without an elapsed-time floor'
            per_key_authored_up = 'Up sidecar records are retained and counted, but this summary does not consume their per-slot authored offsets or floors; per-key authored Up p95/p99 are unsupported'
            packet_aggregates = 'p95/p99 for authored lateness, floor displacement, residual, waiter handoff, and sender envelope are packet trace record or per-syscall aggregates'
            hot_cold = 'authored Down-chord schedule gap; hot < 20000 us, cold >= 20000 us'
            paired_screen = if ($usesSessionQualificationContracts -and $Stage -in @('Canary', 'Smoke')) { 'not applicable; candidate-only safety stage has no paired timed performance samples' } else { 'candidate worse than max(5 us, 10% control) at p95 or max(20 us, 10% control) at p99 in at least 4 of 6 pairs prompts leader review' }
        }
        remote_evidence = [ordered]@{ summary_and_manifest = 'PR report'; raw_bundle = 'PENDING user attachment; no existing workflow uploader used' }
        failures = $failureRows.ToArray()
        sessions = $runRows.ToArray()
        disposition = if ($stoppedAtFirstNativeFailure) { 'STOPPED_AT_FIRST_NATIVE_FAILURE' } elseif ($exitCode -eq 0) { 'collected; leader review required for performance gates' } else { 'one or more cases failed; leader review required' }
    }
    $summary | ConvertTo-Json -Depth 14 | Set-Content -LiteralPath (Join-Path $evidenceRoot 'summary.json') -Encoding UTF8
    $sessionCsvProperties = @(
        'run_id',
        'stage',
        'cell_id',
        'pair_id',
        'pair_order',
        'role',
        'source_revision',
        'source_tree_sha',
        'runner_source_revision',
        'runner_source_tree_sha',
        'runner_source_branch',
        'candidate_lineage_tip_revision',
        'control_kind',
        'control_label',
        'base_source_revision',
        'base_source_tree_sha',
        'base_source_archive_sha256',
        'base_source_file_sha256',
        'overlay_sha256',
        'derived_source_file_sha256',
        'source_changes_sha256',
        'derived_source_inventory_sha256',
        'harness_sha256',
        'profile',
        'features',
        'cargo_lock_sha256',
        'observer_mode',
        'receiveonly_observer_mode',
        'receiveonly_observer_version',
        'guard_mode',
        'workload',
        'workload_version',
        'session_seed',
        'seed_mode',
        'configured_H_us',
        'scenario',
        'load',
        'game_fps',
        'timing_margin_us',
        'sample_seconds',
        'started_utc',
        'ended_utc',
        'case_exit_code',
        'status',
        'reason',
        'evidence_directory',
        'expected_sink_event_count',
        'observed_sink_event_count',
        'sink_window_match',
        'active_count',
        'possibly_active_count',
        'final_release_obligation_mask',
        'production_hold_floor_violation_count',
        'production_forensics_anomaly_count',
        'production_structural_anomaly_count',
        'production_same_key_overlap_forensics_count',
        'production_anchor_overwrite_count',
        'production_unmatched_up_count',
        'missed_down_boundaries',
        'missed_down_keys',
        'missed_physical_window_boundaries',
        'keys_dropped',
        'chord_split_events',
        'sendinput_partial_events',
        'sendinput_zero_progress_failures',
        'generation_total',
        'generation_activated',
        'generation_released',
        'generation_cancelled',
        'generation_scheduled',
        'expected_down_key_count',
        'expected_up_key_count',
        'precision_packet_attempts',
        'authored_lateness_samples',
        'residual_lateness_samples',
        'sendinput_envelope_samples',
        'qpc_read_count_available',
        'qpc_read_count',
        'native_timing_telemetry_available',
        'native_timing_telemetry_unavailable_reason',
        'telemetry_trace_records',
        'observed_down_chords',
        'attempted_down_send_calls',
        'completed_down_chords',
        'failed_down_chords',
        'actual_sendinput_calls',
        'telemetry_generation_mismatch',
        'telemetry_negative_order',
        'telemetry_dropped',
        'observer_queue_dropped',
        'worker_cpu_time_us',
        'process_cpu_time_us',
        'spin_time_us',
        'spin_time_available',
        'spin_time_complete',
        'spin_duty_cycle_ppm',
        'spin_expected_samples',
        'spin_dropped_samples',
        'spin_missing_samples',
        'timing_metrics_json'
    )
    if ($usesSessionQualificationContracts) {
        $sessionCsvProperties = @('run_id', 'stage', 'qualification_profile', 'planned_session_count', 'attempted_session_count') + @($sessionCsvProperties | Select-Object -Skip 2)
    }
    $runRows | Select-Object -Property $sessionCsvProperties | Export-Csv -LiteralPath (Join-Path $evidenceRoot 'sessions.csv') -NoTypeInformation -Encoding UTF8
    $pairedMetrics.paired_sessions | Export-Csv -LiteralPath (Join-Path $evidenceRoot 'paired-sessions.csv') -NoTypeInformation -Encoding UTF8
    $pairedMetrics.cell_summary | Export-Csv -LiteralPath (Join-Path $evidenceRoot 'paired-cells.csv') -NoTypeInformation -Encoding UTF8
    $commandRows | Set-Content -LiteralPath (Join-Path $evidenceRoot 'commands.txt') -Encoding UTF8
    $safetyMarkdown = @($safetyRows | ForEach-Object { '| ' + $_.scenario + ' | ' + $_.status + ' | ' + $_.case_exit_code + ' | ' + $_.reason.Replace('|', '\|') + ' |' })
    $performanceMarkdown = @($pairedMetrics.cell_summary | ForEach-Object {
        '| ' + $_.cell_id + ' | ' + $_.metric + ' | ' + $_.available_pairs + '/' + $_.attempted_pairs + ' | ' + $_.favorable_p95_pairs + '/' + $_.unfavorable_p95_pairs + ' | ' + $_.favorable_p99_pairs + '/' + $_.unfavorable_p99_pairs + ' | ' + $_.p95_regression_pairs + '/' + $_.p99_regression_pairs + ' | ' + $_.leader_review_prompt + ' |'
    })
    if ($usesSessionQualificationContracts) {
        $markdown = @(
            '# ' + $QualificationProfile + ' qualification ' + $Stage,
            ''
        ) + @($reportProjection.MarkdownStageLines) + @(
            '',
            '- Run: `' + $runId + '`',
            '- Source: `' + $head + '` tree `' + $tree + '` (clean)',
            ('- Candidate: ' + $reportProjection.MarkdownCandidatePrefix + '`' + $candidate.source_revision + '` / `' + $candidate.cargo_profile + '` / SHA-256 `' + $candidate.binary_sha256 + '`'),
            ('- Control: ' + $(if ($control) { $reportProjection.MarkdownControlLabel + '; `' + $control.source_revision + '` / `' + $control.cargo_profile + '` / SHA-256 `' + $control.binary_sha256 + '`' } else { $reportProjection.MarkdownControlLabel })),
            '- Sessions attempted: ' + $runRows.Count + '; PASS: ' + $passed + '; failed/inconclusive: ' + $failureRows.Count,
            '- Disposition: ' + $(if ($stoppedAtFirstNativeFailure) { 'STOPPED_AT_FIRST_NATIVE_FAILURE' } elseif ($exitCode -ne 0) { 'FAILED' } else { 'COMPLETED' }),
            '- Sink: identity-verified project-owned ReceiveOnly; no gameplay window is targeted.'
        )
        if ($Stage -in @('Compare', 'Final')) {
            $markdown += @(
                '- Percentiles use nearest-rank ceiling; unavailable evidence remains unavailable. No p99.9 is inferred.',
                '- Reported timing metrics require qualified sender QPC evidence; paired performance observations are separate from safety cases.',
                '- Tail screen: candidate p95 worse than max(5 us, 10% control) or p99 worse than max(20 us, 10% control) in >=4/6 pairs in a cell prompts Leader review; outliers are retained.',
                '- Native RT allocation is not instrumented in the sink runner; see focused no-allocation test result in the command record.'
            )
        }
        if ($safetyRows.Count -gt 0) {
            $markdown += @('', '## Safety cases', '', '| Scenario | Verdict | Exit | Reason |', '|---|---:|---:|---|') + $safetyMarkdown
        }
        if ($Stage -in @('Compare', 'Final')) {
            $markdown += @(
                '',
                '## Paired performance observations',
                '',
                '| Cell | Metric | Available pairs | p95 favorable/unfavorable | p99 favorable/unfavorable | p95/p99 threshold pairs | Leader review prompt |',
                '|---|---|---:|---:|---:|---:|---:|'
            ) + $performanceMarkdown
        }
        $markdown += @('', 'These evidence summaries do not make an automatic shipping or performance-gate decision.', '')
    } else {
    $markdown = @(
        '# Dispatch Core qualification ' + $Stage,
        '',
        $(if ($Stage -eq 'Compare') {
            '**Comparison: ' + $comparisonDescription + '.**'
        } else { $null }),
        '- Run: `' + $runId + '`',
        '- Source: `' + $head + '` tree `' + $tree + '` (clean)',
        ('- Candidate: ' + $reportProjection.MarkdownCandidatePrefix + '`' + $candidate.source_revision + '` / `' + $candidate.cargo_profile + '` / SHA-256 `' + $candidate.binary_sha256 + '`'),
        ('- Control: ' + $(if ($control) { $(if ($control.c1_timed_verified) { $reportProjection.MarkdownControlLabel + ' derived from frozen C0 A1; C0 not timed-qualified; ' } else { $reportProjection.MarkdownControlLabel + '; ' }) + '`' + $control.source_revision + '` / `' + $control.cargo_profile + '` / SHA-256 `' + $control.binary_sha256 + '`' } else { $reportProjection.MarkdownControlLabel })),
        '- Sessions: ' + $runRows.Count + '; PASS: ' + $passed + '; failed/inconclusive: ' + $failureRows.Count,
        '- Disposition: ' + $(if ($stoppedAtFirstNativeFailure) { 'STOPPED_AT_FIRST_NATIVE_FAILURE' } elseif ($exitCode -ne 0) { 'FAILED' } else { 'COMPLETED' }),
        '- Paired order: AB/BA alternating; six pairs per workload/load cell; 15 seconds per timed session.',
        '- Contention: two hidden PowerShell CPU workers at BelowNormal priority. Sink: identity-verified ReceiveOnly.',
        '- Percentiles use nearest-rank ceiling. No p99.9 is inferred.',
        '- Reported: per-chord authored lateness, hold-floor displacement, residual lateness, waiter-to-pre-call, per-syscall sender envelope, per-key hold timing and musical Up-to-next-Down gap, verified-cleanup and Resume boundary evidence, Down/Up/Mixed, chord width and authored hot/cold gap groups.',
        '- Timer target uses the arm QPC sample plus the relative timeout passed to the timer API; timer return is paired with the arm generation. Missing and negative-order samples remain counted.',
        '- Tail screen: candidate p95 worse than max(5 us, 10% control) or p99 worse than max(20 us, 10% control) in >=4/6 pairs in a cell prompts leader review; outliers are retained.',
        '- Native RT allocation is not instrumented in the sink runner; see focused no-allocation test result in the accompanying command record.',
        '',
        '## Safety cases',
        '',
        '| Scenario | Verdict | Exit | Reason |',
        '|---|---:|---:|---|'
    ) + $safetyMarkdown + @(
        '',
        '## Paired performance observations',
        '',
        '| Cell | Metric | Available pairs | p95 favorable/unfavorable | p99 favorable/unfavorable | p95/p99 threshold pairs | Leader review prompt |',
        '|---|---|---:|---:|---:|---:|---:|'
    ) + $performanceMarkdown + @(
        '',
        'These are evidence summaries, not an automatic performance-gate verdict. No design, gate, or rollout selection is made by this runner.',
        ''
    )
    }
    $markdown | Set-Content -LiteralPath (Join-Path $evidenceRoot 'summary.md') -Encoding UTF8
    $scriptHash = Get-Sha256 $PSCommandPath
    $caseRunnerHash = Get-Sha256 $caseRunner
    $builderHash = Get-Sha256 $manifestBuilder
    $validatorHash = Get-Sha256 $manifestValidator
    $reportProjectionHash = Get-Sha256 $reportProjectionModule
    $orchestrationModuleHash = Get-Sha256 $orchestrationModule
    Copy-Item -LiteralPath $PSCommandPath -Destination (Join-Path $evidenceRoot 'qualify_dispatch_core.ps1')
    Copy-Item -LiteralPath $caseRunner -Destination (Join-Path $evidenceRoot 'run_native_acceptance_case.ps1')
    Copy-Item -LiteralPath $manifestBuilder -Destination (Join-Path $evidenceRoot 'build_dispatch_core_harness.ps1')
    Copy-Item -LiteralPath $manifestValidator -Destination (Join-Path $evidenceRoot 'dispatch_harness_manifest.psm1')
    Copy-Item -LiteralPath $reportProjectionModule -Destination (Join-Path $evidenceRoot 'dispatch_qualification_report.psm1')
    Copy-Item -LiteralPath $orchestrationModule -Destination (Join-Path $evidenceRoot 'dispatch_qualification_orchestration.psm1')
    if ($isPlaybackCoreLifecycle) { Copy-Item -LiteralPath $playbackLifecycleCollectorModule -Destination (Join-Path $evidenceRoot 'playback_core_lifecycle_collector.psm1') }
    $summaryCommandTail = if ($isNativeInputLifecycleV1) {
        ' -PlanOnly -AuthoredStreamParityEvidencePath <authored-stream-parity.json>'
    } elseif ($isPlaybackCoreLifecycle) {
        ' -OwnerApprovedReceiveOnlyRun'
    } else { '' }
    $commandRows.Insert(0, 'pwsh -NoProfile -File scripts/qualify_dispatch_core.ps1 -QualificationProfile ' + $QualificationProfile + ' -Stage ' + $Stage + ' -CandidateManifest <candidate-manifest>' + $(if ($controlManifestPath) { ' -ControlManifest <control-manifest> -Pairs 6 -SampleSeconds 15 -TimingMarginUs ' + $TimingMarginUs } else { '' }) + ' -OutputRoot <evidence-root>' + $summaryCommandTail)
    $commandRows | Set-Content -LiteralPath (Join-Path $evidenceRoot 'commands.txt') -Encoding UTF8
    $metadata = [ordered]@{ runner_sha256 = $scriptHash; case_runner_sha256 = $caseRunnerHash; builder_sha256 = $builderHash; manifest_validator_sha256 = $validatorHash; report_projection_sha256 = $reportProjectionHash; orchestration_module_sha256 = $orchestrationModuleHash; lifecycle_collector_sha256 = if ($isPlaybackCoreLifecycle) { Get-Sha256 $playbackLifecycleCollectorModule } else { $null }; source_revision = $head; source_tree_sha = $tree; source_tree_clean = $true; candidate_manifest_sha256 = $candidate.manifest_sha256; control_manifest_sha256 = if ($control) { $control.manifest_sha256 } else { $null }; comparison = $comparisonDescription }
    $metadata | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $evidenceRoot 'provenance.json') -Encoding UTF8
    [ordered]@{
        schema_version = $qualificationReportSchemaVersion
        run_id = $runId
        stage = $Stage
        comparison = $comparisonDescription
        created_utc = [DateTimeOffset]::UtcNow.ToString('O')
        source_branch = $source.branch
        source_revision = $source.revision
        source_tree_sha = $source.tree
        source_tree_clean = $source.clean
        control_manifest = if ($control) { [ordered]@{ control_label = $controlLabel; path = $control.manifest_path; control_kind = Get-OptionalProperty $control 'control_kind'; sha256 = $control.manifest_sha256; qualification_profile = $reportProjection.ControlQualificationProfile; source_role = Get-OptionalProperty $control 'source_role'; source_revision = $control.source_revision; source_tree_sha = $control.source_tree_sha; base_source_revision = Get-OptionalProperty $control 'base_source_revision'; base_source_tree_sha = Get-OptionalProperty $control 'base_source_tree_sha'; binary_path = $control.resolved_binary_path; cargo_profile = $control.cargo_profile; cargo_features = @($control.cargo_features); target = $control.target; binary_sha256 = $control.binary_sha256; performance_timing_margin_us = $reportProjection.ControlMargins.performance_timing_margin_us; safety_timing_margin_us = $reportProjection.ControlMargins.safety_timing_margin_us } } else { $null }
        candidate_manifest = [ordered]@{ label = $candidateLabel; path = $candidate.manifest_path; sha256 = $candidate.manifest_sha256; qualification_profile = $reportProjection.CandidateQualificationProfile; source_role = Get-OptionalProperty $candidate 'source_role'; source_revision = $candidate.source_revision; source_tree_sha = $candidate.source_tree_sha; binary_path = $candidate.resolved_binary_path; cargo_profile = $candidate.cargo_profile; cargo_features = @($candidate.cargo_features); target = $candidate.target; binary_sha256 = $candidate.binary_sha256; performance_timing_margin_us = $reportProjection.CandidateMargins.performance_timing_margin_us; safety_timing_margin_us = $reportProjection.CandidateMargins.safety_timing_margin_us }
        parameters = $reportProjection.ManifestParameters
        rustc_version = $rustcVersion.Trim()
        windows_caption = $os.Caption
        windows_version = $os.Version
        windows_build = $os.BuildNumber
        processor_name = $cpu.Name
        processor_cores = $cpu.NumberOfCores
        processor_logical_processors = $cpu.NumberOfLogicalProcessors
        power_scheme = (& powercfg /getactivescheme | Out-String).Trim()
        runner_sha256 = $scriptHash
        case_runner_sha256 = $caseRunnerHash
        builder_sha256 = $builderHash
        manifest_validator_sha256 = $validatorHash
        report_projection_sha256 = $reportProjectionHash
        orchestration_module_sha256 = $orchestrationModuleHash
        lifecycle_collector_sha256 = if ($isPlaybackCoreLifecycle) { Get-Sha256 $playbackLifecycleCollectorModule } else { $null }
    } | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $evidenceRoot 'manifest.json') -Encoding UTF8
} catch {
    $exitCode = 2
    if ($isNativeInputLifecycleV1 -and -not $PlanOnly -and -not $nativeExecutionAdmissionComplete) {
        Write-Output ('NATIVE EXECUTION GATE REJECTED before output creation: ' + $_.Exception.Message)
    } else {
        $runnerFailureArtifacts = New-QualificationRunnerFailureArtifacts -ErrorRecord $_ `
            -RunId $runId -Stage $Stage -SourceRevision $head -SourceTreeSha $tree `
            -AttemptedSessionCount $runRows.Count -EvidenceRoot $evidenceRoot `
            -ExistingFailures $failureRows.ToArray() -FallbackScriptPath $PSCommandPath `
            -SummarySchemaVersion $qualificationReportSchemaVersion
        $failureRows.Clear()
        foreach ($failure in $runnerFailureArtifacts.FailureRows) { $failureRows.Add($failure) }
        Write-QualificationRunnerFailureArtifacts -Artifacts $runnerFailureArtifacts `
            -EvidenceRoot $evidenceRoot -CommandRows $commandRows
        Write-Output ('RUNNER FAILURE: ' + $runnerFailureArtifacts.ErrorDetail.message)
        Write-Output ('RUNNER ERROR LOCATION: ' + $runnerFailureArtifacts.ErrorDetail.script_path + ':' + $runnerFailureArtifacts.ErrorDetail.line_number)
        Write-Output ('RUNNER STACK TRACE: ' + $runnerFailureArtifacts.ErrorDetail.script_stack_trace)
    }
} finally {
    if (Test-Path -LiteralPath $evidenceRoot) {
        if (-not (Test-Path -LiteralPath (Join-Path $evidenceRoot 'summary.json'))) {
            $summary = if ($null -ne $runnerFailureArtifacts) { $runnerFailureArtifacts.Summary } else {
                [ordered]@{ schema_version = $qualificationReportSchemaVersion; run_id = $runId; stage = $Stage; source_revision = $head; source_tree_sha = $tree; run_count = $runRows.Count; failures = $failureRows.ToArray(); disposition = 'runner failed before completing protocol' }
            }
            $summary | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $evidenceRoot 'summary.json') -Encoding UTF8
            $failureRows | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $evidenceRoot 'failures.json') -Encoding UTF8
            $commandRows | Set-Content -LiteralPath (Join-Path $evidenceRoot 'commands.txt') -Encoding UTF8
            if ($null -ne $runnerFailureArtifacts) {
                $runnerFailureArtifacts.ErrorDetail | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $evidenceRoot 'runner-error.json') -Encoding UTF8
                Set-Content -LiteralPath (Join-Path $evidenceRoot 'summary.md') -Value $runnerFailureArtifacts.SummaryMarkdown -Encoding UTF8
            }
        }
        $hashLines = @(Get-ChildItem -LiteralPath $evidenceRoot -Recurse -File | Where-Object { $_.Name -ne 'SHA256SUMS.txt' } | Sort-Object FullName | ForEach-Object {
            (Get-Sha256 $_.FullName) + '  ' + [System.IO.Path]::GetRelativePath($evidenceRoot, $_.FullName)
        })
        Set-Content -LiteralPath (Join-Path $evidenceRoot 'SHA256SUMS.txt') -Value $hashLines -Encoding UTF8
        if (-not (Test-Path -LiteralPath $zipPath)) {
            try { Get-ChildItem -LiteralPath $evidenceRoot -Force | Compress-Archive -DestinationPath $zipPath -CompressionLevel Optimal -ErrorAction Stop } catch { Write-Output ('ARCHIVE FAILURE: ' + $_.Exception.Message); $exitCode = 2 }
        }
    }
}

    if (Test-Path -LiteralPath (Join-Path $evidenceRoot 'summary.md')) {
        Write-Output ('SUMMARY ' + (Join-Path $evidenceRoot 'summary.md'))
    }
Write-Output ('EVIDENCE ' + $evidenceRoot)
if (Test-Path -LiteralPath $zipPath) { Write-Output ('ARCHIVE ' + $zipPath) }
exit $exitCode
