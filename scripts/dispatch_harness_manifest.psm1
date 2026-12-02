Set-StrictMode -Version Latest

$script:c1SourceRevision = 'b52106b47e4163d0906abbaa59d343935f4fba42'
$script:c1SourceTree = '0e1933cc565ad8f9b42239312c996facf2a5126a'
$script:c1AllowedSourcePath = 'rust/crates/sky_player/src/bin/rt_native_acceptance.rs'
$script:c1ArchiveSha256 = '423231b0de048bd5ac86de855e184159f7d45df5b6401738842d6af5e4935536'
$script:c1OverlaySha256 = '7029fd6889ce1c0955f7cb8e911c7350a2a05ccfb13ad34b397ab0cf829287b6'
$script:c1DerivedSourceSha256 = '82580ef5c4d5b8089e15511f6f8f4663a1ac5d8cd1a42553cadc63d7f5160cbd'
$script:c1ChangesSha256 = '92afb7eef1c7011d4e61382aef9f89086bbecef198190ef7f84d49a2c6f8f329'
$script:c1InventorySha256 = 'de73297399584506a65c9be91c3c488d37fde0759b40baf1d4121e912a20d6f5'
Import-Module (Join-Path $PSScriptRoot 'dispatch_qualification_profiles.psm1') -Force

function Get-ManifestProperty {
    param($Manifest, [string]$Name)
    if ($null -eq $Manifest) { return $null }
    if ($Manifest -is [System.Collections.IDictionary]) {
        if ($Manifest.Contains($Name)) { return $Manifest[$Name] }
        return $null
    }
    $property = $Manifest.PSObject.Properties[$Name]
    if ($null -eq $property) { return $null }
    $property.Value
}

function Get-FileSha256 {
    param([string]$Path)
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Assert-FrameSnapshotManifestIdentity {
    param(
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$ExpectedRole
    )

    $expectedBranch = if ($ExpectedRole -eq 'Baseline') { '' } else { 'refactor/frame-snapshot-dispatch' }
    $sourceRevision = [string](Get-ManifestProperty $Manifest 'source_revision')
    $sourceTree = [string](Get-ManifestProperty $Manifest 'source_tree_sha')
    $binarySha = [string](Get-ManifestProperty $Manifest 'binary_sha256')
    if ((Get-ManifestProperty $Manifest 'qualification_profile') -ne 'FrameSnapshot' -or
        (Get-ManifestProperty $Manifest 'source_role') -ne $ExpectedRole -or
        (Get-ManifestProperty $Manifest 'source_branch') -ne $expectedBranch -or
        -not [bool](Get-ManifestProperty $Manifest 'source_tree_clean') -or
        -not [bool](Get-ManifestProperty $Manifest 'clean_build') -or
        (Get-ManifestProperty $Manifest 'base_source_revision') -ne '8a800ff07a5dc362a5ee3aaa59204ff40b6ae327' -or
        (Get-ManifestProperty $Manifest 'base_source_tree_sha') -ne '48eec424c155e98fa1a81ad018bc832b6e6b964f' -or
        (Get-ManifestProperty $Manifest 'workload_version') -ne 'frame-snapshot-v1' -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_mode') -ne 'SchedulerQueuedV3Compat3' -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_version') -ne 'scheduler-receiveonly-queue-v3-compat3' -or
        (Get-ManifestProperty $Manifest 'performance_timing_margin_us') -ne 0 -or
        (Get-ManifestProperty $Manifest 'safety_timing_margin_us') -ne 500 -or
        (Get-ManifestProperty $Manifest 'target') -ne 'x86_64-pc-windows-msvc' -or
        $sourceRevision -notmatch '^[0-9a-f]{40}$' -or
        $sourceTree -notmatch '^[0-9a-f]{40}$' -or
        $binarySha -notmatch '^[0-9a-f]{64}$') {
        throw ('FrameSnapshot ' + $ExpectedRole + ' manifest identity, role, branch, base, hashes, workload, observer, or timing margins are invalid')
    }

    if ($ExpectedRole -eq 'Baseline' -and
        ($sourceRevision -ne '8a800ff07a5dc362a5ee3aaa59204ff40b6ae327' -or
            $sourceTree -ne '48eec424c155e98fa1a81ad018bc832b6e6b964f')) {
        throw 'FrameSnapshot baseline must be the exact pinned source SHA and tree'
    }
}

function Assert-DispatchCleanupM3ManifestIdentity {
    param(
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$ExpectedRole,
        [string]$RepositoryRoot
    )

    $profile = Get-DispatchCleanupM3Profile
    $sourceRevision = [string](Get-ManifestProperty $Manifest 'source_revision')
    $sourceTree = [string](Get-ManifestProperty $Manifest 'source_tree_sha')
    $expectedRevision = if ($ExpectedRole -eq 'Baseline') { $profile.BaselineRevision } else { $profile.CandidateRevision }
    $expectedTree = if ($ExpectedRole -eq 'Baseline') { $profile.BaselineTree } else { $profile.CandidateTree }
    $sourceRoot = [string](Get-ManifestProperty $Manifest 'source_root')
    $runnerRoot = [string](Get-ManifestProperty $Manifest 'runner_source_root')
    $sourceCheckout = Get-ManifestProperty $Manifest 'source_checkout_identity'
    $runnerCheckout = Get-ManifestProperty $Manifest 'runner_source_checkout_identity'
    $runnerRevision = [string](Get-ManifestProperty $Manifest 'runner_source_revision')
    $runnerTree = [string](Get-ManifestProperty $Manifest 'runner_source_tree_sha')
    $runnerBranch = [string](Get-ManifestProperty $Manifest 'runner_source_branch')
    $lineageTip = [string](Get-ManifestProperty $Manifest 'candidate_lineage_tip_revision')
    $outputRoot = [string](Get-ManifestProperty $Manifest 'output_root')
    $cargoTargetDir = [string](Get-ManifestProperty $Manifest 'cargo_target_dir')
    $scriptProvenance = @(Get-ManifestProperty $Manifest 'runner_script_provenance')
    $expectedRunnerPaths = @($profile.RunnerProvenancePaths)

    if ((Get-ManifestProperty $Manifest 'schema_version') -ne 1 -or
        (Get-ManifestProperty $Manifest 'qualification_profile') -ne $profile.Name -or
        (Get-ManifestProperty $Manifest 'workload_version') -ne $profile.WorkloadVersion -or
        (Get-ManifestProperty $Manifest 'source_role') -ne $ExpectedRole -or
        $sourceRevision -ne $expectedRevision -or $sourceTree -ne $expectedTree -or
        (Get-ManifestProperty $Manifest 'source_branch') -ne '' -or
        -not [bool](Get-ManifestProperty $Manifest 'source_tree_clean') -or
        -not [bool](Get-ManifestProperty $Manifest 'clean_build') -or
        (Get-ManifestProperty $Manifest 'base_source_revision') -ne $profile.BaselineRevision -or
        (Get-ManifestProperty $Manifest 'base_source_tree_sha') -ne $profile.BaselineTree -or
        (Get-ManifestProperty $Manifest 'baseline_source_revision') -ne $profile.BaselineRevision -or
        (Get-ManifestProperty $Manifest 'baseline_source_tree_sha') -ne $profile.BaselineTree -or
        (Get-ManifestProperty $Manifest 'candidate_source_revision') -ne $profile.CandidateRevision -or
        (Get-ManifestProperty $Manifest 'candidate_source_tree_sha') -ne $profile.CandidateTree -or
        (Get-ManifestProperty $Manifest 'cargo_profile') -ne $profile.CargoProfile -or
        @((Get-ManifestProperty $Manifest 'cargo_features')).Count -ne 1 -or
        @((Get-ManifestProperty $Manifest 'cargo_features'))[0] -ne $profile.RequiredFeatures[0] -or
        [bool](Get-ManifestProperty $Manifest 'qpc_read_counting') -or
        (Get-ManifestProperty $Manifest 'observer_mode') -ne 'qualification-on' -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_mode') -ne $profile.ObserverMode -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_version') -ne $profile.ObserverVersion -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_schema_version') -ne $profile.ObserverSchemaVersion -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_event_schema_version') -ne $profile.ObserverEventSchemaVersion -or
        (Get-ManifestProperty $Manifest 'guard_mode') -ne 'frozen' -or
        (Get-ManifestProperty $Manifest 'performance_timing_margin_us') -ne $profile.PerformanceTimingMarginUs -or
        (Get-ManifestProperty $Manifest 'safety_timing_margin_us') -ne $profile.SafetyTimingMarginUs -or
        (Get-ManifestProperty $Manifest 'target') -ne $profile.Target -or
        (Get-ManifestProperty $Manifest 'target_identity') -ne $profile.Target -or
        [string](Get-ManifestProperty $Manifest 'rustc_version') -notmatch '(?m)^release: 1\.99\.1\r?$' -or
        [string](Get-ManifestProperty $Manifest 'rustc_version') -notmatch ('(?m)^host: ' + [regex]::Escape($profile.Target) + '\r?$') -or
        [string](Get-ManifestProperty $Manifest 'cargo_version') -notmatch '^cargo 1\.99\.1(?:\s|$)' -or
        (Get-ManifestProperty $Manifest 'cargo_clean_exit_code') -ne 0 -or
        (Get-ManifestProperty $Manifest 'cargo_build_exit_code') -ne 0 -or
        (Get-ManifestProperty $Manifest 'binary_name') -ne 'rt-native-acceptance.exe' -or
        [string](Get-ManifestProperty $Manifest 'binary_sha256') -notmatch '^[0-9a-f]{64}$' -or
        [string](Get-ManifestProperty $Manifest 'builder_script_sha256') -notmatch '^[0-9a-f]{64}$' -or
        $sourceRevision -notmatch '^[0-9a-f]{40}$' -or $sourceTree -notmatch '^[0-9a-f]{40}$' -or
        [string]::IsNullOrWhiteSpace($sourceRoot) -or -not [System.IO.Path]::IsPathRooted($sourceRoot) -or
        (Get-ManifestProperty $sourceCheckout 'root') -ne $sourceRoot -or
        (Get-ManifestProperty $sourceCheckout 'top_level') -ne $sourceRoot -or
        (Get-ManifestProperty $sourceCheckout 'revision') -ne $expectedRevision -or
        (Get-ManifestProperty $sourceCheckout 'tree') -ne $expectedTree -or
        (Get-ManifestProperty $sourceCheckout 'branch') -ne '' -or
        -not [bool](Get-ManifestProperty $sourceCheckout 'clean') -or
        [string]::IsNullOrWhiteSpace($runnerRoot) -or -not [System.IO.Path]::IsPathRooted($runnerRoot) -or
        $runnerRevision -notmatch '^[0-9a-f]{40}$' -or $runnerTree -notmatch '^[0-9a-f]{40}$' -or
        $runnerRevision -eq $expectedRevision -or $runnerBranch -ne $profile.CandidateLineageBranch -or
        -not [bool](Get-ManifestProperty $Manifest 'runner_source_clean') -or
        (Get-ManifestProperty $runnerCheckout 'root') -ne $runnerRoot -or
        (Get-ManifestProperty $runnerCheckout 'top_level') -ne $runnerRoot -or
        (Get-ManifestProperty $runnerCheckout 'revision') -ne $runnerRevision -or
        (Get-ManifestProperty $runnerCheckout 'tree') -ne $runnerTree -or
        (Get-ManifestProperty $runnerCheckout 'branch') -ne $runnerBranch -or
        -not [bool](Get-ManifestProperty $runnerCheckout 'clean') -or
        (Get-ManifestProperty $Manifest 'candidate_lineage_branch') -ne $profile.CandidateLineageBranch -or
        $lineageTip -ne $runnerRevision -or
        -not [bool](Get-ManifestProperty $Manifest 'candidate_lineage_verified') -or
        [string]::IsNullOrWhiteSpace($outputRoot) -or -not [System.IO.Path]::IsPathRooted($outputRoot) -or
        [string]::IsNullOrWhiteSpace($cargoTargetDir) -or -not [System.IO.Path]::IsPathRooted($cargoTargetDir) -or
        $scriptProvenance.Count -ne $expectedRunnerPaths.Count) {
        throw ('DispatchCleanupM3 ' + $ExpectedRole + ' manifest profile, source, runner, toolchain, observer, workload, or build identity is invalid')
    }

    foreach ($checkout in @($sourceCheckout, $runnerCheckout)) {
        foreach ($key in @('root', 'top_level', 'git_dir', 'git_common_dir', 'revision', 'tree', 'branch', 'clean')) {
            if ($null -eq (Get-ManifestProperty $checkout $key)) { throw ('DispatchCleanupM3 checkout identity omitted ' + $key) }
        }
    }
    foreach ($path in @($sourceRoot, $cargoTargetDir, $outputRoot)) {
        if (-not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $runnerRoot)) {
            throw 'DispatchCleanupM3 source, Cargo output, and evidence roots must remain outside the runner checkout'
        }
    }
    if (-not (Test-DispatchM3PathOutside -Path $cargoTargetDir -RepositoryRoot $sourceRoot) -or
        -not (Test-DispatchM3PathOutside -Path $outputRoot -RepositoryRoot $sourceRoot)) {
        throw 'DispatchCleanupM3 Cargo output and evidence roots must remain outside the source checkout'
    }
    if ($RepositoryRoot -and -not (Test-DispatchM3PathOutside -Path $outputRoot -RepositoryRoot $RepositoryRoot)) {
        throw 'DispatchCleanupM3 evidence output root must be outside the repository checkout'
    }

    $actualPaths = @($scriptProvenance | ForEach-Object { [string](Get-ManifestProperty $_ 'source_path') })
    if (@($actualPaths | Select-Object -Unique).Count -ne $expectedRunnerPaths.Count -or
        (@(Compare-Object -ReferenceObject $expectedRunnerPaths -DifferenceObject $actualPaths -SyncWindow 0)).Count -ne 0) {
        throw 'DispatchCleanupM3 runner script provenance inventory is incomplete or unexpected'
    }
    foreach ($entry in $scriptProvenance) {
        $sourcePath = [string](Get-ManifestProperty $entry 'source_path')
        $evidencePath = [string](Get-ManifestProperty $entry 'evidence_path')
        $sha = [string](Get-ManifestProperty $entry 'sha256')
        if ($sha -notmatch '^[0-9a-f]{64}$' -or
            $evidencePath -ne ('runner-provenance/' + $sourcePath.Replace('/', '\')) -or
            [System.IO.Path]::IsPathRooted($sourcePath) -or $sourcePath -match '(^|[\\/])\.\.([\\/]|$)') {
            throw ('DispatchCleanupM3 runner provenance entry is invalid: ' + $sourcePath)
        }
    }
    $builderProvenance = @($scriptProvenance | Where-Object { (Get-ManifestProperty $_ 'source_path') -eq 'scripts/build_dispatch_core_harness.ps1' })
    if ($builderProvenance.Count -ne 1 -or
        [string](Get-ManifestProperty $builderProvenance[0] 'sha256') -ne [string](Get-ManifestProperty $Manifest 'builder_script_sha256')) {
        throw 'DispatchCleanupM3 builder hash differs from the runner source provenance inventory'
    }
    $true
}

function Assert-DispatchSessionRedesignM3ManifestIdentity {
    param(
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$ExpectedRole,
        [string]$RepositoryRoot
    )

    $profile = Get-DispatchSessionRedesignM3Profile
    $sourceRevision = [string](Get-ManifestProperty $Manifest 'source_revision')
    $sourceTree = [string](Get-ManifestProperty $Manifest 'source_tree_sha')
    $candidateRevision = [string](Get-ManifestProperty $Manifest 'candidate_source_revision')
    $candidateTree = [string](Get-ManifestProperty $Manifest 'candidate_source_tree_sha')
    $expectedRevision = if ($ExpectedRole -eq 'Baseline') { $profile.BaselineRevision } else { $candidateRevision }
    $expectedTree = if ($ExpectedRole -eq 'Baseline') { $profile.BaselineTree } else { $candidateTree }
    $sourceRoot = [string](Get-ManifestProperty $Manifest 'source_root')
    $runnerRoot = [string](Get-ManifestProperty $Manifest 'runner_source_root')
    $sourceCheckout = Get-ManifestProperty $Manifest 'source_checkout_identity'
    $runnerCheckout = Get-ManifestProperty $Manifest 'runner_source_checkout_identity'
    $runnerRevision = [string](Get-ManifestProperty $Manifest 'runner_source_revision')
    $runnerTree = [string](Get-ManifestProperty $Manifest 'runner_source_tree_sha')
    $runnerBranch = [string](Get-ManifestProperty $Manifest 'runner_source_branch')
    $lineageTip = [string](Get-ManifestProperty $Manifest 'candidate_lineage_tip_revision')
    $outputRoot = [string](Get-ManifestProperty $Manifest 'output_root')
    $cargoTargetDir = [string](Get-ManifestProperty $Manifest 'cargo_target_dir')
    $cargoLockPath = [string](Get-ManifestProperty $Manifest 'cargo_lock_path')
    $cargoLockSha256 = [string](Get-ManifestProperty $Manifest 'cargo_lock_sha256')
    $scriptProvenance = @(Get-ManifestProperty $Manifest 'runner_script_provenance')
    $expectedRunnerPaths = @($profile.RunnerProvenancePaths)

    if ((Get-ManifestProperty $Manifest 'schema_version') -ne $profile.HarnessManifestSchemaVersion -or
        (Get-ManifestProperty $Manifest 'qualification_profile') -ne $profile.Name -or
        (Get-ManifestProperty $Manifest 'workload_version') -ne $profile.WorkloadVersion -or
        (Get-ManifestProperty $Manifest 'source_role') -ne $ExpectedRole -or
        $sourceRevision -ne $expectedRevision -or $sourceTree -ne $expectedTree -or
        (Get-ManifestProperty $Manifest 'source_branch') -ne '' -or
        -not [bool](Get-ManifestProperty $Manifest 'source_tree_clean') -or
        -not [bool](Get-ManifestProperty $Manifest 'clean_build') -or
        (Get-ManifestProperty $Manifest 'base_source_revision') -ne $profile.BaselineRevision -or
        (Get-ManifestProperty $Manifest 'base_source_tree_sha') -ne $profile.BaselineTree -or
        (Get-ManifestProperty $Manifest 'baseline_source_revision') -ne $profile.BaselineRevision -or
        (Get-ManifestProperty $Manifest 'baseline_source_tree_sha') -ne $profile.BaselineTree -or
        $candidateRevision -notmatch '^[0-9a-f]{40}$' -or $candidateTree -notmatch '^[0-9a-f]{40}$' -or
        (Get-ManifestProperty $Manifest 'candidate_lineage_branch') -ne $profile.CandidateLineageBranch -or
        $lineageTip -ne $candidateRevision -or
        -not [bool](Get-ManifestProperty $Manifest 'candidate_lineage_verified') -or
        $runnerRevision -ne $candidateRevision -or $runnerTree -ne $candidateTree -or
        $runnerBranch -ne $profile.CandidateLineageBranch -or
        -not [bool](Get-ManifestProperty $Manifest 'runner_source_clean') -or
        (Get-ManifestProperty $Manifest 'cargo_profile') -ne $profile.CargoProfile -or
        @((Get-ManifestProperty $Manifest 'cargo_features')).Count -ne 1 -or
        @((Get-ManifestProperty $Manifest 'cargo_features'))[0] -ne $profile.RequiredFeatures[0] -or
        [bool](Get-ManifestProperty $Manifest 'qpc_read_counting') -or
        (Get-ManifestProperty $Manifest 'observer_mode') -ne 'qualification-on' -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_mode') -ne $profile.ObserverMode -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_version') -ne $profile.ObserverVersion -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_schema_version') -ne $profile.ObserverSchemaVersion -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_event_schema_version') -ne $profile.ObserverEventSchemaVersion -or
        (Get-ManifestProperty $Manifest 'guard_mode') -ne 'frozen' -or
        (Get-ManifestProperty $Manifest 'performance_timing_margin_us') -ne $profile.PerformanceTimingMarginUs -or
        (Get-ManifestProperty $Manifest 'safety_timing_margin_us') -ne $profile.SafetyTimingMarginUs -or
        (Get-ManifestProperty $Manifest 'target') -ne $profile.Target -or
        (Get-ManifestProperty $Manifest 'target_identity') -ne $profile.Target -or
        [string](Get-ManifestProperty $Manifest 'rustc_version') -notmatch '(?m)^release: 1\.99\.1\r?$' -or
        [string](Get-ManifestProperty $Manifest 'rustc_version') -notmatch ('(?m)^host: ' + [regex]::Escape($profile.Target) + '\r?$') -or
        [string](Get-ManifestProperty $Manifest 'cargo_version') -notmatch '^cargo 1\.99\.1(?:\s|$)' -or
        (Get-ManifestProperty $Manifest 'cargo_clean_exit_code') -ne 0 -or
        (Get-ManifestProperty $Manifest 'cargo_build_exit_code') -ne 0 -or
        (Get-ManifestProperty $Manifest 'binary_name') -ne 'rt-native-acceptance.exe' -or
        [string](Get-ManifestProperty $Manifest 'binary_sha256') -notmatch '^[0-9a-f]{64}$' -or
        [string](Get-ManifestProperty $Manifest 'builder_script_sha256') -notmatch '^[0-9a-f]{64}$' -or
        [string]::IsNullOrWhiteSpace($sourceRoot) -or -not [System.IO.Path]::IsPathRooted($sourceRoot) -or
        (Get-ManifestProperty $sourceCheckout 'root') -ne $sourceRoot -or
        (Get-ManifestProperty $sourceCheckout 'top_level') -ne $sourceRoot -or
        (Get-ManifestProperty $sourceCheckout 'revision') -ne $expectedRevision -or
        (Get-ManifestProperty $sourceCheckout 'tree') -ne $expectedTree -or
        (Get-ManifestProperty $sourceCheckout 'branch') -ne '' -or
        -not [bool](Get-ManifestProperty $sourceCheckout 'clean') -or
        [string]::IsNullOrWhiteSpace($runnerRoot) -or -not [System.IO.Path]::IsPathRooted($runnerRoot) -or
        $runnerRoot -ne [string](Get-ManifestProperty $runnerCheckout 'root') -or
        (Get-ManifestProperty $runnerCheckout 'top_level') -ne $runnerRoot -or
        (Get-ManifestProperty $runnerCheckout 'revision') -ne $candidateRevision -or
        (Get-ManifestProperty $runnerCheckout 'tree') -ne $candidateTree -or
        (Get-ManifestProperty $runnerCheckout 'branch') -ne $profile.CandidateLineageBranch -or
        -not [bool](Get-ManifestProperty $runnerCheckout 'clean') -or
        [string]::IsNullOrWhiteSpace($outputRoot) -or -not [System.IO.Path]::IsPathRooted($outputRoot) -or
        [string]::IsNullOrWhiteSpace($cargoTargetDir) -or -not [System.IO.Path]::IsPathRooted($cargoTargetDir) -or
        [string]::IsNullOrWhiteSpace($cargoLockPath) -or -not [System.IO.Path]::IsPathRooted($cargoLockPath) -or
        $cargoLockSha256 -notmatch '^[0-9a-f]{64}$' -or
        $scriptProvenance.Count -ne $expectedRunnerPaths.Count) {
        throw ('DispatchSessionRedesignM3 ' + $ExpectedRole + ' manifest profile, source, runner, toolchain, observer, workload, or build identity is invalid')
    }

    foreach ($checkout in @($sourceCheckout, $runnerCheckout)) {
        foreach ($key in @('root', 'top_level', 'git_dir', 'git_common_dir', 'revision', 'tree', 'branch', 'clean')) {
            if ($null -eq (Get-ManifestProperty $checkout $key)) { throw ('DispatchSessionRedesignM3 checkout identity omitted ' + $key) }
        }
    }
    foreach ($path in @($sourceRoot, $cargoTargetDir, $outputRoot)) {
        if (-not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $runnerRoot)) {
            throw 'DispatchSessionRedesignM3 source, Cargo output, and evidence roots must remain outside the runner checkout'
        }
    }
    if (-not (Test-DispatchM3PathOutside -Path $cargoTargetDir -RepositoryRoot $sourceRoot) -or
        -not (Test-DispatchM3PathOutside -Path $outputRoot -RepositoryRoot $sourceRoot)) {
        throw 'DispatchSessionRedesignM3 Cargo output and evidence roots must remain outside the source checkout'
    }
    $expectedCargoLockPath = [System.IO.Path]::GetFullPath((Join-Path $sourceRoot 'rust\Cargo.lock'))
    if (-not [string]::Equals([System.IO.Path]::GetFullPath($cargoLockPath), $expectedCargoLockPath, [System.StringComparison]::OrdinalIgnoreCase) -or
        -not (Test-Path -LiteralPath $cargoLockPath -PathType Leaf) -or
        (Get-FileSha256 $cargoLockPath) -ne $cargoLockSha256) {
        throw 'DispatchSessionRedesignM3 Cargo.lock path or SHA-256 does not match the immutable source checkout'
    }
    if ($RepositoryRoot -and -not (Test-DispatchM3PathOutside -Path $outputRoot -RepositoryRoot $RepositoryRoot)) {
        throw 'DispatchSessionRedesignM3 evidence output root must be outside the repository checkout'
    }

    $actualPaths = @($scriptProvenance | ForEach-Object { [string](Get-ManifestProperty $_ 'source_path') })
    if (@($actualPaths | Select-Object -Unique).Count -ne $expectedRunnerPaths.Count -or
        (@(Compare-Object -ReferenceObject $expectedRunnerPaths -DifferenceObject $actualPaths -SyncWindow 0)).Count -ne 0) {
        throw 'DispatchSessionRedesignM3 runner script provenance inventory is incomplete or unexpected'
    }
    foreach ($entry in $scriptProvenance) {
        $sourcePath = [string](Get-ManifestProperty $entry 'source_path')
        $evidencePath = [string](Get-ManifestProperty $entry 'evidence_path')
        $sha = [string](Get-ManifestProperty $entry 'sha256')
        if ($sha -notmatch '^[0-9a-f]{64}$' -or
            $evidencePath -ne ('runner-provenance/' + $sourcePath.Replace('/', '\')) -or
            [System.IO.Path]::IsPathRooted($sourcePath) -or $sourcePath -match '(^|[\\/])\.\.([\\/]|$)') {
            throw ('DispatchSessionRedesignM3 runner provenance entry is invalid: ' + $sourcePath)
        }
    }
    $builderProvenance = @($scriptProvenance | Where-Object { (Get-ManifestProperty $_ 'source_path') -eq 'scripts/build_dispatch_core_harness.ps1' })
    if ($builderProvenance.Count -ne 1 -or
        [string](Get-ManifestProperty $builderProvenance[0] 'sha256') -ne [string](Get-ManifestProperty $Manifest 'builder_script_sha256')) {
        throw 'DispatchSessionRedesignM3 builder hash differs from runner provenance inventory'
    }
    $true
}

function Assert-PlaybackCoreLifecycleManifestIdentity {
    param(
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$ExpectedRole,
        [string]$RepositoryRoot
    )

    $profileName = [string](Get-ManifestProperty $Manifest 'qualification_profile')
    $profile = Get-PlaybackCoreLifecycleProfileForName -Name $profileName
    $sourceRevision = [string](Get-ManifestProperty $Manifest 'source_revision')
    $sourceTree = [string](Get-ManifestProperty $Manifest 'source_tree_sha')
    $candidateRevision = [string](Get-ManifestProperty $Manifest 'candidate_source_revision')
    $candidateTree = [string](Get-ManifestProperty $Manifest 'candidate_source_tree_sha')
    $expectedRevision = if ($ExpectedRole -eq 'Baseline') { $profile.BaselineRevision } else { $candidateRevision }
    $expectedTree = if ($ExpectedRole -eq 'Baseline') { $profile.BaselineTree } else { $candidateTree }
    $expectedBranch = if ($ExpectedRole -eq 'Baseline') { '' } else { $profile.CandidateLineageBranch }
    $sourceRoot = [string](Get-ManifestProperty $Manifest 'source_root')
    $runnerRoot = [string](Get-ManifestProperty $Manifest 'runner_source_root')
    $sourceCheckout = Get-ManifestProperty $Manifest 'source_checkout_identity'
    $runnerCheckout = Get-ManifestProperty $Manifest 'runner_source_checkout_identity'
    $runnerRevision = [string](Get-ManifestProperty $Manifest 'runner_source_revision')
    $runnerTree = [string](Get-ManifestProperty $Manifest 'runner_source_tree_sha')
    $runnerBranch = [string](Get-ManifestProperty $Manifest 'runner_source_branch')
    $lineageTip = [string](Get-ManifestProperty $Manifest 'candidate_lineage_tip_revision')
    $outputRoot = [string](Get-ManifestProperty $Manifest 'output_root')
    $cargoTargetDir = [string](Get-ManifestProperty $Manifest 'cargo_target_dir')
    $cargoLockPath = [string](Get-ManifestProperty $Manifest 'cargo_lock_path')
    $cargoLockSha256 = [string](Get-ManifestProperty $Manifest 'cargo_lock_sha256')
    $scriptProvenance = @(Get-ManifestProperty $Manifest 'runner_script_provenance')
    $expectedRunnerPaths = @($profile.RunnerProvenancePaths)
    $targetIdentity = Get-ManifestProperty $Manifest 'target_identity'
    $targetGameTarget = Get-ManifestProperty $targetIdentity 'game_target'
    $qualificationPlan = Get-ManifestProperty $Manifest 'qualification_plan'

    if ((Get-ManifestProperty $Manifest 'schema_version') -ne $profile.HarnessManifestSchemaVersion -or
        (Get-ManifestProperty $Manifest 'qualification_profile') -ne $profile.Name -or
        (Get-ManifestProperty $Manifest 'workload_version') -ne $profile.WorkloadVersion -or
        (Get-ManifestProperty $Manifest 'source_role') -ne $ExpectedRole -or
        $sourceRevision -ne $expectedRevision -or $sourceTree -ne $expectedTree -or
        (Get-ManifestProperty $Manifest 'source_branch') -ne $expectedBranch -or
        -not [bool](Get-ManifestProperty $Manifest 'source_tree_clean') -or
        -not [bool](Get-ManifestProperty $Manifest 'clean_build') -or
        (Get-ManifestProperty $Manifest 'base_source_revision') -ne $profile.BaselineRevision -or
        (Get-ManifestProperty $Manifest 'base_source_tree_sha') -ne $profile.BaselineTree -or
        (Get-ManifestProperty $Manifest 'baseline_source_revision') -ne $profile.BaselineRevision -or
        (Get-ManifestProperty $Manifest 'baseline_source_tree_sha') -ne $profile.BaselineTree -or
        $candidateRevision -notmatch '^[0-9a-f]{40}$' -or $candidateTree -notmatch '^[0-9a-f]{40}$' -or
        $runnerRevision -ne $candidateRevision -or $runnerTree -ne $candidateTree -or
        $runnerBranch -ne $profile.CandidateLineageBranch -or $lineageTip -ne $candidateRevision -or
        (Get-ManifestProperty $Manifest 'candidate_lineage_branch') -ne $profile.CandidateLineageBranch -or
        -not [bool](Get-ManifestProperty $Manifest 'candidate_lineage_verified') -or
        -not [bool](Get-ManifestProperty $Manifest 'runner_source_clean') -or
        (Get-ManifestProperty $Manifest 'cargo_profile') -ne $profile.CargoProfile -or
        (@((Get-ManifestProperty $Manifest 'cargo_features')) -join ',') -ne (@($profile.RequiredFeatures) -join ',') -or
        [bool](Get-ManifestProperty $Manifest 'qpc_read_counting') -or
        (Get-ManifestProperty $Manifest 'observer_mode') -ne 'qualification-on' -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_mode') -ne $profile.ObserverMode -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_version') -ne $profile.ObserverVersion -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_schema_version') -ne $profile.ObserverSchemaVersion -or
        (Get-ManifestProperty $Manifest 'receiveonly_observer_event_schema_version') -ne $profile.ObserverEventSchemaVersion -or
        (Get-ManifestProperty $Manifest 'guard_mode') -ne 'frozen' -or
        (Get-ManifestProperty $Manifest 'performance_timing_margin_us') -ne $profile.PerformanceTimingMarginUs -or
        (Get-ManifestProperty $Manifest 'safety_timing_margin_us') -ne $profile.SafetyTimingMarginUs -or
        (Get-ManifestProperty $Manifest 'target') -ne $profile.Target -or
        (Get-ManifestProperty $Manifest 'target_identity_status') -ne 'NOT_RUN' -or
        (Get-ManifestProperty $targetIdentity 'target_class') -ne $profile.TargetIdentity.target_class -or
        (Get-ManifestProperty $targetIdentity 'target_name') -ne $profile.TargetIdentity.target_name -or
        $null -eq $targetGameTarget -or $targetGameTarget -isnot [bool] -or $targetGameTarget -ne $false -or
        (Get-ManifestProperty $targetIdentity 'capture_status') -ne 'NOT_RUN' -or
        (Get-ManifestProperty $targetIdentity 'required_at_run') -ne $profile.TargetIdentity.required_at_run -or
        [string](Get-ManifestProperty $Manifest 'rustc_version') -notmatch ('(?m)^release: ' + [regex]::Escape($profile.RustVersion) + '\r?$') -or
        [string](Get-ManifestProperty $Manifest 'rustc_version') -notmatch ('(?m)^host: ' + [regex]::Escape($profile.Target) + '\r?$') -or
        [string](Get-ManifestProperty $Manifest 'cargo_version') -notmatch ('^cargo ' + [regex]::Escape($profile.CargoVersion) + '(?:\s|$)') -or
        (Get-ManifestProperty $Manifest 'cargo_clean_exit_code') -ne 0 -or
        (Get-ManifestProperty $Manifest 'cargo_build_exit_code') -ne 0 -or
        (Get-ManifestProperty $Manifest 'binary_name') -ne 'rt-native-acceptance.exe' -or
        [string](Get-ManifestProperty $Manifest 'binary_sha256') -notmatch '^[0-9a-f]{64}$' -or
        [string](Get-ManifestProperty $Manifest 'builder_script_sha256') -notmatch '^[0-9a-f]{64}$' -or
        [string]::IsNullOrWhiteSpace($sourceRoot) -or -not [System.IO.Path]::IsPathRooted($sourceRoot) -or
        (Get-ManifestProperty $sourceCheckout 'root') -ne $sourceRoot -or
        (Get-ManifestProperty $sourceCheckout 'top_level') -ne $sourceRoot -or
        (Get-ManifestProperty $sourceCheckout 'revision') -ne $expectedRevision -or
        (Get-ManifestProperty $sourceCheckout 'tree') -ne $expectedTree -or
        (Get-ManifestProperty $sourceCheckout 'branch') -ne $expectedBranch -or
        -not [bool](Get-ManifestProperty $sourceCheckout 'clean') -or
        [string]::IsNullOrWhiteSpace($runnerRoot) -or -not [System.IO.Path]::IsPathRooted($runnerRoot) -or
        (Get-ManifestProperty $runnerCheckout 'root') -ne $runnerRoot -or
        (Get-ManifestProperty $runnerCheckout 'top_level') -ne $runnerRoot -or
        (Get-ManifestProperty $runnerCheckout 'revision') -ne $runnerRevision -or
        (Get-ManifestProperty $runnerCheckout 'tree') -ne $runnerTree -or
        (Get-ManifestProperty $runnerCheckout 'branch') -ne $runnerBranch -or
        -not [bool](Get-ManifestProperty $runnerCheckout 'clean') -or
        [string]::IsNullOrWhiteSpace($outputRoot) -or -not [System.IO.Path]::IsPathRooted($outputRoot) -or
        [string]::IsNullOrWhiteSpace($cargoTargetDir) -or -not [System.IO.Path]::IsPathRooted($cargoTargetDir) -or
        [string]::IsNullOrWhiteSpace($cargoLockPath) -or -not [System.IO.Path]::IsPathRooted($cargoLockPath) -or
        $cargoLockSha256 -notmatch '^[0-9a-f]{64}$' -or
        [string](Get-ManifestProperty $qualificationPlan 'pair_order') -ne $profile.PairOrder -or
        (Get-ManifestProperty $qualificationPlan 'pair_count') -ne $profile.PairCount -or
        (Get-ManifestProperty $qualificationPlan 'sample_seconds') -ne $profile.SampleSeconds -or
        $scriptProvenance.Count -ne $expectedRunnerPaths.Count) {
        throw ('PlaybackCoreLifecycle ' + $ExpectedRole + ' manifest profile, source, runner, target, workload, or build identity is invalid: ' +
            'schema=' + (Get-ManifestProperty $Manifest 'schema_version') + '/' + $profile.HarnessManifestSchemaVersion +
            '; source=' + $sourceRevision + '/' + $sourceTree + '; expected=' + $expectedRevision + '/' + $expectedTree +
            '; branch=' + (Get-ManifestProperty $Manifest 'source_branch') + '/' + $expectedBranch +
            '; runner=' + $runnerRevision + '/' + $candidateRevision + '; runner-tree=' + $runnerTree + '/' + $candidateTree +
            '; clean=' + (Get-ManifestProperty $Manifest 'source_tree_clean') + '/' + (Get-ManifestProperty $Manifest 'runner_source_clean') +
            '; profile=' + (Get-ManifestProperty $Manifest 'qualification_profile') + '/' + $profile.Name +
            '; workload=' + (Get-ManifestProperty $Manifest 'workload_version') + '/' + $profile.WorkloadVersion +
            '; role=' + (Get-ManifestProperty $Manifest 'source_role') + '/' + $ExpectedRole +
            '; lineage=' + (Get-ManifestProperty $Manifest 'candidate_lineage_branch') + '/' + $profile.CandidateLineageBranch +
            '; lineage-tip=' + $lineageTip + '/' + $candidateRevision +
            '; runner-branch=' + $runnerBranch + '/' + $profile.CandidateLineageBranch +
            '; cargo=' + (Get-ManifestProperty $Manifest 'cargo_profile') + '/' + $profile.CargoProfile +
            '; features=' + (@((Get-ManifestProperty $Manifest 'cargo_features')) -join ',') + '/' + (@($profile.RequiredFeatures) -join ',') +
            '; qpc=' + (Get-ManifestProperty $Manifest 'qpc_read_counting') +
            '; observer=' + (Get-ManifestProperty $Manifest 'receiveonly_observer_mode') + '/' + $profile.ObserverMode +
            '; observer-version=' + (Get-ManifestProperty $Manifest 'receiveonly_observer_version') + '/' + $profile.ObserverVersion +
            '; observer-schema=' + (Get-ManifestProperty $Manifest 'receiveonly_observer_schema_version') + '/' + $profile.ObserverSchemaVersion +
            '; observer-event-schema=' + (Get-ManifestProperty $Manifest 'receiveonly_observer_event_schema_version') + '/' + $profile.ObserverEventSchemaVersion +
            '; guard=' + (Get-ManifestProperty $Manifest 'guard_mode') +
            '; margins=' + (Get-ManifestProperty $Manifest 'performance_timing_margin_us') + '/' + $profile.PerformanceTimingMarginUs + ',' + (Get-ManifestProperty $Manifest 'safety_timing_margin_us') + '/' + $profile.SafetyTimingMarginUs +
            '; target=' + (Get-ManifestProperty $Manifest 'target') + '/' + $profile.Target +
            '; target-status=' + (Get-ManifestProperty $Manifest 'target_identity_status') +
            '; target-id=' + (Get-ManifestProperty $targetIdentity 'target_class') + '/' + (Get-ManifestProperty $targetIdentity 'target_name') + '/' + (Get-ManifestProperty $targetIdentity 'game_target') + '/' + (Get-ManifestProperty $targetIdentity 'capture_status') +
            '; rustc=' + ([string](Get-ManifestProperty $Manifest 'rustc_version') -replace '[\r\n]+', '|') +
            '; cargo-version=' + (Get-ManifestProperty $Manifest 'cargo_version') +
            '; exit-codes=' + (Get-ManifestProperty $Manifest 'cargo_clean_exit_code') + '/' + (Get-ManifestProperty $Manifest 'cargo_build_exit_code') +
            '; binary=' + (Get-ManifestProperty $Manifest 'binary_name') + '/' + (Get-ManifestProperty $Manifest 'binary_sha256') +
            '; paths=' + $sourceRoot + '/' + $runnerRoot + '/' + $outputRoot + '/' + $cargoTargetDir + '/' + $cargoLockPath +
            '; plan=' + (Get-ManifestProperty $qualificationPlan 'pair_order') + '/' + (Get-ManifestProperty $qualificationPlan 'pair_count') + '/' + (Get-ManifestProperty $qualificationPlan 'sample_seconds') +
            '; lock=' + $cargoLockSha256 + '; provenance=' + $scriptProvenance.Count + '/' + $expectedRunnerPaths.Count)
    }

    if ($profile.Version -eq 3) {
        $successor = Assert-PlaybackCoreLifecycleV3BaselineSuccessor -RepositoryRoot $runnerRoot
        $lineageAnchor = [string](Get-ManifestProperty $Manifest 'lineage_anchor_revision')
        $successorRevision = [string](Get-ManifestProperty $Manifest 'baseline_successor_revision')
        $successorTree = [string](Get-ManifestProperty $Manifest 'baseline_successor_tree_sha')
        $successorParent = [string](Get-ManifestProperty $Manifest 'baseline_successor_parent_revision')
        $successorRef = [string](Get-ManifestProperty $Manifest 'baseline_successor_ref')
        $successorLockSha = [string](Get-ManifestProperty $Manifest 'baseline_successor_lock_sha256')
        if ($lineageAnchor -ne $profile.LineageAnchorRevision -or
            $successorRevision -ne $successor.revision -or
            $successorTree -ne $successor.tree -or
            $successorParent -ne $successor.parent_revision -or
            $successorRef -ne $profile.BaselineSuccessorRef -or
            $successorLockSha -ne $profile.BaselineSuccessorLockSha256) {
            throw 'PlaybackCoreLifecycleV3 manifest lineage anchor or baseline-successor provenance is invalid'
        }
        if (-not (Test-DispatchGitAncestor -RepositoryRoot $runnerRoot `
                -AncestorRevision $profile.LineageAnchorRevision -DescendantRevision $runnerRevision)) {
            throw 'PlaybackCoreLifecycleV3 candidate is not descended from the immutable V2 lineage anchor'
        }
        if (Test-DispatchGitAncestor -RepositoryRoot $runnerRoot `
                -AncestorRevision $profile.BaselineSuccessorRevision -DescendantRevision $runnerRevision) {
            throw 'PlaybackCoreLifecycleV3 baseline successor must remain a sibling of the candidate lineage'
        }
        if ($ExpectedRole -eq 'Baseline' -and $cargoLockSha256 -ne $profile.BaselineSuccessorLockSha256) {
            throw 'PlaybackCoreLifecycleV3 baseline manifest lock hash differs from the pinned successor lock'
        }
        if ($ExpectedRole -eq 'Candidate' -and $cargoLockSha256 -ne $profile.BaselineSuccessorLockSha256) {
            throw 'PlaybackCoreLifecycleV3 candidate lock hash differs from the pinned baseline successor lock'
        }
    } elseif ($null -ne (Get-ManifestProperty $Manifest 'lineage_anchor_revision') -or
        $null -ne (Get-ManifestProperty $Manifest 'baseline_successor_revision')) {
        throw 'V1/V2 PlaybackCoreLifecycle manifests must not carry V3 successor-lineage fields'
    }

    if ($profile.Version -eq 5 -and $cargoLockSha256 -ne $profile.BaselineCargoLockSha256) {
        throw 'NativeInputLifecycleV1 manifest Cargo.lock hash must match the immutable pre-WP1 baseline lock'
    }

    if ($profile.Version -eq 4) {
        $widths = @((Get-ManifestProperty $qualificationPlan 'characterization_widths'))
        $widthOrders = @((Get-ManifestProperty $qualificationPlan 'characterization_width_order'))
        $minimalPath = [string](Get-ManifestProperty $Manifest 'minimal_receiver_path')
        $minimalSha = [string](Get-ManifestProperty $Manifest 'minimal_receiver_sha256')
        $expectedWidths = @($profile.CharacterizationWidths)
        $expectedOrders = @($profile.CharacterizationWidthOrder)
        if ($widths.Count -ne $expectedWidths.Count -or
            (@(Compare-Object -ReferenceObject $expectedWidths -DifferenceObject $widths -SyncWindow 0)).Count -ne 0 -or
            $widthOrders.Count -ne $expectedOrders.Count -or
            (@(Compare-Object -ReferenceObject $expectedOrders -DifferenceObject $widthOrders -SyncWindow 0)).Count -ne 0 -or
            (Get-ManifestProperty $qualificationPlan 'characterization_runs_per_width') -ne 3 -or
            (Get-ManifestProperty $qualificationPlan 'characterization_onset_count') -ne 150 -or
            (Get-ManifestProperty $qualificationPlan 'characterization_cadence_us') -ne 100000 -or
            (Get-ManifestProperty $qualificationPlan 'timing_receiver') -ne 'lean-receive-only-v1' -or
            (Get-ManifestProperty $qualificationPlan 'physical_execution_status') -ne 'LOCKED_WP4B_AUTHORIZATION_REQUIRED' -or
            (Get-ManifestProperty $Manifest 'minimal_receiver_feature') -ne 'test-support' -or
            (Get-ManifestProperty $Manifest 'minimal_receiver_build_exit_code') -ne 0 -or
            [string]::IsNullOrWhiteSpace($minimalPath) -or -not [System.IO.Path]::IsPathRooted($minimalPath) -or
            -not (Test-Path -LiteralPath $minimalPath -PathType Leaf) -or
            $minimalSha -notmatch '^[0-9a-f]{64}$' -or (Get-FileSha256 $minimalPath) -ne $minimalSha) {
            throw 'PlaybackCoreLifecycleV4 minimal receiver artifact or counterbalanced characterization plan is invalid'
        }
    }
    if ($profile.Version -eq 5) {
        $widths = @((Get-ManifestProperty $qualificationPlan 'characterization_widths'))
        $loads = @((Get-ManifestProperty $qualificationPlan 'loads'))
        $workloads = @((Get-ManifestProperty $qualificationPlan 'performance_workloads'))
        $safetyScenarios = @((Get-ManifestProperty $qualificationPlan 'safety_scenarios'))
        $widthOrder = @((Get-ManifestProperty $qualificationPlan 'characterization_width_order'))
        $statistics = @((Get-ManifestProperty $qualificationPlan 'statistics'))
        $metrics = @((Get-ManifestProperty $qualificationPlan 'metrics'))
        $widthsMatch = $widths.Count -eq $profile.CharacterizationWidths.Count -and
            (@(Compare-Object -ReferenceObject @($profile.CharacterizationWidths) -DifferenceObject $widths -SyncWindow 0)).Count -eq 0
        $loadsMatch = $loads.Count -eq $profile.LoadCells.Count -and
            (@(Compare-Object -ReferenceObject @($profile.LoadCells) -DifferenceObject $loads -SyncWindow 0)).Count -eq 0
        $workloadsMatch = $workloads.Count -eq $profile.PerformanceWorkloads.Count -and
            (@(Compare-Object -ReferenceObject @($profile.PerformanceWorkloads) -DifferenceObject $workloads -SyncWindow 0)).Count -eq 0
        $safetyMatch = $safetyScenarios.Count -eq $profile.SafetyScenarios.Count -and
            (@(Compare-Object -ReferenceObject @($profile.SafetyScenarios) -DifferenceObject $safetyScenarios -SyncWindow 0)).Count -eq 0
        $widthOrderMatch = $widthOrder.Count -eq $profile.CharacterizationWidthOrder.Count -and
            (@(Compare-Object -ReferenceObject @($profile.CharacterizationWidthOrder) -DifferenceObject $widthOrder -SyncWindow 0)).Count -eq 0
        $statisticsMatch = $statistics.Count -eq $profile.Statistics.Count -and
            (@(Compare-Object -ReferenceObject @($profile.Statistics) -DifferenceObject $statistics -SyncWindow 0)).Count -eq 0
        $metricsMatch = $metrics.Count -eq $profile.Metrics.Count -and
            (@(Compare-Object -ReferenceObject @($profile.Metrics) -DifferenceObject $metrics -SyncWindow 0)).Count -eq 0
        if (-not $widthsMatch -or -not $loadsMatch -or -not $workloadsMatch -or
            -not $safetyMatch -or -not $widthOrderMatch -or -not $statisticsMatch -or -not $metricsMatch -or
            (Get-ManifestProperty $qualificationPlan 'pair_count') -ne $profile.PairCount -or
            (Get-ManifestProperty $qualificationPlan 'pair_order') -cne $profile.PairOrder -or
            (Get-ManifestProperty $qualificationPlan 'sample_seconds') -ne $profile.SampleSeconds -or
            (Get-ManifestProperty $qualificationPlan 'characterization_pairs_per_width_load_cell') -ne $profile.CharacterizationPairsPerWidthLoadCell -or
            (Get-ManifestProperty $qualificationPlan 'characterization_onset_count') -ne 150 -or
            (Get-ManifestProperty $qualificationPlan 'characterization_cadence_us') -ne 100000 -or
            (Get-ManifestProperty $qualificationPlan 'native_status') -cne 'NOT_RUN' -or
            $null -ne (Get-ManifestProperty $qualificationPlan 'timing_receiver') -or
            (Get-ManifestProperty $qualificationPlan 'physical_execution_status') -ne 'LOCKED_NO_EXECUTION_ENTRY' -or
            (Get-ManifestProperty $qualificationPlan 'authored_stream_parity_contract') -ne $profile.AuthoredStreamParityContract -or
            (Get-ManifestProperty $qualificationPlan 'authored_stream_parity_status') -ne 'REQUIRES_BOTH_ROLE_PLAN_DIGEST_PREFLIGHT' -or
            (Get-ManifestProperty $Manifest 'minimal_receiver_path') -or
            (Get-ManifestProperty $Manifest 'minimal_receiver_sha256')) {
            throw 'NativeInputLifecycleV1 manifest must bind its exact workload matrix, provenance, authored-stream contract, and unconditional execution lock without a receiver artifact'
        }
    }

    foreach ($checkout in @($sourceCheckout, $runnerCheckout)) {
        foreach ($key in @('root', 'top_level', 'git_dir', 'git_common_dir', 'revision', 'tree', 'branch', 'clean')) {
            if ($null -eq (Get-ManifestProperty $checkout $key)) { throw ('PlaybackCoreLifecycle checkout identity omitted ' + $key) }
        }
    }
    foreach ($path in @($outputRoot, $cargoTargetDir)) {
        if (-not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $runnerRoot) -or
            -not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $sourceRoot)) {
            throw 'PlaybackCoreLifecycle outputs must remain outside the runner and source checkouts'
        }
    }
    if ($ExpectedRole -eq 'Baseline' -and
        -not (Test-DispatchM3PathOutside -Path $sourceRoot -RepositoryRoot $runnerRoot)) {
        throw 'PlaybackCoreLifecycle baseline must be a separate detached worktree'
    }
    if ($ExpectedRole -eq 'Candidate' -and $sourceRoot -ne $runnerRoot) {
        throw 'PlaybackCoreLifecycle candidate source must be the exact runner checkout'
    }
    $expectedCargoLockPath = [System.IO.Path]::GetFullPath((Join-Path $sourceRoot $(if ($profile.Version -in @(4, 5)) { 'Cargo.lock' } else { 'rust\Cargo.lock' })))
    if ($profile.Version -eq 3) {
        Assert-PlaybackCoreLifecycleV3LockfileBytes -RepositoryRoot $sourceRoot -SourceRole $ExpectedRole | Out-Null
    }
    if (-not [string]::Equals([System.IO.Path]::GetFullPath($cargoLockPath), $expectedCargoLockPath, [System.StringComparison]::OrdinalIgnoreCase) -or
        -not (Test-Path -LiteralPath $cargoLockPath -PathType Leaf) -or
        (Get-FileSha256 $cargoLockPath) -ne $cargoLockSha256) {
        throw 'PlaybackCoreLifecycle Cargo.lock path or SHA-256 does not match the immutable source checkout'
    }
    if ($RepositoryRoot -and -not (Test-DispatchM3PathOutside -Path $outputRoot -RepositoryRoot $RepositoryRoot)) {
        throw 'PlaybackCoreLifecycle evidence output root must be outside the repository checkout'
    }

    $actualPaths = @($scriptProvenance | ForEach-Object { [string](Get-ManifestProperty $_ 'source_path') })
    if (@($actualPaths | Select-Object -Unique).Count -ne $expectedRunnerPaths.Count -or
        (@(Compare-Object -ReferenceObject $expectedRunnerPaths -DifferenceObject $actualPaths -SyncWindow 0)).Count -ne 0) {
        throw 'PlaybackCoreLifecycle runner script provenance inventory is incomplete or unexpected'
    }
    foreach ($entry in $scriptProvenance) {
        $sourcePath = [string](Get-ManifestProperty $entry 'source_path')
        $evidencePath = [string](Get-ManifestProperty $entry 'evidence_path')
        $sha = [string](Get-ManifestProperty $entry 'sha256')
        if ($sha -notmatch '^[0-9a-f]{64}$' -or
            $evidencePath -ne ('runner-provenance/' + $sourcePath.Replace('/', '\')) -or
            [System.IO.Path]::IsPathRooted($sourcePath) -or $sourcePath -match '(^|[\\/])\.\.([\\/]|$)') {
            throw ('PlaybackCoreLifecycle runner provenance entry is invalid: ' + $sourcePath)
        }
    }
    $builderProvenance = @($scriptProvenance | Where-Object { (Get-ManifestProperty $_ 'source_path') -eq 'scripts/build_dispatch_core_harness.ps1' })
    if ($builderProvenance.Count -ne 1 -or
        [string](Get-ManifestProperty $builderProvenance[0] 'sha256') -ne [string](Get-ManifestProperty $Manifest 'builder_script_sha256')) {
        throw 'PlaybackCoreLifecycle builder hash differs from runner provenance inventory'
    }
    $true
}

function Assert-PlaybackCoreLifecycleRunnerProvenance {
    param(
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] $RunnerIdentity,
        [Parameter(Mandatory)] [string]$RunnerRoot
    )
    $root = Get-DispatchM3PathIdentity $RunnerRoot
    if ([string](Get-ManifestProperty $Manifest 'runner_source_revision') -ne [string]$RunnerIdentity.revision -or
        [string](Get-ManifestProperty $Manifest 'runner_source_tree_sha') -ne [string]$RunnerIdentity.tree -or
        [string](Get-ManifestProperty $Manifest 'runner_source_branch') -ne [string]$RunnerIdentity.branch -or
        [string](Get-ManifestProperty $Manifest 'runner_source_root') -ne $root -or
        [string](Get-ManifestProperty $Manifest 'candidate_lineage_tip_revision') -ne [string]$RunnerIdentity.candidate_lineage_tip_revision -or
        [string](Get-ManifestProperty $Manifest 'candidate_lineage_branch') -ne $RunnerIdentity.candidate_lineage_branch -or
        -not [bool]$RunnerIdentity.clean -or -not [bool]$RunnerIdentity.candidate_lineage_verified) {
        throw 'PlaybackCoreLifecycle manifest runner differs from the clean pushed candidate checkout'
    }
    if ([string](Get-ManifestProperty $Manifest 'qualification_profile') -eq 'PlaybackCoreLifecycleV3' -and
        ([string](Get-ManifestProperty $Manifest 'lineage_anchor_revision') -ne [string]$RunnerIdentity.lineage_anchor_revision -or
            [string](Get-ManifestProperty $Manifest 'baseline_successor_revision') -ne [string]$RunnerIdentity.baseline_successor_revision -or
            [string](Get-ManifestProperty $Manifest 'baseline_successor_tree_sha') -ne [string]$RunnerIdentity.baseline_successor_tree_sha -or
            [string](Get-ManifestProperty $Manifest 'baseline_successor_parent_revision') -ne [string]$RunnerIdentity.baseline_successor_parent_revision -or
            [string](Get-ManifestProperty $Manifest 'baseline_successor_ref') -ne [string]$RunnerIdentity.baseline_successor_ref -or
            [string](Get-ManifestProperty $Manifest 'baseline_successor_lock_sha256') -ne [string]$RunnerIdentity.baseline_successor_lock_sha256)) {
        throw 'PlaybackCoreLifecycleV3 manifest differs from its verified lock-only baseline successor provenance'
    }
    $runnerCheckout = Get-ManifestProperty $Manifest 'runner_source_checkout_identity'
    foreach ($key in @('top_level', 'git_dir', 'git_common_dir')) {
        if ([string](Get-ManifestProperty $runnerCheckout $key) -ne [string](Get-ManifestProperty $RunnerIdentity.checkout $key)) {
            throw ('PlaybackCoreLifecycle runner checkout ' + $key + ' differs from its manifest')
        }
    }
    foreach ($entry in @(Get-ManifestProperty $Manifest 'runner_script_provenance')) {
        $relativePath = [string](Get-ManifestProperty $entry 'source_path')
        $scriptPath = Join-Path $root ($relativePath.Replace('/', '\'))
        if (-not (Test-Path -LiteralPath $scriptPath -PathType Leaf) -or
            (Get-FileSha256 $scriptPath) -ne [string](Get-ManifestProperty $entry 'sha256')) {
            throw ('PlaybackCoreLifecycle runner provenance mismatch: ' + $relativePath)
        }
    }
    $true
}

function Assert-DispatchSessionRedesignM3RunnerProvenance {
    param(
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] $RunnerIdentity,
        [Parameter(Mandatory)] [string]$RunnerRoot
    )
    $profile = Get-DispatchSessionRedesignM3Profile
    $root = Get-DispatchM3PathIdentity $RunnerRoot
    if ([string](Get-ManifestProperty $Manifest 'runner_source_revision') -ne [string]$RunnerIdentity.revision -or
        [string](Get-ManifestProperty $Manifest 'runner_source_tree_sha') -ne [string]$RunnerIdentity.tree -or
        [string](Get-ManifestProperty $Manifest 'runner_source_branch') -ne [string]$RunnerIdentity.branch -or
        [string](Get-ManifestProperty $Manifest 'runner_source_root') -ne $root -or
        [string](Get-ManifestProperty $Manifest 'candidate_lineage_tip_revision') -ne [string]$RunnerIdentity.candidate_lineage_tip_revision -or
        [string](Get-ManifestProperty $Manifest 'candidate_lineage_branch') -ne $profile.CandidateLineageBranch -or
        -not [bool]$RunnerIdentity.clean -or -not [bool]$RunnerIdentity.candidate_lineage_verified) {
        throw 'DispatchSessionRedesignM3 manifest runner identity differs from the clean, pushed candidate branch tip'
    }
    $runnerCheckout = Get-ManifestProperty $Manifest 'runner_source_checkout_identity'
    foreach ($key in @('top_level', 'git_dir', 'git_common_dir')) {
        if ([string](Get-ManifestProperty $runnerCheckout $key) -ne [string](Get-ManifestProperty $RunnerIdentity.checkout $key)) {
            throw ('DispatchSessionRedesignM3 runner checkout ' + $key + ' differs from its manifest')
        }
    }
    foreach ($entry in @(Get-ManifestProperty $Manifest 'runner_script_provenance')) {
        $relativePath = [string](Get-ManifestProperty $entry 'source_path')
        $scriptPath = Join-Path $root ($relativePath.Replace('/', '\'))
        if (-not (Test-Path -LiteralPath $scriptPath -PathType Leaf) -or
            (Get-FileSha256 $scriptPath) -ne [string](Get-ManifestProperty $entry 'sha256')) {
            throw ('DispatchSessionRedesignM3 runner script provenance mismatch: ' + $relativePath)
        }
    }
    $true
}

function Assert-DispatchCleanupM3RunnerProvenance {
    param(
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] $RunnerIdentity,
        [Parameter(Mandatory)] [string]$RunnerRoot
    )
    $root = Get-DispatchM3PathIdentity $RunnerRoot
    if ([string](Get-ManifestProperty $Manifest 'runner_source_revision') -ne [string]$RunnerIdentity.revision -or
        [string](Get-ManifestProperty $Manifest 'runner_source_tree_sha') -ne [string]$RunnerIdentity.tree -or
        [string](Get-ManifestProperty $Manifest 'runner_source_branch') -ne [string]$RunnerIdentity.branch -or
        [string](Get-ManifestProperty $Manifest 'runner_source_root') -ne $root -or
        [string](Get-ManifestProperty $Manifest 'candidate_lineage_tip_revision') -ne [string]$RunnerIdentity.candidate_lineage_tip_revision -or
        [string](Get-ManifestProperty $Manifest 'candidate_lineage_branch') -ne [string]$RunnerIdentity.candidate_lineage_branch -or
        -not [bool]$RunnerIdentity.clean -or -not [bool]$RunnerIdentity.candidate_lineage_verified) {
        throw 'DispatchCleanupM3 manifest runner identity differs from the clean, lineage-verified runner checkout'
    }
    $runnerCheckout = Get-ManifestProperty $Manifest 'runner_source_checkout_identity'
    foreach ($key in @('top_level', 'git_dir', 'git_common_dir')) {
        if ([string](Get-ManifestProperty $runnerCheckout $key) -ne [string](Get-ManifestProperty $RunnerIdentity.checkout $key)) {
            throw ('DispatchCleanupM3 runner checkout ' + $key + ' differs from its manifest')
        }
    }
    foreach ($entry in @(Get-ManifestProperty $Manifest 'runner_script_provenance')) {
        $relativePath = [string](Get-ManifestProperty $entry 'source_path')
        $scriptPath = Join-Path $root ($relativePath.Replace('/', '\'))
        if (-not (Test-Path -LiteralPath $scriptPath -PathType Leaf) -or
            (Get-FileSha256 $scriptPath) -ne [string](Get-ManifestProperty $entry 'sha256')) {
            throw ('DispatchCleanupM3 runner script provenance mismatch: ' + $relativePath)
        }
    }
    $true
}

function Assert-ImmutableHarnessManifestIntegrity {
    param(
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] [string]$ManifestPath
    )

    $manifestFullPath = [System.IO.Path]::GetFullPath($ManifestPath)
    $manifestRoot = [System.IO.Path]::GetDirectoryName($manifestFullPath)
    $expectedManifestPath = [System.IO.Path]::GetFullPath((Join-Path $manifestRoot 'manifest.json'))
    if (-not [string]::Equals($manifestFullPath, $expectedManifestPath, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw 'immutable harness manifest must be named manifest.json in its evidence directory'
    }
    $expectedBinaryPath = [System.IO.Path]::GetFullPath((Join-Path $manifestRoot ([string](Get-ManifestProperty $Manifest 'binary_name'))))
    $actualBinaryPath = [System.IO.Path]::GetFullPath([string](Get-ManifestProperty $Manifest 'binary_path'))
    if (-not [string]::Equals($actualBinaryPath, $expectedBinaryPath, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw 'immutable harness binary path must be the manifest sibling named by binary_name'
    }

    $checksumPath = Join-Path $manifestRoot 'SHA256SUMS.txt'
    if (-not (Test-Path -LiteralPath $checksumPath -PathType Leaf)) { throw 'immutable harness SHA256SUMS.txt is missing' }
    $expected = @{
        'manifest.json' = Get-FileSha256 $manifestFullPath
        ([string](Get-ManifestProperty $Manifest 'binary_name')) = Get-FileSha256 $actualBinaryPath
        'build_dispatch_core_harness.ps1' = Get-FileSha256 (Join-Path $manifestRoot 'build_dispatch_core_harness.ps1')
        'build.log' = Get-FileSha256 (Join-Path $manifestRoot 'build.log')
        'clean.log' = Get-FileSha256 (Join-Path $manifestRoot 'clean.log')
    }
    if ((Get-ManifestProperty $Manifest 'qualification_profile') -eq 'PlaybackCoreLifecycleV4') {
        $minimalReceiverPath = Join-Path $manifestRoot 'lean-receive-only.exe'
        $minimalBuildLogPath = Join-Path $manifestRoot 'minimal-receiver-build.log'
        $declaredMinimalSha = [string](Get-ManifestProperty $Manifest 'minimal_receiver_sha256')
        if (-not (Test-Path -LiteralPath $minimalReceiverPath -PathType Leaf) -or
            -not (Test-Path -LiteralPath $minimalBuildLogPath -PathType Leaf) -or
            $declaredMinimalSha -notmatch '^[0-9a-f]{64}$' -or
            (Get-FileSha256 $minimalReceiverPath) -ne $declaredMinimalSha) {
            throw 'PlaybackCoreLifecycleV4 minimal receiver or build log is missing or differs from its manifest digest'
        }
        $expected['lean-receive-only.exe'] = $declaredMinimalSha
        $expected['minimal-receiver-build.log'] = Get-FileSha256 $minimalBuildLogPath
    }
    if ((Get-ManifestProperty $Manifest 'qualification_profile') -eq 'DispatchCleanupM3') {
        Assert-DispatchCleanupM3ManifestIdentity -Manifest $Manifest -ExpectedRole ([string](Get-ManifestProperty $Manifest 'source_role')) | Out-Null
        $manifestOutputRoot = [System.IO.Path]::GetFullPath([string](Get-ManifestProperty $Manifest 'output_root'))
        if (-not [string]::Equals($manifestOutputRoot, [System.IO.Path]::GetDirectoryName($manifestFullPath), [System.StringComparison]::OrdinalIgnoreCase)) {
            throw 'DispatchCleanupM3 output_root must be the immutable manifest and binary directory'
        }
        foreach ($entry in @(Get-ManifestProperty $Manifest 'runner_script_provenance')) {
            $relativePath = [string](Get-ManifestProperty $entry 'evidence_path')
            $fullProvenancePath = [System.IO.Path]::GetFullPath((Join-Path $manifestRoot ($relativePath.Replace('/', '\'))))
            $provenancePrefix = [System.IO.Path]::GetFullPath((Join-Path $manifestRoot 'runner-provenance')).TrimEnd('\') + '\'
            if (-not $fullProvenancePath.StartsWith($provenancePrefix, [System.StringComparison]::OrdinalIgnoreCase) -or
                -not (Test-Path -LiteralPath $fullProvenancePath -PathType Leaf)) {
                throw ('DispatchCleanupM3 runner provenance file is missing or outside its evidence root: ' + $relativePath)
            }
            $sha = Get-FileSha256 $fullProvenancePath
            if ($sha -ne [string](Get-ManifestProperty $entry 'sha256')) {
                throw ('DispatchCleanupM3 runner provenance hash mismatch: ' + $relativePath)
            }
            $expected[$relativePath.Replace('\', '/')] = $sha
        }
        $runnerRoot = [string](Get-ManifestProperty $Manifest 'runner_source_root')
        $sourceRoot = [string](Get-ManifestProperty $Manifest 'source_root')
        foreach ($path in @($manifestRoot, $actualBinaryPath, (Join-Path $manifestRoot 'build.log'), (Join-Path $manifestRoot 'clean.log'))) {
            if (-not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $runnerRoot)) {
                throw 'DispatchCleanupM3 immutable evidence files must be outside the runner checkout'
            }
            if (-not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $sourceRoot)) {
                throw 'DispatchCleanupM3 immutable evidence files must be outside the source checkout'
            }
        }
    }
    if ((Get-ManifestProperty $Manifest 'qualification_profile') -eq 'DispatchSessionRedesignM3') {
        Assert-DispatchSessionRedesignM3ManifestIdentity -Manifest $Manifest -ExpectedRole ([string](Get-ManifestProperty $Manifest 'source_role')) | Out-Null
        $manifestOutputRoot = [System.IO.Path]::GetFullPath([string](Get-ManifestProperty $Manifest 'output_root'))
        if (-not [string]::Equals($manifestOutputRoot, [System.IO.Path]::GetDirectoryName($manifestFullPath), [System.StringComparison]::OrdinalIgnoreCase)) {
            throw 'DispatchSessionRedesignM3 output_root must be the immutable manifest and binary directory'
        }
        foreach ($entry in @(Get-ManifestProperty $Manifest 'runner_script_provenance')) {
            $relativePath = [string](Get-ManifestProperty $entry 'evidence_path')
            $fullProvenancePath = [System.IO.Path]::GetFullPath((Join-Path $manifestRoot ($relativePath.Replace('/', '\'))))
            $provenancePrefix = [System.IO.Path]::GetFullPath((Join-Path $manifestRoot 'runner-provenance')).TrimEnd('\') + '\'
            if (-not $fullProvenancePath.StartsWith($provenancePrefix, [System.StringComparison]::OrdinalIgnoreCase) -or
                -not (Test-Path -LiteralPath $fullProvenancePath -PathType Leaf)) {
                throw ('DispatchSessionRedesignM3 runner provenance file is missing or outside its evidence root: ' + $relativePath)
            }
            $sha = Get-FileSha256 $fullProvenancePath
            if ($sha -ne [string](Get-ManifestProperty $entry 'sha256')) {
                throw ('DispatchSessionRedesignM3 runner provenance hash mismatch: ' + $relativePath)
            }
            $expected[$relativePath.Replace('\', '/')] = $sha
        }
        $runnerRoot = [string](Get-ManifestProperty $Manifest 'runner_source_root')
        $sourceRoot = [string](Get-ManifestProperty $Manifest 'source_root')
        foreach ($path in @($manifestRoot, $actualBinaryPath, (Join-Path $manifestRoot 'build.log'), (Join-Path $manifestRoot 'clean.log'))) {
            if (-not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $runnerRoot)) {
                throw 'DispatchSessionRedesignM3 immutable evidence files must be outside the runner checkout'
            }
            if (-not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $sourceRoot)) {
                throw 'DispatchSessionRedesignM3 immutable evidence files must be outside the source checkout'
            }
        }
    }
    if ((Get-ManifestProperty $Manifest 'qualification_profile') -in @('PlaybackCoreLifecycle', 'PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3', 'PlaybackCoreLifecycleV4', 'NativeInputLifecycleV1')) {
        Assert-PlaybackCoreLifecycleManifestIdentity -Manifest $Manifest -ExpectedRole ([string](Get-ManifestProperty $Manifest 'source_role')) | Out-Null
        $manifestOutputRoot = [System.IO.Path]::GetFullPath([string](Get-ManifestProperty $Manifest 'output_root'))
        if (-not [string]::Equals($manifestOutputRoot, [System.IO.Path]::GetDirectoryName($manifestFullPath), [System.StringComparison]::OrdinalIgnoreCase)) {
            throw 'PlaybackCoreLifecycle output_root must be the immutable manifest and binary directory'
        }
        foreach ($entry in @(Get-ManifestProperty $Manifest 'runner_script_provenance')) {
            $relativePath = [string](Get-ManifestProperty $entry 'evidence_path')
            $fullProvenancePath = [System.IO.Path]::GetFullPath((Join-Path $manifestRoot ($relativePath.Replace('/', '\'))))
            $provenancePrefix = [System.IO.Path]::GetFullPath((Join-Path $manifestRoot 'runner-provenance')).TrimEnd('\') + '\'
            if (-not $fullProvenancePath.StartsWith($provenancePrefix, [System.StringComparison]::OrdinalIgnoreCase) -or
                -not (Test-Path -LiteralPath $fullProvenancePath -PathType Leaf)) {
                throw ('PlaybackCoreLifecycle runner provenance is missing or outside its evidence root: ' + $relativePath)
            }
            $sha = Get-FileSha256 $fullProvenancePath
            if ($sha -ne [string](Get-ManifestProperty $entry 'sha256')) {
                throw ('PlaybackCoreLifecycle runner provenance hash mismatch: ' + $relativePath)
            }
            $expected[$relativePath.Replace('\', '/')] = $sha
        }
        $runnerRoot = [string](Get-ManifestProperty $Manifest 'runner_source_root')
        $sourceRoot = [string](Get-ManifestProperty $Manifest 'source_root')
        foreach ($path in @($manifestRoot, $actualBinaryPath, (Join-Path $manifestRoot 'build.log'), (Join-Path $manifestRoot 'clean.log'))) {
            if (-not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $runnerRoot) -or
                -not (Test-DispatchM3PathOutside -Path $path -RepositoryRoot $sourceRoot)) {
                throw 'PlaybackCoreLifecycle immutable evidence must remain outside runner and source checkouts'
            }
        }
    }
    if ((Get-FileSha256 (Join-Path $manifestRoot 'build_dispatch_core_harness.ps1')) -ne
        [string](Get-ManifestProperty $Manifest 'builder_script_sha256')) {
        throw 'immutable harness builder copy does not match its manifest source hash'
    }
    $actual = @{}
    foreach ($line in Get-Content -LiteralPath $checksumPath) {
        if ($line -notmatch '^([0-9a-f]{64})  (.+)$') { throw 'immutable harness checksum file contains an invalid row' }
        $name = $Matches[2]
        if ($actual.ContainsKey($name)) { throw ('immutable harness checksum file repeats ' + $name) }
        $actual[$name] = $Matches[1]
    }
    if ($actual.Count -ne $expected.Count) { throw 'immutable harness checksum inventory is incomplete or contains unexpected files' }
    foreach ($name in $expected.Keys) {
        if (-not $actual.ContainsKey($name) -or $actual[$name] -ne $expected[$name]) {
            throw ('immutable harness checksum mismatch for ' + $name)
        }
    }
    if ((Get-FileSha256 $actualBinaryPath) -ne [string](Get-ManifestProperty $Manifest 'binary_sha256')) {
        throw 'immutable harness binary hash differs from manifest binary_sha256'
    }
    $true
}

function Resolve-OutsideRepositoryFile {
    param([string]$Path, [string]$RepositoryRoot, [string]$Label)
    if ([string]::IsNullOrWhiteSpace($Path) -or -not [System.IO.Path]::IsPathRooted($Path)) {
        throw ($Label + ' must be an absolute path')
    }
    $fullPath = [System.IO.Path]::GetFullPath($Path)
    $rootPrefix = [System.IO.Path]::GetFullPath($RepositoryRoot).TrimEnd('\') + '\'
    if ($fullPath.StartsWith($rootPrefix, [System.StringComparison]::OrdinalIgnoreCase) -or
        [string]::Equals($fullPath.TrimEnd('\'), $rootPrefix.TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase)) {
        throw ($Label + ' must remain outside the source checkout')
    }
    if (-not (Test-Path -LiteralPath $fullPath -PathType Leaf)) {
        throw ($Label + ' is missing')
    }
    $fullPath
}

function Assert-C1TimedControlProvenance {
    param(
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [ValidateSet('candidate', 'control', 'case-runner')] [string]$Role,
        [switch]$AllowHistoricalControl
    )

    $controlKind = Get-ManifestProperty $Manifest 'control_kind'
    if ($null -eq $controlKind) { return $false }
    if ($controlKind -ne 'c1-timed-harness-overlay') {
        throw 'unsupported immutable harness control_kind'
    }
    if ($Role -eq 'candidate') { throw 'C1-TIMED overlay manifests are accepted only as controls' }
    if ($Role -eq 'case-runner' -and -not $AllowHistoricalControl) {
        throw 'C1-TIMED requires the explicit historical-control invocation'
    }

    $requiredIdentity = @{
        control_label = 'C1-TIMED'
        source_revision = $script:c1SourceRevision
        source_tree_sha = $script:c1SourceTree
        source_branch = 'perf/dispatch-core-20261109'
        base_source_revision = $script:c1SourceRevision
        base_source_tree_sha = $script:c1SourceTree
        source_path_allowlist = @($script:c1AllowedSourcePath)
    }
    foreach ($entry in $requiredIdentity.GetEnumerator()) {
        $actual = Get-ManifestProperty $Manifest $entry.Key
        if ($entry.Key -eq 'source_path_allowlist') {
            if (@($actual).Count -ne 1 -or @($actual)[0] -ne $script:c1AllowedSourcePath) {
                throw 'C1-TIMED source path allowlist must contain only the acceptance harness'
            }
        } elseif ($actual -ne $entry.Value) {
            throw ('C1-TIMED manifest has invalid ' + $entry.Key)
        }
    }
    if ([bool](Get-ManifestProperty $Manifest 'source_tree_clean') -or
        -not [bool](Get-ManifestProperty $Manifest 'derived_source_tree_clean') -or
        -not [bool](Get-ManifestProperty $Manifest 'clean_build') -or
        -not [bool](Get-ManifestProperty $Manifest 'control_timing_eligible') -or
        [bool](Get-ManifestProperty $Manifest 'control_os_termination_qualified') -or
        [bool](Get-ManifestProperty $Manifest 'c0_timing_eligible')) {
        throw 'C1-TIMED source cleanliness, build, or limited-coverage identity is invalid'
    }

    $archivePath = Resolve-OutsideRepositoryFile (Get-ManifestProperty $Manifest 'base_source_archive_path') $RepositoryRoot 'C1-TIMED base source archive'
    $patchPath = Resolve-OutsideRepositoryFile (Get-ManifestProperty $Manifest 'overlay_patch_path') $RepositoryRoot 'C1-TIMED overlay patch'
    $baseFilePath = Resolve-OutsideRepositoryFile (Get-ManifestProperty $Manifest 'base_source_file_path') $RepositoryRoot 'C1-TIMED base harness source'
    $derivedFilePath = Resolve-OutsideRepositoryFile (Get-ManifestProperty $Manifest 'derived_source_file_path') $RepositoryRoot 'C1-TIMED derived harness source'
    $changesPath = Resolve-OutsideRepositoryFile (Get-ManifestProperty $Manifest 'source_changes_path') $RepositoryRoot 'C1-TIMED source change list'
    $inventoryPath = Resolve-OutsideRepositoryFile (Get-ManifestProperty $Manifest 'derived_source_inventory_path') $RepositoryRoot 'C1-TIMED derived source inventory'

    $expectedHashes = @(
        @{ Name = 'base_source_archive_sha256'; Path = $archivePath },
        @{ Name = 'overlay_sha256'; Path = $patchPath },
        @{ Name = 'base_source_file_sha256'; Path = $baseFilePath },
        @{ Name = 'derived_source_file_sha256'; Path = $derivedFilePath },
        @{ Name = 'source_changes_sha256'; Path = $changesPath },
        @{ Name = 'derived_source_inventory_sha256'; Path = $inventoryPath }
    )
    foreach ($entry in $expectedHashes) {
        $expected = [string](Get-ManifestProperty $Manifest $entry.Name)
        if ($expected -notmatch '^[0-9a-f]{64}$' -or (Get-FileSha256 $entry.Path) -ne $expected) {
            throw ('C1-TIMED ' + $entry.Name + ' is missing or mismatched')
        }
    }

    if ((Get-ManifestProperty $Manifest 'base_source_archive_sha256') -ne $script:c1ArchiveSha256 -or
        (Get-ManifestProperty $Manifest 'overlay_sha256') -ne $script:c1OverlaySha256 -or
        (Get-ManifestProperty $Manifest 'derived_source_file_sha256') -ne $script:c1DerivedSourceSha256 -or
        (Get-ManifestProperty $Manifest 'source_changes_sha256') -ne $script:c1ChangesSha256 -or
        (Get-ManifestProperty $Manifest 'derived_source_inventory_sha256') -ne $script:c1InventorySha256) {
        throw 'C1-TIMED archive, overlay, derived source, or source inventory differs from the approved control'
    }
    $baseBlob = (& git -C $RepositoryRoot rev-parse ($script:c1SourceRevision + ':' + $script:c1AllowedSourcePath)).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve the frozen C0 harness source blob' }
    $providedBaseBlob = (& git -C $RepositoryRoot hash-object -- $baseFilePath).Trim()
    if ($LASTEXITCODE -ne 0 -or $providedBaseBlob -ne $baseBlob) {
        throw 'C1-TIMED base harness source does not match the frozen C0 A1 blob'
    }

    $patchText = [System.IO.File]::ReadAllText($patchPath)
    $patchHeaders = [regex]::Matches($patchText, '(?m)^diff --git a/(.+?) b/(.+?)$')
    if ($patchHeaders.Count -ne 1 -or
        $patchHeaders[0].Groups[1].Value -ne $script:c1AllowedSourcePath -or
        $patchHeaders[0].Groups[2].Value -ne $script:c1AllowedSourcePath -or
        -not $patchText.Contains('needs_supervisor_progress_heartbeat(args.scenario, args.sample_seconds)')) {
        throw 'C1-TIMED overlay must be a single-file timed-heartbeat patch'
    }
    $changedPaths = @(Get-Content -LiteralPath $changesPath | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    if ($changedPaths.Count -ne 1 -or $changedPaths[0] -ne $script:c1AllowedSourcePath) {
        throw 'C1-TIMED derived source changed paths exceed the allowlist'
    }
    $derivedText = [System.IO.File]::ReadAllText($derivedFilePath)
    if (-not $derivedText.Contains('needs_supervisor_progress_heartbeat(args.scenario, args.sample_seconds)')) {
        throw 'C1-TIMED derived harness source does not contain the declared heartbeat patch'
    }

    $true
}

Export-ModuleMember -Function Get-ManifestProperty, Assert-C1TimedControlProvenance, Assert-FrameSnapshotManifestIdentity, Assert-DispatchCleanupM3ManifestIdentity, Assert-DispatchCleanupM3RunnerProvenance, Assert-DispatchSessionRedesignM3ManifestIdentity, Assert-DispatchSessionRedesignM3RunnerProvenance, Assert-PlaybackCoreLifecycleManifestIdentity, Assert-PlaybackCoreLifecycleRunnerProvenance, Assert-ImmutableHarnessManifestIntegrity
