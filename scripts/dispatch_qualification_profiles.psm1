function Get-DispatchSessionRedesignM3Profile {
    $safetyCases = @(
        [pscustomobject]@{ Id = 'focus-loss'; Scenario = 'focus-loss'; Workload = 'safety-smoke'; Load = 'Quiet'; GameFps = 60; TimingMarginUs = 500; SampleSeconds = 0 },
        [pscustomobject]@{ Id = 'stop-cleanup'; Scenario = 'stop-cleanup'; Workload = 'safety-smoke'; Load = 'Quiet'; GameFps = 60; TimingMarginUs = 500; SampleSeconds = 0 },
        [pscustomobject]@{ Id = 'pause-resume'; Scenario = 'pause-resume'; Workload = 'safety-smoke'; Load = 'Quiet'; GameFps = 60; TimingMarginUs = 500; SampleSeconds = 0 },
        [pscustomobject]@{ Id = 'owner-process-termination'; Scenario = 'owner-process-termination'; Workload = 'safety-smoke'; Load = 'Quiet'; GameFps = 60; TimingMarginUs = 500; SampleSeconds = 0 },
        [pscustomobject]@{ Id = 'target-hwnd-change'; Scenario = 'target-hwnd-change'; Workload = 'safety-smoke'; Load = 'Quiet'; GameFps = 60; TimingMarginUs = 500; SampleSeconds = 0 },
        [pscustomobject]@{ Id = 'near-minimum-retrigger@60'; Scenario = 'near-minimum-retrigger'; Workload = 'near-minimum-retrigger'; Load = 'Quiet'; GameFps = 60; TimingMarginUs = 500; SampleSeconds = 0 },
        [pscustomobject]@{ Id = 'near-minimum-retrigger@120'; Scenario = 'near-minimum-retrigger'; Workload = 'near-minimum-retrigger'; Load = 'Quiet'; GameFps = 120; TimingMarginUs = 500; SampleSeconds = 0 }
    )
    [pscustomobject]@{
        Name = 'DispatchSessionRedesignM3'
        WorkloadVersion = 'dispatch-session-redesign-m3-v1'
        HarnessManifestSchemaVersion = 2
        BaselineRevision = 'd0f65e7c412041a6d502f81f469872198db7adc5'
        BaselineTree = '19aae9e41bc667a2f991001ed105b6ffdebb8bc6'
        CandidateLineageBranch = 'refactor/dispatch-session-redesign'
        Target = 'x86_64-pc-windows-msvc'
        CargoProfile = 'dist'
        RequiredFeatures = @('real-input-acceptance')
        RustVersion = '1.99.1'
        CargoVersion = '1.99.1'
        ObserverMode = 'SchedulerQueuedV3Compat3'
        ObserverVersion = 'scheduler-receiveonly-queue-v3-compat3'
        ObserverSchemaVersion = 3
        ObserverEventSchemaVersion = 3
        PerformanceTimingMarginUs = 500
        SafetyTimingMarginUs = 500
        CanaryCase = [pscustomobject]@{ Id = 'canonical-single'; Scenario = 'canonical-single'; Workload = 'canonical-single'; Load = 'Quiet'; GameFps = 60; TimingMarginUs = 500; SampleSeconds = 0 }
        SafetyCases = $safetyCases
        SafetyScenarios = @($safetyCases | ForEach-Object { $_.Id })
        PerformanceCase = [pscustomobject]@{ Scenario = 'mixed-up-down'; Workload = 'mixed-up-down'; LoadCells = @('Quiet', 'Contention'); GameFps = 60; TimingMarginUs = 500; PairCount = 6; SampleSeconds = 15; PairOrder = 'AB/BA alternating' }
        RunnerProvenancePaths = @(
            'scripts/build_dispatch_core_harness.ps1',
            'scripts/dispatch_harness_manifest.psm1',
            'scripts/dispatch_qualification_profiles.psm1',
            'scripts/qualify_dispatch_core.ps1',
            'scripts/run_native_acceptance_case.ps1',
            'scripts/dispatch_qualification_report.psm1',
            'scripts/dispatch_qualification_orchestration.psm1',
            'scripts/dispatch_pair_screen.psm1',
            'scripts/native_acceptance_sink.ps1',
            'scripts/test_qualify_dispatch_core_contracts.ps1',
            'docs/playback-verification.md'
        )
    }
}

function Get-PlaybackCoreLifecycleProfile {
    param([ValidateSet(1, 2, 3, 4, 5)] [int]$Version = 1)
    $performanceWorkloads = @(
        'mixed-up-down',
        'dense-alternating',
        'canonical-max-chord',
        'near-minimum-retrigger',
        'long-idle'
    )
    $safetyScenarios = @(
        'focus-loss',
        'owner-mismatch',
        'owner-process-termination',
        'pause-resume',
        'suspend-resume',
        'stop-cleanup',
        'skip-cleanup',
        'supervisor-lease-expiry'
    )
    if ($Version -ge 2) { $safetyScenarios += @('short-up-gap-stress', 'pause-resume-active-cleanup') }
    if ($Version -eq 4) {
        $safetyScenarios = @(
            'canonical-single', 'canonical-chord', 'canonical-max-chord', 'dense-alternating', 'mixed-up-down', 'short-up-gap-stress',
            'focus-return-no-resume', 'focus-loss-background-resume', 'owner-mismatch', 'owner-query-failure',
            'owner-process-termination', 'preflight-user-held', 'target-hwnd-change', 'pause-resume', 'pause-resume-active-cleanup', 'suspend-resume', 'stop-cleanup',
            'skip-cleanup', 'cleanup-full-release', 'supervisor-lease-expiry', 'modifier-held-final-boundary',
            'modifier-held-after-owned', 'ambiguous-packet'
        )
    }
    if ($Version -eq 5) {
        $performanceWorkloads = @('chord-width-pilot-v1')
        $safetyScenarios = @(
            'focus-loss', 'focus-return-no-resume', 'pause-resume-active-cleanup',
            'stop-cleanup', 'skip-cleanup', 'cleanup-full-release',
            'supervisor-lease-expiry'
        )
    }
    $runnerProvenancePaths = @(
        'scripts/build_dispatch_core_harness.ps1',
        'scripts/dispatch_harness_manifest.psm1',
        'scripts/dispatch_qualification_profiles.psm1',
        'scripts/qualify_dispatch_core.ps1',
        'scripts/run_native_acceptance_case.ps1',
        'scripts/dispatch_qualification_report.psm1',
        'scripts/dispatch_qualification_orchestration.psm1',
        'scripts/dispatch_pair_screen.psm1',
        'scripts/native_acceptance_sink.ps1',
        'scripts/lib/playback_core_lifecycle_collector.psm1',
        'scripts/test_qualify_dispatch_core_contracts.ps1',
        'docs/playback-verification.md'
    )
    if ($Version -eq 4) {
        $runnerProvenancePaths += @(
            'scripts/prepare_lean_playback_wp4a_v1.ps1',
            'scripts/fixtures/lean-native-playback-wp4a-v1.json',
            'docs/evidence/lean-native-playback/wp4a.md'
        )
    }
    if ($Version -eq 5) {
        $runnerProvenancePaths += @(
            'crates/sky_player/src/bin/acceptance/benchmark_schedule_tests.rs',
            'crates/sky_player/src/bin/acceptance/scenarios.rs'
        )
    }
    [pscustomobject]@{
        Version = $Version
        Name = switch ($Version) { 1 { 'PlaybackCoreLifecycle' } 2 { 'PlaybackCoreLifecycleV2' } 3 { 'PlaybackCoreLifecycleV3' } 4 { 'PlaybackCoreLifecycleV4' } 5 { 'NativeInputLifecycleV1' } }
        WorkloadVersion = switch ($Version) { 1 { 'playback-core-lifecycle-v1' } 2 { 'playback-core-lifecycle-v2' } 3 { 'playback-core-lifecycle-v3-cookie-0183-v1' } 4 { 'lean-native-playback-wp4-explicit-resume-v1' } 5 { 'native-input-lifecycle-v1' } }
        HarnessManifestSchemaVersion = if ($Version -eq 4) { 5 } elseif ($Version -eq 5) { 6 } else { $Version }
        BaselineRevision = switch ($Version) { 1 { '2544daa13eb23fdf03bd922e65b96fcffaba421c' } 2 { '1d00c3b71fbf1f94003865bad6c4eba6d8dcd902' } 3 { '4bc4a8409d3250da012be6e92f6681e721c17f3a' } 4 { '7eacf87d01220a11efec14bc22fcd0bd652c99bb' } 5 { '84f58605f4ac5fe036f51e57951f26ef571ed282' } }
        BaselineTree = switch ($Version) { 1 { '155882714df131ddc9b9985133a1f0611736b7cd' } 2 { '25a20291b9cf84b1283804f451b33e3c4605507c' } 3 { '8e2ce7c115458d95b9e13aa144b3d6cc16c083a4' } 4 { '2d4e5868f606b14a0424ce9f9a224f95353e184b' } 5 { '2fe9fe3473f18936bb6497005f53e11201018dd2' } }
        BaselineCargoLockSha256 = if ($Version -eq 5) { '353efa596b45926e2642ce5359a7bb79bbae231d6463ee1f8ec6bdac48ec0ead' } else { $null }
        LineageAnchorRevision = if ($Version -eq 3) { '1d00c3b71fbf1f94003865bad6c4eba6d8dcd902' } else { $null }
        BaselineSuccessorRevision = if ($Version -eq 3) { '4bc4a8409d3250da012be6e92f6681e721c17f3a' } else { $null }
        BaselineSuccessorTree = if ($Version -eq 3) { '8e2ce7c115458d95b9e13aa144b3d6cc16c083a4' } else { $null }
        BaselineSuccessorParentRevision = if ($Version -eq 3) { '1d00c3b71fbf1f94003865bad6c4eba6d8dcd902' } else { $null }
        BaselineSuccessorRef = if ($Version -eq 3) { 'refs/heads/qualification/playback-core-lifecycle-v3-baseline' } else { $null }
        BaselineSuccessorLockSha256 = if ($Version -eq 3) { 'baaf6e57419a1f28d9a880d655a48863676fe2fe0ddcd9a1467153912af13b68' } else { $null }
        AuthoredPrefixParityContract = if ($Version -ge 2) { 'timestamp-kind-scan-mask-v1' } else { $null }
        AuthoredStreamParityContract = if ($Version -eq 5) { 'chord-width-pilot-v1-geometry-digest-v1' } else { $null }
        CandidateLineageBranch = if ($Version -eq 1) { 'refactor/playback-core-lifecycle' } elseif ($Version -eq 4) { 'refactor/lean-native-playback-core' } elseif ($Version -eq 5) { 'refactor/native-input-lifecycle-reliability' } else { 'refactor/playback-remove-release-gap' }
        Target = 'x86_64-pc-windows-msvc'
        CargoProfile = 'dist'
        RequiredFeatures = if ($Version -eq 4) { @('real-input-acceptance', 'playback-core-lifecycle-v4-entry') } else { @('real-input-acceptance') }
        RustVersion = '1.99.1'
        CargoVersion = '1.99.1'
        ObserverMode = 'SchedulerQueuedV3Compat3'
        ObserverVersion = 'scheduler-receiveonly-queue-v3-compat3'
        ObserverSchemaVersion = 3
        ObserverEventSchemaVersion = 3
        PerformanceTimingMarginUs = 500
        SafetyTimingMarginUs = 500
        PairCount = if ($Version -eq 4) { 3 } else { 6 }
        SampleSeconds = 15
        PairOrder = if ($Version -eq 4) { 'counterbalanced width blocks: 1,5,15 / 5,15,1 / 15,1,5; 3 independent runs per width' } else { 'AB/BA alternating' }
        LoadCells = if ($Version -eq 4) { @('Quiet') } else { @('Quiet', 'Contention') }
        PerformanceWorkloads = if ($Version -in @(4, 5)) { ,@('chord-width-pilot-v1') } else { $performanceWorkloads }
        CharacterizationWidths = if ($Version -in @(4, 5)) { @(1, 5, 15) } else { @() }
        CharacterizationRunsPerWidth = if ($Version -eq 4) { 3 } else { 0 }
        CharacterizationPairsPerWidthLoadCell = if ($Version -eq 5) { 6 } else { 0 }
        CharacterizationWidthOrder = if ($Version -eq 4) { @('1,5,15', '5,15,1', '15,1,5') } elseif ($Version -eq 5) { ,@('AB/BA alternating; six pairs per width and load cell') } else { @() }
        CharacterizationOnsetCount = if ($Version -in @(4, 5)) { 150 } else { 0 }
        CharacterizationCadenceUs = if ($Version -in @(4, 5)) { 100000 } else { 0 }
        TimingObserverForQualification = $true
        TimingReceiver = if ($Version -eq 4) { 'lean-receive-only-v1' } else { $null }
        PreflightOnly = ($Version -in @(4, 5))
        SafetyScenarios = $safetyScenarios
        Statistics = @('p50', 'p95', 'p99', 'max')
        Metrics = @(
            'eligible-to-pre-call-us',
            'wait-to-pre-call-us',
            'pre-call-to-completion-us',
            'stop-to-worker-release-verified-us',
            'worker-cpu-us',
            'worker-spin-us',
            'raw-up-syscall-count',
            'worker-joined-to-next-playback-start-us'
        )
        TargetIdentity = [ordered]@{
            target_class = 'project-owned-non-game-receive-only'
            target_name = 'Sky Auto Player — Native Acceptance Sink'
            game_target = $false
            capture_status = 'NOT_RUN'
            required_at_run = 'owner-approved exact project-owned ReceiveOnly HWND, PID, and retained process identity'
        }
        RunnerProvenancePaths = $runnerProvenancePaths
    }
}

function Get-PlaybackCoreLifecycleProfileForName {
    param([Parameter(Mandatory)] [ValidateSet('PlaybackCoreLifecycle', 'PlaybackCoreLifecycleV2', 'PlaybackCoreLifecycleV3', 'PlaybackCoreLifecycleV4', 'NativeInputLifecycleV1')] [string]$Name)
    $version = switch ($Name) { 'PlaybackCoreLifecycle' { 1 } 'PlaybackCoreLifecycleV2' { 2 } 'PlaybackCoreLifecycleV3' { 3 } 'PlaybackCoreLifecycleV4' { 4 } 'NativeInputLifecycleV1' { 5 } }
    Get-PlaybackCoreLifecycleProfile -Version $version
}

function Get-DispatchCleanupM3Profile {
    [pscustomobject]@{
        Name = 'DispatchCleanupM3'
        WorkloadVersion = 'dispatch-runtime-cleanup-m3-v1'
        BaselineRevision = '2277ac34a21a57a8d5ec313bba55ad78fc60794f'
        BaselineTree = '9a8637129dbb7a05be4f9386da188413b45f9774'
        CandidateRevision = '74c2b2618af50881f15eacd27ab722d316954743'
        CandidateTree = '902c772442706b326e020db6d36daedd60632b02'
        CandidateLineageBranch = 'refactor/dispatch-runtime-cleanup'
        Target = 'x86_64-pc-windows-msvc'
        CargoProfile = 'dist'
        RequiredFeatures = @('real-input-acceptance')
        RustVersion = '1.99.1'
        CargoVersion = '1.99.1'
        ObserverMode = 'SchedulerQueuedV3Compat3'
        ObserverVersion = 'scheduler-receiveonly-queue-v3-compat3'
        ObserverSchemaVersion = 3
        ObserverEventSchemaVersion = 3
        PerformanceTimingMarginUs = 0
        SafetyTimingMarginUs = 500
        RunnerProvenancePaths = @(
            'scripts/build_dispatch_core_harness.ps1',
            'scripts/dispatch_harness_manifest.psm1',
            'scripts/dispatch_qualification_profiles.psm1',
            'scripts/qualify_dispatch_core.ps1',
            'scripts/run_native_acceptance_case.ps1',
            'scripts/dispatch_qualification_report.psm1',
            'scripts/dispatch_pair_screen.psm1',
            'scripts/native_acceptance_sink.ps1',
            'scripts/test_qualify_dispatch_core_contracts.ps1',
            'docs/playback-verification.md'
        )
    }
}

function Get-DispatchM3PathIdentity {
    param([Parameter(Mandatory)] [string]$Path)
    [System.IO.Path]::GetFullPath($Path).TrimEnd([System.IO.Path]::DirectorySeparatorChar, [System.IO.Path]::AltDirectorySeparatorChar)
}

function Test-DispatchM3PathOutside {
    param([Parameter(Mandatory)] [string]$Path, [Parameter(Mandatory)] [string]$RepositoryRoot)
    $fullPath = Get-DispatchM3PathIdentity $Path
    $fullRoot = Get-DispatchM3PathIdentity $RepositoryRoot
    -not ([string]::Equals($fullPath, $fullRoot, [System.StringComparison]::OrdinalIgnoreCase) -or
        $fullPath.StartsWith($fullRoot + [System.IO.Path]::DirectorySeparatorChar, [System.StringComparison]::OrdinalIgnoreCase))
}

function Get-DispatchM3GitCheckoutIdentity {
    param([Parameter(Mandatory)] [string]$Path)
    $fullPath = Get-DispatchM3PathIdentity $Path
    $revision = (& git -C $fullPath rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve checkout HEAD' }
    $tree = (& git -C $fullPath rev-parse 'HEAD^{tree}').Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve checkout tree' }
    $branch = ((& git -C $fullPath branch --show-current) -join '').Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve checkout branch' }
    $topLevel = (& git -C $fullPath rev-parse --show-toplevel).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve checkout top level' }
    # Git may canonicalize a worktree path differently from the caller (for
    # example, when TEMP uses a short 8.3 path). Use Git's checkout root for
    # both identity fields so clean source manifests have one stable path.
    $fullPath = Get-DispatchM3PathIdentity $topLevel
    $gitDirOutput = (& git -C $fullPath rev-parse --git-dir).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve checkout git directory' }
    $commonDirOutput = (& git -C $fullPath rev-parse --git-common-dir).Trim()
    if ($LASTEXITCODE -ne 0) { throw 'could not resolve checkout common git directory' }
    $gitDir = if ([System.IO.Path]::IsPathRooted($gitDirOutput)) { Get-DispatchM3PathIdentity $gitDirOutput } else { Get-DispatchM3PathIdentity (Join-Path $fullPath $gitDirOutput) }
    $commonDir = if ([System.IO.Path]::IsPathRooted($commonDirOutput)) { Get-DispatchM3PathIdentity $commonDirOutput } else { Get-DispatchM3PathIdentity (Join-Path $fullPath $commonDirOutput) }
    $changes = (& git -C $fullPath status --porcelain --untracked-files=all) -join ''
    if ($LASTEXITCODE -ne 0) { throw 'could not verify checkout cleanliness' }
    [pscustomobject]@{
        root = $fullPath
        revision = $revision
        tree = $tree
        branch = $branch
        clean = [string]::IsNullOrWhiteSpace($changes)
        checkout = [ordered]@{
            top_level = Get-DispatchM3PathIdentity $topLevel
            git_dir = $gitDir
            git_common_dir = $commonDir
        }
    }
}

function Assert-DispatchCleanupM3SourceCheckout {
    param(
        [Parameter(Mandatory)] [string]$SourceRoot,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$SourceRole,
        [Parameter(Mandatory)] [string]$RunnerRoot
    )
    $profile = Get-DispatchCleanupM3Profile
    $identity = Get-DispatchM3GitCheckoutIdentity $SourceRoot
    $expectedRevision = if ($SourceRole -eq 'Baseline') { $profile.BaselineRevision } else { $profile.CandidateRevision }
    $expectedTree = if ($SourceRole -eq 'Baseline') { $profile.BaselineTree } else { $profile.CandidateTree }
    $runnerIdentity = Get-DispatchM3GitCheckoutIdentity $RunnerRoot
    if (-not $identity.clean -or $identity.revision -ne $expectedRevision -or $identity.tree -ne $expectedTree -or
        -not [string]::IsNullOrWhiteSpace($identity.branch) -or $identity.checkout.top_level -ne $identity.root -or
        $identity.checkout.git_common_dir -ne $runnerIdentity.checkout.git_common_dir -or
        -not (Test-DispatchM3PathOutside -Path $identity.root -RepositoryRoot $RunnerRoot)) {
        throw ('DispatchCleanupM3 ' + $SourceRole + ' must be a clean detached worktree at its exact pinned SHA/tree outside the runner checkout')
    }
    if (-not (Test-Path -LiteralPath (Join-Path $identity.root 'rust\Cargo.toml') -PathType Leaf)) {
        throw ('DispatchCleanupM3 ' + $SourceRole + ' source root is missing the Rust workspace')
    }
    $identity
}

function Get-DispatchCleanupM3RunnerIdentity {
    param([Parameter(Mandatory)] [string]$RunnerRoot)
    $profile = Get-DispatchCleanupM3Profile
    $identity = Get-DispatchM3GitCheckoutIdentity $RunnerRoot
    if (-not $identity.clean -or $identity.checkout.top_level -ne $identity.root -or
        $identity.branch -ne $profile.CandidateLineageBranch) {
        throw 'DispatchCleanupM3 runner must be a clean checkout on refactor/dispatch-runtime-cleanup'
    }
    $remoteLine = @(& git -C $identity.root ls-remote origin ('refs/heads/' + $profile.CandidateLineageBranch) 2>&1)
    $remoteExit = $LASTEXITCODE
    if ($remoteExit -ne 0) { throw ('could not verify DispatchCleanupM3 runner lineage against origin: ' + ($remoteLine -join ' ')) }
    $remoteRows = @($remoteLine | ForEach-Object { [string]$_ } | Where-Object { $_ -match '^([0-9a-f]{40})\s+refs/heads/refactor/dispatch-runtime-cleanup$' })
    if ($remoteRows.Count -ne 1) { throw 'origin does not advertise exactly one refactor/dispatch-runtime-cleanup tip' }
    $lineageTip = [regex]::Match($remoteRows[0], '^([0-9a-f]{40})').Groups[1].Value
    if ($identity.revision -ne $lineageTip) { throw 'runner checkout must match the pushed branch tip before M3 manifest build or qualification' }
    & git -C $identity.root cat-file -e ($profile.CandidateRevision + '^{commit}')
    if ($LASTEXITCODE -ne 0) { throw 'accepted M2 candidate commit is unavailable in the runner repository' }
    $candidateTree = (& git -C $identity.root rev-parse ($profile.CandidateRevision + '^{tree}')).Trim()
    if ($LASTEXITCODE -ne 0 -or $candidateTree -ne $profile.CandidateTree) { throw 'accepted M2 candidate tree does not match its pinned identity' }
    & git -C $identity.root merge-base --is-ancestor $profile.CandidateRevision $lineageTip
    if ($LASTEXITCODE -ne 0) { throw 'accepted M2 candidate is not an ancestor of the verified remote branch tip' }
    [pscustomobject]@{
        root = $identity.root
        revision = $identity.revision
        tree = $identity.tree
        branch = $identity.branch
        clean = $identity.clean
        checkout = $identity.checkout
        candidate_lineage_branch = $profile.CandidateLineageBranch
        candidate_lineage_tip_revision = $lineageTip
        candidate_lineage_verified = $true
    }
}

function Get-DispatchSessionRedesignM3RunnerIdentity {
    param([Parameter(Mandatory)] [string]$RunnerRoot)
    $profile = Get-DispatchSessionRedesignM3Profile
    $identity = Get-DispatchM3GitCheckoutIdentity $RunnerRoot
    if (-not $identity.clean -or $identity.checkout.top_level -ne $identity.root -or
        $identity.branch -ne $profile.CandidateLineageBranch) {
        throw 'DispatchSessionRedesignM3 runner must be a clean checkout on refactor/dispatch-session-redesign'
    }
    $remoteLine = @(& git -C $identity.root ls-remote origin ('refs/heads/' + $profile.CandidateLineageBranch) 2>&1)
    $remoteExit = $LASTEXITCODE
    if ($remoteExit -ne 0) { throw ('could not verify DispatchSessionRedesignM3 runner lineage against origin: ' + ($remoteLine -join ' ')) }
    $remoteRows = @($remoteLine | ForEach-Object { [string]$_ } | Where-Object { $_ -match '^([0-9a-f]{40})\s+refs/heads/refactor/dispatch-session-redesign$' })
    if ($remoteRows.Count -ne 1) { throw 'origin does not advertise exactly one refactor/dispatch-session-redesign tip' }
    $lineageTip = [regex]::Match($remoteRows[0], '^([0-9a-f]{40})').Groups[1].Value
    if ($identity.revision -ne $lineageTip) { throw 'runner checkout must match the pushed refactor/dispatch-session-redesign tip' }
    & git -C $identity.root merge-base --is-ancestor $profile.BaselineRevision $lineageTip
    if ($LASTEXITCODE -ne 0) { throw 'runner candidate is not descended from the pinned M3 baseline' }
    [pscustomobject]@{
        root = $identity.root
        revision = $identity.revision
        tree = $identity.tree
        branch = $identity.branch
        clean = $identity.clean
        checkout = $identity.checkout
        baseline_revision = $profile.BaselineRevision
        baseline_tree = $profile.BaselineTree
        candidate_lineage_branch = $profile.CandidateLineageBranch
        candidate_lineage_tip_revision = $lineageTip
        candidate_lineage_verified = $true
    }
}

function Assert-DispatchSessionRedesignM3SourceCheckout {
    param(
        [Parameter(Mandatory)] [string]$SourceRoot,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$SourceRole,
        [Parameter(Mandatory)] [string]$RunnerRoot
    )
    $profile = Get-DispatchSessionRedesignM3Profile
    $identity = Get-DispatchM3GitCheckoutIdentity $SourceRoot
    $runnerIdentity = Get-DispatchSessionRedesignM3RunnerIdentity -RunnerRoot $RunnerRoot
    $expectedRevision = if ($SourceRole -eq 'Baseline') { $profile.BaselineRevision } else { $runnerIdentity.revision }
    $expectedTree = if ($SourceRole -eq 'Baseline') { $profile.BaselineTree } else { $runnerIdentity.tree }
    if (-not $identity.clean -or $identity.revision -ne $expectedRevision -or $identity.tree -ne $expectedTree -or
        -not [string]::IsNullOrWhiteSpace($identity.branch) -or $identity.checkout.top_level -ne $identity.root -or
        $identity.checkout.git_common_dir -ne $runnerIdentity.checkout.git_common_dir -or
        -not (Test-DispatchM3PathOutside -Path $identity.root -RepositoryRoot $RunnerRoot)) {
        throw ('DispatchSessionRedesignM3 ' + $SourceRole + ' must be a clean detached worktree at its exact source SHA/tree outside the runner checkout')
    }
    if (-not (Test-Path -LiteralPath (Join-Path $identity.root 'rust\Cargo.toml') -PathType Leaf)) {
        throw ('DispatchSessionRedesignM3 ' + $SourceRole + ' source root is missing the Rust workspace')
    }
    $identity
}

function Assert-PlaybackCoreLifecycleV3BaselineSuccessor {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [string]$Revision,
        [string]$ExpectedTree,
        [string]$ExpectedLockSha256
    )
    $profile = Get-PlaybackCoreLifecycleProfile -Version 3
    if (-not $Revision) { $Revision = $profile.BaselineSuccessorRevision }
    if (-not $ExpectedTree) { $ExpectedTree = $profile.BaselineSuccessorTree }
    if (-not $ExpectedLockSha256) { $ExpectedLockSha256 = $profile.BaselineSuccessorLockSha256 }
    if ($Revision -ne $profile.BaselineSuccessorRevision) {
        throw 'PlaybackCoreLifecycleV3 baseline successor revision differs from its immutable pin'
    }
    if ($ExpectedTree -ne $profile.BaselineSuccessorTree) {
        throw 'PlaybackCoreLifecycleV3 baseline successor expected tree differs from its immutable pin'
    }
    if ($ExpectedLockSha256 -ne $profile.BaselineSuccessorLockSha256) {
        throw 'PlaybackCoreLifecycleV3 baseline successor expected lock hash differs from its immutable pin'
    }
    & git -C $RepositoryRoot cat-file -e ($revision + '^{commit}')
    if ($LASTEXITCODE -ne 0) { throw 'PlaybackCoreLifecycleV3 baseline successor commit is unavailable' }
    $parent = (& git -C $RepositoryRoot rev-parse ($revision + '^')).Trim()
    if ($LASTEXITCODE -ne 0 -or $parent -ne $profile.BaselineSuccessorParentRevision) {
        throw 'PlaybackCoreLifecycleV3 baseline successor must have the exact V2 anchor as its parent'
    }
    $tree = (& git -C $RepositoryRoot rev-parse ($revision + '^{tree}')).Trim()
    if ($LASTEXITCODE -ne 0 -or $tree -ne $profile.BaselineSuccessorTree) {
        throw 'PlaybackCoreLifecycleV3 baseline successor tree differs from its pinned identity'
    }
    $changedPaths = @(& git -C $RepositoryRoot diff-tree --no-commit-id --name-only -r $revision)
    if ($LASTEXITCODE -ne 0 -or $changedPaths.Count -ne 1 -or $changedPaths[0] -ne 'rust/Cargo.lock') {
        throw 'PlaybackCoreLifecycleV3 baseline successor must change rust/Cargo.lock only'
    }
    $patch = (& git -C $RepositoryRoot diff ($revision + '^') $revision -- rust/Cargo.lock) -join [Environment]::NewLine
    $changedLines = @($patch -split '\r?\n' | Where-Object { $_ -match '^[+-](?![+-])' })
    $expectedChangedLines = @(
        '-version = "0.18.2"',
        '+version = "0.18.3"',
        '-checksum = "1a373e3602691c3cdea496d2f0ee5935151e6168fe87739483c463db1b2f2f87"',
        '+checksum = "d55f2d6c30eeec7d5c6f98bd4395d4abb1895629eab97ee6522d340623615f8a"'
    )
    if ($LASTEXITCODE -ne 0 -or
        $changedLines.Count -ne $expectedChangedLines.Count -or
        (@(Compare-Object -ReferenceObject $expectedChangedLines -DifferenceObject $changedLines -SyncWindow 0)).Count -ne 0) {
        throw 'PlaybackCoreLifecycleV3 baseline successor lock delta is not the exact cookie 0.18.2 to 0.18.3 patch'
    }
    [pscustomobject]@{
        revision = $revision
        tree = $tree
        parent_revision = $parent
        lock_sha256 = $ExpectedLockSha256
        changed_paths = $changedPaths
    }
}

function Test-DispatchGitAncestor {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [string]$AncestorRevision,
        [Parameter(Mandatory)] [string]$DescendantRevision
    )
    $gitOutput = @(& git -C $RepositoryRoot merge-base --is-ancestor $AncestorRevision $DescendantRevision 2>&1)
    $exitCode = $LASTEXITCODE
    if ($exitCode -eq 0) { return $true }
    if ($exitCode -eq 1) { return $false }
    throw ('git merge-base --is-ancestor failed with exit ' + $exitCode + ': ' + ($gitOutput -join ' '))
}

function Assert-PlaybackCoreLifecycleV3CandidateLineage {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [string]$CandidateRevision,
        [Parameter(Mandatory)] [string]$RemoteTipRevision
    )
    $profile = Get-PlaybackCoreLifecycleProfile -Version 3
    if ($CandidateRevision -notmatch '^[0-9a-f]{40}$' -or
        $CandidateRevision -ne $RemoteTipRevision) {
        throw 'PlaybackCoreLifecycleV3 candidate must match the exact remote PR branch tip'
    }
    if (-not (Test-DispatchGitAncestor -RepositoryRoot $RepositoryRoot -AncestorRevision $profile.LineageAnchorRevision -DescendantRevision $CandidateRevision)) {
        throw 'PlaybackCoreLifecycleV3 candidate is not descended from the immutable V2 lineage anchor'
    }
    if (Test-DispatchGitAncestor -RepositoryRoot $RepositoryRoot -AncestorRevision $profile.BaselineSuccessorRevision -DescendantRevision $CandidateRevision) {
        throw 'PlaybackCoreLifecycleV3 baseline successor must remain a sibling of the candidate lineage'
    }
    $true
}

function Assert-PlaybackCoreLifecyclePairLineage {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [ValidateSet(1, 2, 3, 5)] [int]$ProfileVersion,
        [Parameter(Mandatory)] [string]$CandidateRevision,
        [Parameter(Mandatory)] [string]$RemoteTipRevision,
        [Parameter(Mandatory)] [string]$ControlRevision,
        [Parameter(Mandatory)] [string]$ControlTree,
        [Parameter(Mandatory)] [string]$CandidateLockSha256,
        [Parameter(Mandatory)] [string]$ControlLockSha256
    )
    $profile = Get-PlaybackCoreLifecycleProfile -Version $ProfileVersion
    if ($CandidateRevision -notmatch '^[0-9a-f]{40}$' -or $CandidateRevision -ne $RemoteTipRevision) {
        throw ('PlaybackCoreLifecycle ' + $profile.Name + ' candidate must match the exact remote PR branch tip')
    }
    if ($ControlRevision -ne $profile.BaselineRevision -or $ControlTree -ne $profile.BaselineTree) {
        throw ('PlaybackCoreLifecycle ' + $profile.Name + ' control must use its exact pinned baseline revision and tree')
    }
    if ($CandidateLockSha256 -notmatch '^[0-9a-f]{64}$' -or
        $ControlLockSha256 -notmatch '^[0-9a-f]{64}$' -or
        $CandidateLockSha256 -ne $ControlLockSha256) {
        throw ('PlaybackCoreLifecycle ' + $profile.Name + ' candidate and control Cargo.lock SHA-256 values must match')
    }

    if ($ProfileVersion -eq 3) {
        Assert-PlaybackCoreLifecycleV3BaselineSuccessor -RepositoryRoot $RepositoryRoot `
            -Revision $ControlRevision -ExpectedTree $ControlTree -ExpectedLockSha256 $ControlLockSha256 | Out-Null
        Assert-PlaybackCoreLifecycleV3CandidateLineage -RepositoryRoot $RepositoryRoot `
            -CandidateRevision $CandidateRevision -RemoteTipRevision $RemoteTipRevision | Out-Null
    } elseif (-not (Test-DispatchGitAncestor -RepositoryRoot $RepositoryRoot `
            -AncestorRevision $ControlRevision -DescendantRevision $CandidateRevision)) {
        throw ('PlaybackCoreLifecycle ' + $profile.Name + ' control source revision is not an ancestor of the candidate checkout')
    }
    $true
}

function Assert-PlaybackCoreLifecycleV3LockfileBytes {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$SourceRole
    )
    $profile = Get-PlaybackCoreLifecycleProfile -Version 3
    $root = Get-DispatchM3PathIdentity $RepositoryRoot
    $lockPath = Join-Path $root 'rust\Cargo.lock'
    if (-not (Test-Path -LiteralPath $lockPath -PathType Leaf)) {
        throw ('PlaybackCoreLifecycleV3 ' + $SourceRole + ' checkout is missing rust/Cargo.lock')
    }

    $bytes = [System.IO.File]::ReadAllBytes($lockPath)
    if ([Array]::IndexOf($bytes, [byte]13) -ge 0) {
        throw ('PlaybackCoreLifecycleV3 ' + $SourceRole + ' rust/Cargo.lock contains CR bytes; create both Windows worktrees with core.autocrlf=false and core.eol=lf. To restore only this working-tree file, run: git -c core.autocrlf=false -c core.eol=lf -C "' + $root + '" checkout-index --force -- rust/Cargo.lock; then verify SHA-256 ' + $profile.BaselineSuccessorLockSha256)
    }

    $actualHash = (Get-FileHash -LiteralPath $lockPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $profile.BaselineSuccessorLockSha256) {
        throw ('PlaybackCoreLifecycleV3 ' + $SourceRole + ' rust/Cargo.lock SHA-256 must match the pinned LF bytes; expected ' + $profile.BaselineSuccessorLockSha256 + ', got ' + $actualHash)
    }
    $actualHash
}

function Get-PlaybackCoreLifecycleRunnerIdentity {
    param([Parameter(Mandatory)] [string]$RunnerRoot, [ValidateSet(1, 2, 3, 4, 5)] [int]$ProfileVersion = 1)
    $profile = Get-PlaybackCoreLifecycleProfile -Version $ProfileVersion
    if ($ProfileVersion -eq 3) {
        Assert-PlaybackCoreLifecycleV3LockfileBytes -RepositoryRoot $RunnerRoot -SourceRole Candidate | Out-Null
        $baselineSuccessor = Assert-PlaybackCoreLifecycleV3BaselineSuccessor -RepositoryRoot $RunnerRoot
    }
    $identity = Get-DispatchM3GitCheckoutIdentity $RunnerRoot
    if (-not $identity.clean -or $identity.checkout.top_level -ne $identity.root -or
        $identity.branch -ne $profile.CandidateLineageBranch) {
        throw ('PlaybackCoreLifecycle runner must be a clean checkout on ' + $profile.CandidateLineageBranch)
    }
    if ($ProfileVersion -eq 4) {
        $remoteLine = @(Invoke-PlaybackCoreLifecycleV4RemoteTip -RepositoryRoot $identity.root -Branch $profile.CandidateLineageBranch)
        $remoteExit = 0
    } else {
        $remoteLine = @(& git -C $identity.root ls-remote origin ('refs/heads/' + $profile.CandidateLineageBranch) 2>&1)
        $remoteExit = $LASTEXITCODE
    }
    if ($remoteExit -ne 0) { throw ('could not verify PlaybackCoreLifecycle candidate against origin: ' + ($remoteLine -join ' ')) }
    $remoteRows = @($remoteLine | ForEach-Object { [string]$_ } | Where-Object { $_ -match ('^([0-9a-f]{40})\s+refs/heads/' + [regex]::Escape($profile.CandidateLineageBranch) + '$') })
    if ($remoteRows.Count -ne 1) { throw 'origin does not advertise exactly one PlaybackCoreLifecycle candidate branch tip' }
    $lineageTip = [regex]::Match($remoteRows[0], '^([0-9a-f]{40})').Groups[1].Value
    if ($ProfileVersion -eq 3) {
        Assert-PlaybackCoreLifecycleV3CandidateLineage -RepositoryRoot $identity.root -CandidateRevision $identity.revision -RemoteTipRevision $lineageTip | Out-Null
        $baselineRefOutput = @(& git -C $identity.root ls-remote origin $profile.BaselineSuccessorRef 2>&1)
        $baselineRefExit = $LASTEXITCODE
        if ($baselineRefExit -ne 0) { throw ('could not verify PlaybackCoreLifecycleV3 baseline successor ref: ' + ($baselineRefOutput -join ' ')) }
        $baselineRefRows = @($baselineRefOutput | ForEach-Object { [string]$_ } | Where-Object { $_ -match ('^([0-9a-f]{40})\s+' + [regex]::Escape($profile.BaselineSuccessorRef) + '$') })
        if ($baselineRefRows.Count -ne 1 -or [regex]::Match($baselineRefRows[0], '^([0-9a-f]{40})').Groups[1].Value -ne $profile.BaselineSuccessorRevision) {
            throw 'PlaybackCoreLifecycleV3 pinned baseline successor ref is missing or does not point to the exact B1 commit'
        }
    } else {
    if ($identity.revision -ne $lineageTip) { throw 'PlaybackCoreLifecycle runner must match the pushed candidate branch tip' }
        & git -C $identity.root merge-base --is-ancestor $profile.BaselineRevision $lineageTip
        if ($LASTEXITCODE -ne 0) { throw 'PlaybackCoreLifecycle candidate is not descended from the pinned redesign baseline' }
    }
    [pscustomobject]@{
        root = $identity.root
        revision = $identity.revision
        tree = $identity.tree
        branch = $identity.branch
        clean = $identity.clean
        checkout = $identity.checkout
        baseline_revision = $profile.BaselineRevision
        baseline_tree = $profile.BaselineTree
        candidate_lineage_branch = $profile.CandidateLineageBranch
        candidate_lineage_tip_revision = $lineageTip
        candidate_lineage_verified = $true
        lineage_anchor_revision = if ($ProfileVersion -eq 3) { $profile.LineageAnchorRevision } else { $null }
        baseline_successor_revision = if ($ProfileVersion -eq 3) { $baselineSuccessor.revision } else { $null }
        baseline_successor_tree_sha = if ($ProfileVersion -eq 3) { $baselineSuccessor.tree } else { $null }
        baseline_successor_parent_revision = if ($ProfileVersion -eq 3) { $baselineSuccessor.parent_revision } else { $null }
        baseline_successor_ref = if ($ProfileVersion -eq 3) { $profile.BaselineSuccessorRef } else { $null }
        baseline_successor_lock_sha256 = if ($ProfileVersion -eq 3) { $baselineSuccessor.lock_sha256 } else { $null }
    }
}

function Get-PlaybackCoreLifecycleLocalRunnerIdentity {
    param(
        [Parameter(Mandatory)] [string]$RunnerRoot,
        [Parameter(Mandatory)] [ValidateSet(4)] [int]$ProfileVersion,
        [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{40}$')] [string]$ExpectedRemoteTip
    )
    $profile = Get-PlaybackCoreLifecycleProfile -Version $ProfileVersion
    $identity = Get-DispatchM3GitCheckoutIdentity $RunnerRoot
    if (-not $identity.clean -or $identity.checkout.top_level -ne $identity.root -or
        $identity.branch -ne $profile.CandidateLineageBranch -or
        $identity.revision -ne $ExpectedRemoteTip) {
        throw 'PlaybackCoreLifecycleV4 local runner identity differs from the independently admitted remote tip or clean branch'
    }
    & git -C $identity.root merge-base --is-ancestor $profile.BaselineRevision $ExpectedRemoteTip
    if ($LASTEXITCODE -ne 0) { throw 'PlaybackCoreLifecycleV4 local runner is not descended from the pinned accepted WP3 baseline' }
    [pscustomobject]@{
        root = $identity.root
        revision = $identity.revision
        tree = $identity.tree
        branch = $identity.branch
        clean = $identity.clean
        checkout = $identity.checkout
        baseline_revision = $profile.BaselineRevision
        baseline_tree = $profile.BaselineTree
        candidate_lineage_branch = $profile.CandidateLineageBranch
        candidate_lineage_tip_revision = $ExpectedRemoteTip
        candidate_lineage_verified = $true
        lineage_anchor_revision = $null
        baseline_successor_revision = $null
        baseline_successor_tree_sha = $null
        baseline_successor_parent_revision = $null
        baseline_successor_ref = $null
        baseline_successor_lock_sha256 = $null
    }
}

function Invoke-PlaybackCoreLifecycleV4RemoteTip {
    param([Parameter(Mandatory)] [string]$RepositoryRoot, [Parameter(Mandatory)] [string]$Branch)
    $proof = Get-PlaybackCoreLifecycleV4RemoteTipProof -RepositoryRoot $RepositoryRoot -Branch $Branch
    if ($proof.status -ne 'VERIFIED') {
        throw ('PlaybackCoreLifecycleV4 bounded remote proof failed: ' + ($proof | ConvertTo-Json -Compress -Depth 4))
    }
    @($proof.observed_tip + ' refs/heads/' + $Branch)
}

function Get-PlaybackCoreLifecycleV4RemoteTipProof {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [string]$Branch,
        [string]$ExpectedTip
    )
    $gitPath = (Get-Command git.exe -ErrorAction Stop).Source
    $start = [System.Diagnostics.ProcessStartInfo]::new()
    $start.FileName = $gitPath
    $start.ArgumentList.Add('-C')
    $start.ArgumentList.Add([System.IO.Path]::GetFullPath($RepositoryRoot))
    foreach ($argument in @('-c', 'core.askpass=', '-c', 'credential.helper=', '-c', 'credential.interactive=never',
            '-c', 'core.sshCommand=ssh -o BatchMode=yes', 'ls-remote', '--exit-code', 'origin', ('refs/heads/' + $Branch))) {
        $start.ArgumentList.Add($argument)
    }
    $start.WorkingDirectory = [System.IO.Path]::GetFullPath($RepositoryRoot)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.Environment['GIT_TERMINAL_PROMPT'] = '0'
    $start.Environment['GCM_INTERACTIVE'] = 'Never'
    $start.Environment['SSH_ASKPASS_REQUIRE'] = 'never'
    $start.Environment['GIT_SSH_COMMAND'] = 'ssh -o BatchMode=yes'
    [void]$start.Environment.Remove('GIT_ASKPASS')
    [void]$start.Environment.Remove('SSH_ASKPASS')
    $process = [System.Diagnostics.Process]::new()
    $process.StartInfo = $start
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $startedUtc = [DateTimeOffset]::UtcNow.ToString('O')
    $remoteStartedUtc = $startedUtc
    $remoteCompletedUtc = $null
    $observedTip = $null
    $failure = $null
    $stdoutTask = $null
    $stderrTask = $null
    try {
        if (-not $process.Start()) { throw 'git_start_failed' }
        $stdoutTask = $process.StandardOutput.ReadToEndAsync()
        $stderrTask = $process.StandardError.ReadToEndAsync()
        $remaining = [Math]::Max(0, 30000 - [int]$clock.ElapsedMilliseconds)
        if (-not $process.WaitForExit($remaining)) {
            $failure = 'git_timeout'
            try { $process.Kill() } catch { $failure = 'git_kill_failed' }
            try { $process.StandardOutput.Close() } catch { }
            try { $process.StandardError.Close() } catch { }
        } else {
            $remoteCompletedUtc = [DateTimeOffset]::UtcNow.ToString('O')
            $remaining = [Math]::Max(0, 30000 - [int]$clock.ElapsedMilliseconds)
            $drainTasks = [System.Threading.Tasks.Task[]]::new(2)
            $drainTasks[0] = $stdoutTask
            $drainTasks[1] = $stderrTask
            $drained = $false
            if ($remaining -gt 0) {
                try { $drained = [System.Threading.Tasks.Task]::WaitAll($drainTasks, $remaining) }
                catch { $failure = 'git_pipe_drain_failed' }
            }
            if (-not $drained) {
                if (-not $failure) { $failure = 'git_pipe_drain_timeout' }
                try { $process.StandardOutput.Close() } catch { }
                try { $process.StandardError.Close() } catch { }
            } else {
                $stdout = $stdoutTask.GetAwaiter().GetResult()
                $stderr = $stderrTask.GetAwaiter().GetResult()
                if ($process.ExitCode -ne 0) {
                    $failure = 'git_exit_nonzero'
                } else {
                    $rows = @($stdout -split "`r?`n" | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
                    $expectedPattern = '^([0-9a-f]{40})\s+refs/heads/' + [regex]::Escape($Branch) + '$'
                    if ($rows.Count -ne 1 -or $rows[0] -notmatch $expectedPattern) {
                        $failure = 'git_response_invalid'
                    } else {
                        $observedTip = $Matches[1]
                    }
                }
                [void]$stderr
            }
        }
    } catch {
        if (-not $failure) { $failure = 'git_start_or_read_failed' }
    } finally {
        $process.Dispose()
    }
    if (-not $failure -and -not $observedTip) { $failure = 'git_response_invalid' }
    if (-not $failure -and $ExpectedTip -and $observedTip -cne $ExpectedTip) { $failure = 'remote_tip_mismatch' }
    [pscustomobject][ordered]@{
        contract = 'playback-core-lifecycle-v4-remote-tip-proof-v1'
        expected_tip = $ExpectedTip
        observed_tip = $observedTip
        branch = $Branch
        started_utc = $startedUtc
        remote_query_started_utc = $remoteStartedUtc
        remote_query_completed_utc = $remoteCompletedUtc
        completed_utc = [DateTimeOffset]::UtcNow.ToString('O')
        timeout_ms = 30000
        status = if ($failure) { 'INCOMPLETE' } else { 'VERIFIED' }
        failure = $failure
    }
}

function Assert-PlaybackCoreLifecycleV4RemoteTipProof {
    param(
        [Parameter(Mandatory)] [AllowNull()] [object]$Proof,
        [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{40}$')] [string]$ExpectedTip,
        [Parameter(Mandatory)] [ValidateNotNullOrEmpty()] [string]$ExpectedBranch,
        [Parameter(Mandatory)] [ValidateSet('campaign-admission', 'persisted-case-entry', 'campaign-close', 'attempt-builder')] [string]$Stage
    )
    $label = 'WP4B ' + $Stage + ' remote proof'
    if ($null -eq $Proof -or $Proof -is [System.Array] -or $Proof -is [System.Collections.IDictionary] -or
        $Proof -is [bool] -or $Proof -isnot [pscustomobject]) {
        throw ($label + ' must be exactly one structured proof object; arrays and collections are rejected')
    }
    $required = @(
        'contract', 'expected_tip', 'observed_tip', 'branch', 'started_utc',
        'remote_query_started_utc', 'remote_query_completed_utc', 'completed_utc',
        'timeout_ms', 'status', 'failure'
    )
    foreach ($name in $required) {
        if ($null -eq $Proof.PSObject.Properties[$name]) { throw ($label + ' omitted ' + $name) }
    }
    if ($Proof.contract -isnot [string] -or $Proof.contract -cne 'playback-core-lifecycle-v4-remote-tip-proof-v1' -or
        $Proof.expected_tip -isnot [string] -or $Proof.expected_tip -cne $ExpectedTip -or
        $Proof.observed_tip -isnot [string] -or $Proof.observed_tip -cne $ExpectedTip -or
        $Proof.branch -isnot [string] -or $Proof.branch -cne $ExpectedBranch -or
        $Proof.status -isnot [string] -or $Proof.status -cne 'VERIFIED' -or
        $null -ne $Proof.failure -or
        ($Proof.timeout_ms -isnot [int] -and $Proof.timeout_ms -isnot [long] -and $Proof.timeout_ms -isnot [short]) -or
        [long]$Proof.timeout_ms -ne 30000) {
        throw ($label + ' contract, expected/observed source, branch, timeout or VERIFIED status mismatched')
    }
    $parsedTimes = [ordered]@{}
    $culture = [Globalization.CultureInfo]::InvariantCulture
    $styles = [Globalization.DateTimeStyles]::None
    foreach ($name in @('started_utc', 'remote_query_started_utc', 'remote_query_completed_utc', 'completed_utc')) {
        $timestamp = $Proof.$name
        if ($timestamp -is [string]) {
            if ($timestamp -notmatch '(?:Z|[+-][0-9]{2}:[0-9]{2})$') {
                throw ($label + ' has a missing or non-offset ' + $name + ' timestamp')
            }
            $parsed = [DateTimeOffset]::MinValue
            if (-not [DateTimeOffset]::TryParse($timestamp, $culture, $styles, [ref]$parsed)) {
                throw ($label + ' contains an invalid ' + $name + ' timestamp')
            }
            $parsedTimes[$name] = $parsed
        } elseif ($timestamp -is [DateTime] -and $timestamp.Kind -in @([DateTimeKind]::Utc, [DateTimeKind]::Local)) {
            # ConvertFrom-Json materializes offset-bearing ISO-8601 strings as
            # UTC or Local DateTime values, depending on the original offset.
            # Zone-less strings become Unspecified and are rejected below.
            $parsedTimes[$name] = [DateTimeOffset]$timestamp
        } elseif ($timestamp -is [DateTimeOffset]) {
            $parsedTimes[$name] = $timestamp
        } else {
            throw ($label + ' has a missing or non-offset ' + $name + ' timestamp')
        }
    }
    $startedUtc = $parsedTimes.started_utc
    $remoteStartedUtc = $parsedTimes.remote_query_started_utc
    $remoteCompletedUtc = $parsedTimes.remote_query_completed_utc
    $completedUtc = $parsedTimes.completed_utc
    if ($startedUtc -gt $remoteStartedUtc -or $remoteStartedUtc -gt $remoteCompletedUtc -or
        $remoteCompletedUtc -gt $completedUtc -or ($completedUtc - $startedUtc).TotalMilliseconds -gt 30000) {
        throw ($label + ' timestamps are out of order or exceed the existing 30000 ms bound')
    }
    $Proof
}

function Assert-PlaybackCoreLifecycleSourceCheckout {
    param(
        [Parameter(Mandatory)] [string]$SourceRoot,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$SourceRole,
        [Parameter(Mandatory)] [string]$RunnerRoot,
        [AllowNull()] [object]$RunnerIdentity = $null,
        [ValidateSet(1, 2, 3, 4, 5)] [int]$ProfileVersion = 1
    )
    $profile = Get-PlaybackCoreLifecycleProfile -Version $ProfileVersion
    if ($ProfileVersion -eq 3) {
        Assert-PlaybackCoreLifecycleV3LockfileBytes -RepositoryRoot $SourceRoot -SourceRole $SourceRole | Out-Null
    }
    $identity = Get-DispatchM3GitCheckoutIdentity $SourceRoot
    $runnerIdentity = if ($null -ne $RunnerIdentity) { $RunnerIdentity } else {
        Get-PlaybackCoreLifecycleRunnerIdentity -RunnerRoot $RunnerRoot -ProfileVersion $ProfileVersion
    }
    $expectedRevision = if ($SourceRole -eq 'Baseline') { $profile.BaselineRevision } else { $runnerIdentity.revision }
    $expectedTree = if ($SourceRole -eq 'Baseline') { $profile.BaselineTree } else { $runnerIdentity.tree }
    $expectedBranch = if ($SourceRole -eq 'Baseline') { '' } else { $profile.CandidateLineageBranch }
    if (-not $identity.clean -or $identity.revision -ne $expectedRevision -or $identity.tree -ne $expectedTree -or
        $identity.branch -ne $expectedBranch -or $identity.checkout.top_level -ne $identity.root -or
        $identity.checkout.git_common_dir -ne $runnerIdentity.checkout.git_common_dir -or
        ($SourceRole -eq 'Baseline' -and -not (Test-DispatchM3PathOutside -Path $identity.root -RepositoryRoot $RunnerRoot)) -or
        ($SourceRole -eq 'Candidate' -and $identity.root -ne $runnerIdentity.root)) {
        throw ('PlaybackCoreLifecycle ' + $SourceRole + ' must match its exact clean source identity and role')
    }
    $workspaceManifest = if ($ProfileVersion -in @(4, 5)) { 'Cargo.toml' } else { 'rust\Cargo.toml' }
    if (-not (Test-Path -LiteralPath (Join-Path $identity.root $workspaceManifest) -PathType Leaf)) {
        throw ('PlaybackCoreLifecycle ' + $SourceRole + ' source root is missing the Rust workspace')
    }
    $identity
}

function Assert-NativeInputLifecycleV1Invocation {
    param(
        [switch]$PreflightOnly,
        [switch]$OwnerApprovedReceiveOnlyRun,
        [switch]$CpuContention,
        [switch]$QpcReadCountingEvidenceOnly,
        [switch]$HistoricalSourceAllowed,
        [switch]$TimingObserverForQualification,
        [string]$Scenario,
        [string]$Workload,
        [string]$LoadCondition = 'Quiet',
        [string]$CaseId,
        [string]$PairId,
        [string]$PairOrder,
        [string]$ExecutionApprovalReceiptPath,
        [string]$ExpectedExecutionApprovalReceiptSha256,
        [string]$AdmissionVariant = 'control-a',
        [int]$HolStallUs = 0,
        [int]$HolCycles = 0,
        [int]$PilotChordWidth,
        [int]$GameFps,
        [int]$TimingMarginUs,
        [int]$SampleSeconds
    )
    if ($HistoricalSourceAllowed -or $QpcReadCountingEvidenceOnly -or
        $AdmissionVariant -ne 'control-a' -or $HolStallUs -ne 0 -or $HolCycles -ne 0) {
        throw 'NativeInputLifecycleV1 rejects historical-source, QPC-counting, alternate-admission, and HOL overrides'
    }
    if ($PreflightOnly) {
        if ($OwnerApprovedReceiveOnlyRun -or $ExecutionApprovalReceiptPath -or $ExpectedExecutionApprovalReceiptSha256) {
            throw 'NativeInputLifecycleV1 PreflightOnly rejects Owner authorization and execution-receipt arguments'
        }
    } elseif (-not $OwnerApprovedReceiveOnlyRun -or
        [string]::IsNullOrWhiteSpace($ExecutionApprovalReceiptPath) -or
        $ExpectedExecutionApprovalReceiptSha256 -notmatch '^[0-9a-f]{64}$') {
        throw 'NativeInputLifecycleV1 execution requires the Owner gate plus an external approval receipt and independently supplied receipt SHA-256'
    }
    $profile = Get-PlaybackCoreLifecycleProfile -Version 5
    $isPerformance = $Workload -eq 'chord-width-pilot-v1' -and $Scenario -eq 'chord-width-pilot-v1'
    $isSafety = $Workload -eq 'safety-smoke' -and $Scenario -in $profile.SafetyScenarios
    if ($LoadCondition -notin @('Quiet', 'Contention')) {
        throw 'NativeInputLifecycleV1 load must be Quiet or Contention'
    }
    if ($isPerformance -and ($CpuContention -ne ($LoadCondition -eq 'Contention'))) {
        throw 'NativeInputLifecycleV1 performance load and CpuContention switch disagree'
    }
    if ($isSafety -and ($LoadCondition -ne 'Quiet' -or $CpuContention)) {
        throw 'NativeInputLifecycleV1 safety rows require Quiet load and reject CpuContention'
    }
    if ($isPerformance -and $PilotChordWidth -in @(1, 5, 15) -and
        $GameFps -eq 60 -and $TimingMarginUs -eq 500 -and $SampleSeconds -eq 15 -and
        $TimingObserverForQualification) {
        if ([string]::IsNullOrWhiteSpace($CaseId) -or [string]::IsNullOrWhiteSpace($PairId) -or
            $PairOrder -notin @('AB', 'BA')) {
            throw 'NativeInputLifecycleV1 performance cases require their frozen case ID, pair ID, and AB/BA order'
        }
        return $true
    }
    if ($isSafety -and $PilotChordWidth -eq 0 -and $GameFps -eq 60 -and $TimingMarginUs -eq 500 -and
        $SampleSeconds -eq 0 -and $TimingObserverForQualification) {
        if ([string]::IsNullOrWhiteSpace($CaseId) -or $PairId -or $PairOrder) {
            throw 'NativeInputLifecycleV1 safety rows require their frozen case ID and no pair identity'
        }
        if (-not $PreflightOnly -and $Scenario -eq 'focus-loss') {
            throw 'NativeInputLifecycleV1 focus-loss is NON_COMPARABLE: the available scenario requires automated focus activation, which this profile forbids'
        }
        return $true
    }
    throw ('NativeInputLifecycleV1 does not authorize scenario/workload/width/FPS/margin/sample ' +
        $Scenario + '/' + $Workload + '/' + $PilotChordWidth + '/' + $GameFps + '/' + $TimingMarginUs + '/' + $SampleSeconds)
}

function New-NativeInputLifecycleV1CaseSchedule {
    param([Parameter(Mandatory)] $Profile)
    $performance = [System.Collections.Generic.List[object]]::new()
    foreach ($width in @(1, 5, 15)) {
        foreach ($load in @('Quiet', 'Contention')) {
            for ($pair = 1; $pair -le 6; $pair++) {
                $order = if (($pair % 2) -eq 1) { 'AB' } else { 'BA' }
                $pairId = 'perf-w{0}-{1}-p{2:D2}' -f $width, $load.ToLowerInvariant(), $pair
                $roles = if ($order -eq 'AB') { @('Baseline', 'Candidate') } else { @('Candidate', 'Baseline') }
                for ($position = 0; $position -lt 2; $position++) {
                    $role = $roles[$position]
                    $roleToken = if ($role -eq 'Baseline') { 'baseline' } else { 'candidate' }
                    $performance.Add([pscustomobject][ordered]@{
                        case_id = $pairId + '-' + $roleToken
                        case_kind = 'performance'
                        role = $role
                        cell_id = ('w{0}/{1}' -f $width, $load.ToLowerInvariant())
                        scenario = 'chord-width-pilot-v1'
                        workload = 'chord-width-pilot-v1'
                        pilot_chord_width = $width
                        load = $load
                        pair_id = $pairId
                        pair_index = $pair
                        pair_order = $order
                        role_position = $position + 1
                        game_fps = 60
                        timing_margin_us = 500
                        configured_H_us = 17167
                        sample_seconds = 15
                        onset_count = 150
                        cadence_us = 100000
                        observer_mode = $Profile.ObserverMode
                        observer_version = $Profile.ObserverVersion
                        observer_event_schema_version = $Profile.ObserverEventSchemaVersion
                        admission_variant = 'control-a'
                        expected_down_events = 150 * $width
                        expected_up_events = 150 * $width
                        expected_total_observer_events = 300 * $width
                        execution_eligibility = 'ELIGIBLE_PENDING_OWNER_AND_LEADER_AUTHORIZATION'
                        non_comparable_reason = $null
                    })
                }
            }
        }
    }
    $safety = [System.Collections.Generic.List[object]]::new()
    $expectedSafetyContracts = @{
        'focus-loss' = 'automatic-focus-activation-required-and-forbidden'
        'focus-return-no-resume' = 'manual-inert-probe-focus; no automatic resume'
        'pause-resume-active-cleanup' = 'pause cleans owned keys; explicit resume after cleanup'
        'stop-cleanup' = 'terminal Stop cleanup with residue reconciliation'
        'skip-cleanup' = 'Skip terminal cleanup with scenario-specific disposition'
        'cleanup-full-release' = 'full-width terminal cleanup and residue reconciliation'
        'supervisor-lease-expiry' = 'fail closed before Down; scenario-specific terminal evidence'
    }
    $expectedSafetyEvents = @{
        'focus-loss' = @(2, 2, 2, 2)
        'focus-return-no-resume' = @(1, 1, 1, 1)
        'pause-resume-active-cleanup' = @(2, 2, 2, 2)
        'stop-cleanup' = @(1, 1, 1, 1)
        'skip-cleanup' = @(1, 1, 1, 1)
        'cleanup-full-release' = @(15, 15, 15, 15)
        'supervisor-lease-expiry' = @(0, 0, 0, 0)
    }
    foreach ($role in @('Baseline', 'Candidate')) {
        foreach ($scenario in @($Profile.SafetyScenarios)) {
            $notComparable = $scenario -eq 'focus-loss'
            $roleToken = if ($role -eq 'Baseline') { 'baseline' } else { 'candidate' }
            $safety.Add([pscustomobject][ordered]@{
                case_id = 'safety-' + $scenario + '-' + $roleToken
                case_kind = 'safety'
                role = $role
                cell_id = 'safety/' + [string]$scenario
                scenario = [string]$scenario
                workload = 'safety-smoke'
                pilot_chord_width = 0
                load = 'Quiet'
                pair_id = $null
                pair_index = $null
                pair_order = $null
                role_position = $null
                game_fps = 60
                timing_margin_us = 500
                configured_H_us = $null
                sample_seconds = 0
                onset_count = $null
                cadence_us = $null
                observer_mode = $Profile.ObserverMode
                observer_version = $Profile.ObserverVersion
                observer_event_schema_version = $Profile.ObserverEventSchemaVersion
                admission_variant = 'control-a'
                expected_down_key_count = [int]$expectedSafetyEvents[[string]$scenario][0]
                expected_up_key_count = [int]$expectedSafetyEvents[[string]$scenario][1]
                expected_down_events = [int]$expectedSafetyEvents[[string]$scenario][2]
                expected_up_events = [int]$expectedSafetyEvents[[string]$scenario][3]
                expected_total_observer_events = [int]($expectedSafetyEvents[[string]$scenario][2] + $expectedSafetyEvents[[string]$scenario][3])
                expected_safety_contract = $expectedSafetyContracts[[string]$scenario]
                execution_eligibility = if ($notComparable) { 'NON_COMPARABLE' } else { 'ELIGIBLE_PENDING_OWNER_AND_LEADER_AUTHORIZATION' }
                non_comparable_reason = if ($notComparable) { 'The existing focus-loss scenario requires automated activation of the inert probe. The V1 execution contract permits manual foreground changes only; no alternate route is authorized.' } else { $null }
            })
        }
    }
    $cases = @($performance.ToArray()) + @($safety.ToArray())
    $canaryIds = @(
        'perf-w1-quiet-p01-baseline', 'perf-w1-quiet-p01-candidate',
        'safety-stop-cleanup-baseline', 'safety-stop-cleanup-candidate'
    )
    [pscustomobject][ordered]@{
        performance_sessions = $performance.ToArray()
        safety_cases = $safety.ToArray()
        execution_cases = $cases
        canary_case_ids = $canaryIds
        performance_pair_count = 36
        performance_role_session_count = 72
        safety_row_count = 14
        planned_case_count = 86
    }
}

function Get-NativeInputLifecycleV1ChildArgumentTail {
    param([Parameter(Mandatory)] $Case)
    $args = [System.Collections.Generic.List[string]]::new()
    $args.Add('--timing-margin-us'); $args.Add([string]$Case.timing_margin_us)
    $args.Add('--game-fps'); $args.Add([string]$Case.game_fps)
    $args.Add('--admission-variant'); $args.Add([string]$Case.admission_variant)
    $args.Add('--timing-observer-for-qualification')
    if ([int]$Case.sample_seconds -gt 0) {
        $args.Add('--sample-seconds'); $args.Add([string]$Case.sample_seconds)
    }
    if ([string]$Case.case_kind -eq 'performance') {
        $args.Add('--pilot-chord-width'); $args.Add([string]$Case.pilot_chord_width)
    }
    if ([string]$Case.scenario -eq 'focus-return-no-resume') {
        $args.Add('--operator-foreground-only')
    }
    $args.ToArray()
}

function Get-NativeInputLifecycleV1CaseRunnerArgumentTail {
    param(
        [Parameter(Mandatory)] $Case,
        [Parameter(Mandatory)] [string]$PlanPath,
        [Parameter(Mandatory)] [string]$ExpectedPlanSha256,
        [Parameter(Mandatory)] [ValidateSet('Canary', 'Final')] [string]$Stage,
        [switch]$PreflightOnly,
        [string]$ExecutionApprovalReceiptPath,
        [string]$ExpectedExecutionApprovalReceiptSha256
    )
    if ($ExpectedPlanSha256 -notmatch '^[0-9a-f]{64}$' -or [string]::IsNullOrWhiteSpace($PlanPath)) {
        throw 'NativeInputLifecycleV1 child arguments require the exact external plan binding'
    }
    $args = [System.Collections.Generic.List[string]]::new()
    foreach ($value in @(
        '-PilotChordWidth', [string]$Case.pilot_chord_width,
        '-NativeInputCaseId', [string]$Case.case_id,
        '-NativeInputLoad', [string]$Case.load,
        '-NativeInputExecutionStage', $Stage,
        '-NativeInputPlanPath', $PlanPath,
        '-ExpectedNativeInputPlanSha256', $ExpectedPlanSha256
    )) { $args.Add([string]$value) }
    if (-not [string]::IsNullOrWhiteSpace([string]$Case.pair_id)) {
        foreach ($value in @('-NativeInputPairId',[string]$Case.pair_id,'-NativeInputPairOrder',[string]$Case.pair_order)) { $args.Add($value) }
    }
    if ([string]$Case.load -eq 'Contention') { $args.Add('-CpuContention') }
    if ([int]$Case.sample_seconds -gt 0) {
        $args.Add('-SampleSeconds'); $args.Add([string]$Case.sample_seconds)
    }
    if ($PreflightOnly) {
        $args.Add('-PreflightOnly')
    } else {
        if ([string]::IsNullOrWhiteSpace($ExecutionApprovalReceiptPath) -or
            $ExpectedExecutionApprovalReceiptSha256 -notmatch '^[0-9a-f]{64}$') {
            throw 'NativeInputLifecycleV1 actual child arguments require an independently hash-bound Owner/Leader receipt'
        }
        $args.Add('-OwnerApprovedReceiveOnlyRun')
        $args.Add('-ExecutionApprovalReceiptPath'); $args.Add($ExecutionApprovalReceiptPath)
        $args.Add('-ExpectedExecutionApprovalReceiptSha256'); $args.Add($ExpectedExecutionApprovalReceiptSha256)
    }
    $args.ToArray()
}

function Assert-NativeInputLifecycleV1RunEvidence {
    param(
        [Parameter(Mandatory)] $Case,
        [Parameter(Mandatory)] $RunConfig,
        [Parameter(Mandatory)] $Invocation,
        [Parameter(Mandatory)] $Report,
        [Parameter(Mandatory)] $Window,
        [Parameter(Mandatory)] $ObserverSummary,
        [Parameter(Mandatory)] $RoleBinding,
        [object[]]$FocusProbeEvents = @(),
        [Parameter(Mandatory)] [ValidateSet('Canary', 'Final')] [string]$ExpectedStage,
        [Parameter(Mandatory)] [string]$ExpectedPlanSha256,
        [Parameter(Mandatory)] [string]$ExpectedManifestSha256,
        [Parameter(Mandatory)] [string]$ExpectedApprovalReceiptSha256
    )
    $details = $Report.details
    foreach ($name in @('expected_sink_event_count','observed_sink_event_count','active_count',
        'possibly_active_count','final_release_obligation_mask','production_hold_floor_violation_count',
        'production_forensics_anomaly_count','production_structural_anomaly_count',
        'production_same_key_overlap_forensics_count','production_anchor_overwrite_count',
        'production_unmatched_up_count','keys_dropped','chord_split_events','sendinput_partial_events',
        'sendinput_zero_progress_failures','precision_packet_attempts','expected_down_key_count','expected_up_key_count',
        'native_timing_telemetry_available','native_timing_telemetry')) {
        if ($null -eq $details.PSObject.Properties[$name]) {
            throw ('NativeInputLifecycleV1 report omitted required field ' + $name + ': ' + $Case.case_id)
        }
    }
    if ($RunConfig.native_input_case_id -cne $Case.case_id -or
        $RunConfig.native_input_role -cne $Case.role -or
        $RunConfig.native_input_load -cne $Case.load -or
        $RunConfig.native_input_pair_id -cne [string]$Case.pair_id -or
        $RunConfig.native_input_pair_order -cne [string]$Case.pair_order -or
        $RunConfig.native_input_case_kind -cne [string]$Case.case_kind -or
        $RunConfig.native_input_execution_stage -cne $ExpectedStage -or
        [int]$RunConfig.native_input_pilot_chord_width -ne [int]$Case.pilot_chord_width -or
        $RunConfig.native_input_manifest_sha256 -cne $ExpectedManifestSha256 -or
        $RunConfig.native_input_plan_sha256 -cne $ExpectedPlanSha256 -or
        $RunConfig.owner_approval_receipt_sha256 -cne $ExpectedApprovalReceiptSha256 -or
        [bool]$RunConfig.native_input_cpu_contention_requested -ne ($Case.load -eq 'Contention') -or
        [string]$RunConfig.harness_source_revision -cne [string]$RoleBinding.source_revision -or
        [string]$RunConfig.harness_source_tree_sha -cne [string]$RoleBinding.source_tree -or
        [string]$RunConfig.harness_binary_sha256 -cne [string]$RoleBinding.binary_sha256 -or
        [string]$RunConfig.cargo_lock_sha256 -cne [string]$RoleBinding.cargo_lock_sha256 -or
        $RunConfig.execution_admission_status -cne 'APPROVED_FOR_THIS_ROW' -or
        $RunConfig.receiver_runtime_admission.status -cne 'FRESH_IDENTITY_VERIFIED_BEFORE_SENDER_LAUNCH' -or
        $RunConfig.receiver_runtime_admission.role -cne 'ReceiveOnly' -or
        $RunConfig.receiver_runtime_admission.target_class -cne 'project-owned-non-game-receive-only' -or
        $RunConfig.receiver_runtime_admission.target_name -cne 'Sky Auto Player — Native Acceptance Sink' -or
        [bool]$RunConfig.receiver_runtime_admission.game_target -or
        [long]$RunConfig.receiver_runtime_admission.pid -le 0 -or
        [long]$RunConfig.receiver_runtime_admission.hwnd -le 0 -or
        [long]$RunConfig.receiver_runtime_admission.process_start_time_filetime -le 0 -or
        [string]::IsNullOrWhiteSpace([string]$RunConfig.receiver_runtime_admission.event_log_id) -or
        [string]$RunConfig.receiver_runtime_admission.observer_version -cne 'scheduler-receiveonly-queue-v3-compat3' -or
        [long]$RunConfig.receiver_runtime_admission.session_id -lt 0 -or
        -not [bool]$RunConfig.receiver_runtime_admission.manual_foreground_only -or
        [bool]$RunConfig.receiver_runtime_admission.automatic_activation_requested -or
        [string]$RunConfig.receiver_runtime_admission.machine_context.machine_name_sha256 -notmatch '^[0-9a-f]{64}$' -or
        [string]$RunConfig.receiver_runtime_admission.machine_context.machine_guid_sha256 -notmatch '^[0-9a-f]{64}$' -or
        [string]$RunConfig.receiver_runtime_admission.machine_context.user_sid_sha256 -notmatch '^[0-9a-f]{64}$' -or
        -not [bool]$RunConfig.receiver_runtime_admission.machine_context.user_interactive -or
        $Report.run_id -cne $RunConfig.run_id -or
        $Report.scenario -cne $Case.scenario -or
        $Invocation.run_id -cne $RunConfig.run_id -or
        $Invocation.harness_source_role -cne $Case.role -or
        $Invocation.harness_source_revision -cne [string]$RoleBinding.source_revision -or
        $Invocation.harness_source_tree_sha -cne [string]$RoleBinding.source_tree -or
        $Invocation.harness_binary_sha256 -cne [string]$RoleBinding.binary_sha256 -or
        $Invocation.harness_manifest_sha256 -cne $ExpectedManifestSha256 -or
        $Invocation.receiveonly_observer_version -cne 'scheduler-receiveonly-queue-v3-compat3' -or
        -not [bool]$Invocation.report_window_match -or
        [bool]$Window.sequence_contiguous -ne $true -or
        [bool]$Window.report_window_match -ne $true -or
        [long]$ObserverSummary.qpc_frequency_hz -le 0 -or
        $ObserverSummary.schema_version -ne 1 -or
        $ObserverSummary.run_id -cne $RunConfig.run_id -or
        $ObserverSummary.role -cne 'ReceiveOnly' -or
        $ObserverSummary.event_log_id -cne $Window.event_log_id -or
        $ObserverSummary.observer_mode -cne 'SchedulerQueuedV3Compat3' -or
        $ObserverSummary.observer_version -cne 'scheduler-receiveonly-queue-v3-compat3' -or
        [bool]$ObserverSummary.queue_overflow -or
        [long]$ObserverSummary.queue_dropped -ne 0 -or
        [long]$ObserverSummary.writer_failures -ne 0 -or
        [long]$ObserverSummary.observer_internal_failures -ne 0 -or
        [long]$ObserverSummary.events_seen -ne [long]$ObserverSummary.events_enqueued -or
        [long]$ObserverSummary.events_enqueued -ne [long]$ObserverSummary.events_written) {
        throw ('NativeInputLifecycleV1 report, run-config, receiver, observer, role, load, or approval binding mismatch for ' + $Case.case_id)
    }
    if (-not [bool]$ObserverSummary.queue_drained -or
        -not [bool]$ObserverSummary.stream_header_flushed -or
        -not [bool]$ObserverSummary.events_flushed -or
        [long]$ObserverSummary.observer_startup_failures -ne 0) {
        throw ('NativeInputLifecycleV1 ReceiveOnly observer did not report a clean drained flush: ' + $Case.case_id)
    }
    $events = @($Window.raw_events | Where-Object { $_.kind -in @('key_press', 'key_release') })
    if ($events.Count -ne @($Window.raw_events).Count) {
        throw ('NativeInputLifecycleV1 receiver window contains a non-key or system-key event: ' + $Case.case_id)
    }
    if ($events.Count -ne [long]$ObserverSummary.events_written) {
        throw ('NativeInputLifecycleV1 ReceiveOnly event count does not reconcile with the observer for ' + $Case.case_id)
    }
    $allowedScanCodes = @(0x15,0x16,0x17,0x18,0x19,0x23,0x24,0x25,0x26,0x27,0x31,0x32,0x33,0x34,0x35)
    if (@($events | Where-Object { [int]$_.scan_code -notin $allowedScanCodes }).Count -gt 0) {
        throw ('NativeInputLifecycleV1 receiver observed an out-of-scope scan code for ' + $Case.case_id)
    }
    $held = @{}
    $downEvents = [System.Collections.Generic.List[object]]::new()
    $upEvents = [System.Collections.Generic.List[object]]::new()
    $eventSequences = [System.Collections.Generic.HashSet[long]]::new()
    $previousSequence = $null
    foreach ($event in $events) {
        $sequence = [long]$event.sequence
        if (-not $eventSequences.Add($sequence) -or ($null -ne $previousSequence -and $sequence -ne ($previousSequence + 1))) {
            throw ('NativeInputLifecycleV1 receiver event sequence contains a duplicate or gap: ' + $Case.case_id)
        }
        if ([string]$event.event_log_id -cne [string]$RunConfig.receiver_runtime_admission.event_log_id -or
            [string]$event.role -cne 'ReceiveOnly' -or
            [string]$event.observer_mode -cne 'SchedulerQueuedV3Compat3' -or
            [string]$event.observer_version -cne 'scheduler-receiveonly-queue-v3-compat3' -or
            [long]$event.target_pid -ne [long]$RunConfig.receiver_runtime_admission.pid -or
            [long]$event.target_hwnd -ne [long]$RunConfig.receiver_runtime_admission.hwnd -or
            [long]$event.foreground_pid -ne [long]$RunConfig.receiver_runtime_admission.pid -or
            [long]$event.foreground_hwnd -ne [long]$RunConfig.receiver_runtime_admission.hwnd) {
            throw ('NativeInputLifecycleV1 receiver event is not from the admitted foreground sink identity: ' + $Case.case_id)
        }
        $previousSequence = $sequence
        $scanCode = [int]$event.scan_code
        $qpc = [long]$event.observed_qpc_ticks
        if ($qpc -le 0) { throw ('NativeInputLifecycleV1 receiver event omitted its QPC timestamp: ' + $Case.case_id) }
        if ($event.kind -eq 'key_press') {
            if ($held.ContainsKey($scanCode)) { throw ('NativeInputLifecycleV1 receiver observed duplicate Down before Up: ' + $Case.case_id) }
            $held[$scanCode] = $event
            $downEvents.Add($event)
        } else {
            if (-not $held.ContainsKey($scanCode)) { throw ('NativeInputLifecycleV1 receiver observed an unpaired Up: ' + $Case.case_id) }
            $down = $held[$scanCode]
            if ($qpc -le [long]$down.observed_qpc_ticks) { throw ('NativeInputLifecycleV1 receiver Up QPC does not follow its Down: ' + $Case.case_id) }
            $event | Add-Member -NotePropertyName paired_down_event -NotePropertyValue $down -Force
            $upEvents.Add($event)
            $held.Remove($scanCode)
        }
    }
    if ($held.Count -ne 0) { throw ('NativeInputLifecycleV1 receiver has a residual held key: ' + $Case.case_id) }
    if ($Report.status -cne 'PASS' -or
        [long]$details.expected_sink_event_count -ne [long]$Case.expected_total_observer_events -or
        [long]$details.observed_sink_event_count -ne [long]$Case.expected_total_observer_events -or
        [long]$Window.expected_event_count -ne [long]$Case.expected_total_observer_events -or
        [long]$Window.observed_event_count -ne [long]$Case.expected_total_observer_events -or
        [long]$ObserverSummary.events_written -ne [long]$Case.expected_total_observer_events) {
        throw ('NativeInputLifecycleV1 row did not match its frozen event-window count: ' + $Case.case_id)
    }
    $receiverMetrics = $null
    if ($Case.case_kind -eq 'performance') {
        $expectedDirectionCount = 150 * [int]$Case.pilot_chord_width
        $expectedTotal = 300 * [int]$Case.pilot_chord_width
        $expectedUpSlotCount = 150 * [int]$Case.pilot_chord_width
        $telemetry = $details.native_timing_telemetry
        $traceRecords = @($telemetry.records)
        $upSlotRecords = @($telemetry.up_slot_records)
        $pressCount = @($events | Where-Object kind -eq 'key_press').Count
        $releaseCount = @($events | Where-Object kind -eq 'key_release').Count
        $expectedPerKey = 10 * [int]$Case.pilot_chord_width
        $keyCounts = @($events | Group-Object scan_code)
        if ($Report.status -cne 'PASS' -or
            [int]$details.expected_sink_event_count -ne $expectedTotal -or
            [int]$details.observed_sink_event_count -ne $expectedTotal -or
            [int]$Window.expected_event_count -ne $expectedTotal -or
            [int]$Window.observed_event_count -ne $expectedTotal -or
            $pressCount -ne $expectedDirectionCount -or $releaseCount -ne $expectedDirectionCount -or
            $keyCounts.Count -ne 15 -or
            @($keyCounts | Where-Object {
                @($_.Group | Where-Object kind -eq 'key_press').Count -ne $expectedPerKey -or
                @($_.Group | Where-Object kind -eq 'key_release').Count -ne $expectedPerKey
            }).Count -ne 0 -or
            [long]$details.production_hold_floor_violation_count -ne 0 -or
            [long]$details.production_forensics_anomaly_count -ne 0 -or
            [long]$details.production_structural_anomaly_count -ne 0 -or
            [long]$details.production_same_key_overlap_forensics_count -ne 0 -or
            [long]$details.production_anchor_overwrite_count -ne 0 -or
            [long]$details.production_unmatched_up_count -ne 0 -or
            [long]$details.keys_dropped -ne 0 -or [long]$details.chord_split_events -ne 0 -or
            [long]$details.sendinput_partial_events -ne 0 -or
            [long]$details.sendinput_zero_progress_failures -ne 0 -or
            -not [bool]$details.native_timing_telemetry_available -or
            $null -eq $telemetry -or
            [long]$RunConfig.configured_H_us -ne [long]$Case.configured_H_us -or
            [long]$details.scenario_hold_us -ne [long]$Case.configured_H_us -or
            [long]$telemetry.qpc_frequency_hz -ne [long]$ObserverSummary.qpc_frequency_hz -or
            [string]$telemetry.timing_semantics.sender_completion_boundary -cne 'sendinput_completion_qpc' -or
            [bool]$telemetry.truncated -or [long]$telemetry.dropped -ne 0 -or
            [long]$telemetry.observer_queue_dropped -ne 0 -or
            [long]$telemetry.attempted -ne 300 -or [long]$telemetry.accepted -ne 300 -or
            $traceRecords.Count -ne 300 -or
            [string]$telemetry.up_slot_accounting_status -cne 'valid' -or
            [long]$telemetry.up_slot_records_expected -ne $expectedUpSlotCount -or
            [long]$telemetry.up_slot_records_dropped -ne 0 -or
            [long]$telemetry.up_slot_records_not_captured_by_mode -ne 0 -or
            $upSlotRecords.Count -ne $expectedUpSlotCount) {
            throw ('NativeInputLifecycleV1 timed performance row failed its exact 150-onset event, hold-floor, or anomaly oracle: ' + $Case.case_id)
        }
        $telemetryFrequency = [long]$telemetry.qpc_frequency_hz
        $holdTicks = [long][Math]::Ceiling([double]$Case.configured_H_us * [double]$telemetryFrequency / 1000000.0)
        $downByAction = @{}
        $upTraceByAction = @{}
        $upRecordIndexes = [System.Collections.Generic.HashSet[int]]::new()
        for ($traceIndex = 0; $traceIndex -lt $traceRecords.Count; $traceIndex++) {
            $trace = $traceRecords[$traceIndex]
            if ([int]$trace.trace_record_index -ne $traceIndex -or
                [bool]$trace.transport_anomaly -or [int]$trace.send_status -ne 0 -or
                [int]$trace.sent_count -ne [int]$trace.requested_count -or
                [int]$trace.sent_count -ne [int]$Case.pilot_chord_width -or
                -not [bool]$trace.sendinput_completion_qpc_available -or
                -not [bool]$trace.physical_eligibility_qpc_available) {
                throw ('NativeInputLifecycleV1 sender trace is incomplete, anomalous, or not bound to a complete chord packet: ' + $Case.case_id)
            }
            $downMask = [long]$trace.down_mask
            $upMask = [long]$trace.up_mask
            if ($downMask -ne 0 -and $upMask -eq 0) {
                $actionIndex = [int]$trace.source_action_index
                if ($downByAction.ContainsKey($actionIndex) -or
                    [long]$trace.physical_eligibility_qpc_ticks -lt [long]$trace.authored_offset_ticks) {
                    throw ('NativeInputLifecycleV1 sender Down trace has duplicate attribution or invalid authored epoch: ' + $Case.case_id)
                }
                $epoch = [long]$trace.physical_eligibility_qpc_ticks - [long]$trace.authored_offset_ticks
                $downByAction[$actionIndex] = [pscustomobject]@{
                    epoch_qpc = $epoch
                    completion_qpc = [long]$trace.sendinput_completion_qpc_ticks
                    authored_offset_ticks = [long]$trace.authored_offset_ticks
                    down_mask = $downMask
                }
            } elseif ($upMask -ne 0 -and $downMask -eq 0) {
                $actionIndex = [int]$trace.source_action_index
                if ($upTraceByAction.ContainsKey($actionIndex)) {
                    throw ('NativeInputLifecycleV1 sender trace contains duplicate Up attribution for one authored chord: ' + $Case.case_id)
                }
                $upTraceByAction[$actionIndex] = $traceIndex
                [void]$upRecordIndexes.Add($traceIndex)
            } else {
                throw ('NativeInputLifecycleV1 performance trace contains an unexpected mixed or empty packet: ' + $Case.case_id)
            }
        }
        if ($downByAction.Count -ne 150 -or $upRecordIndexes.Count -ne 150 -or $upTraceByAction.Count -ne 150) {
            throw ('NativeInputLifecycleV1 sender trace did not retain all 150 Down and Up packet records: ' + $Case.case_id)
        }
        $canonicalScans = @(0x15,0x16,0x17,0x18,0x19,0x23,0x24,0x25,0x26,0x27,0x31,0x32,0x33,0x34,0x35)
        $slotsByAction = @{}
        $uniqueActionSlots = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
        foreach ($slotRecord in $upSlotRecords) {
            $slot = [int]$slotRecord.slot
            $actionIndex = [int]$slotRecord.source_action_index
            $traceIndex = [int]$slotRecord.trace_record_index
            if ($actionIndex -lt 0 -or $actionIndex -ge 150 -or
                $slot -lt 0 -or $slot -ge $canonicalScans.Count -or
                [int]$slotRecord.scan_code -ne $canonicalScans[$slot] -or
                -not [bool]$slotRecord.confirmed -or
                -not $upRecordIndexes.Contains($traceIndex) -or
                -not $downByAction.ContainsKey($actionIndex) -or
                -not $upTraceByAction.ContainsKey($actionIndex) -or
                [int]$upTraceByAction[$actionIndex] -ne $traceIndex -or
                -not $uniqueActionSlots.Add(('{0}/{1}' -f $actionIndex, $slot))) {
                throw ('NativeInputLifecycleV1 Up-slot telemetry has missing or out-of-scope authored-slot attribution: ' + $Case.case_id)
            }
            if (-not $slotsByAction.ContainsKey($actionIndex)) {
                $slotsByAction[$actionIndex] = [System.Collections.Generic.List[int]]::new()
            }
            $slotsByAction[$actionIndex].Add($slot)
            $bit = [long][Math]::Pow(2, $slot)
            $down = $downByAction[$actionIndex]
            $upTrace = $traceRecords[$traceIndex]
            $expectedNotBeforeOffset = [long]$down.completion_qpc - [long]$down.epoch_qpc + $holdTicks
            $absoluteFloor = [long]$down.epoch_qpc + [long]$slotRecord.up_not_before_offset_ticks
            $expectedFloorDisplacement = [Math]::Max(0L, [long]$slotRecord.up_not_before_offset_ticks - [long]$slotRecord.authored_offset_ticks)
            if (($down.down_mask -band $bit) -eq 0 -or
                ($upTrace.up_mask -band $bit) -eq 0 -or
                [long]$down.down_mask -ne [long]$upTrace.up_mask -or
                [int]$upTrace.source_action_index -ne $actionIndex -or
                [long]$slotRecord.authored_offset_ticks -ne ([long]$down.authored_offset_ticks + $holdTicks) -or
                [long]$upTrace.authored_offset_ticks -ne [long]$slotRecord.authored_offset_ticks -or
                [long]$slotRecord.up_not_before_offset_ticks -ne $expectedNotBeforeOffset -or
                [long]$slotRecord.floor_displacement_ticks -ne $expectedFloorDisplacement -or
                $null -eq $slotRecord.pre_call_qpc_ticks -or
                [long]$slotRecord.pre_call_qpc_ticks -lt $absoluteFloor -or
                $null -eq $slotRecord.residual_ticks -or
                [long]$slotRecord.residual_ticks -ne ([long]$slotRecord.pre_call_qpc_ticks - ([long]$down.epoch_qpc + [long]$slotRecord.authored_offset_ticks + [long]$slotRecord.floor_displacement_ticks)) -or
                [long]$slotRecord.completion_qpc_ticks -ne [long]$upTrace.sendinput_completion_qpc_ticks -or
                [long]$slotRecord.completion_qpc_ticks -le [long]$slotRecord.pre_call_qpc_ticks -or
                ([long]$upTrace.hold_floor_mask -band $bit) -eq 0) {
                throw ('NativeInputLifecycleV1 did not prove the per-key musical Up was completion-anchored at configured H: ' + $Case.case_id)
            }
        }
        for ($actionIndex = 0; $actionIndex -lt 150; $actionIndex++) {
            if (-not $downByAction.ContainsKey($actionIndex) -or
                -not $upTraceByAction.ContainsKey($actionIndex) -or
                -not $slotsByAction.ContainsKey($actionIndex) -or
                $slotsByAction[$actionIndex].Count -ne [int]$Case.pilot_chord_width) {
                throw ('NativeInputLifecycleV1 authored chord is missing or has duplicate Up-slot evidence: ' + $Case.case_id)
            }
            $slotMask = 0L
            foreach ($slot in $slotsByAction[$actionIndex]) { $slotMask = $slotMask -bor [long][Math]::Pow(2, $slot) }
            $upTrace = $traceRecords[[int]$upTraceByAction[$actionIndex]]
            if ($slotMask -ne [long]$downByAction[$actionIndex].down_mask -or
                $slotMask -ne [long]$upTrace.up_mask) {
                throw ('NativeInputLifecycleV1 Up-slot evidence does not cover the exact authored chord mask: ' + $Case.case_id)
            }
        }
        if ([long]$ObserverSummary.handler_latency_count -ne $expectedTotal -or
            [long]$ObserverSummary.handler_latency_sample_count -ne $expectedTotal -or
            [long]$ObserverSummary.handler_latency_sample_dropped -ne 0 -or
            $null -eq $ObserverSummary.handler_latency_p50_us -or
            $null -eq $ObserverSummary.handler_latency_p95_us -or
            $null -eq $ObserverSummary.handler_latency_p99_us -or
            $null -eq $ObserverSummary.handler_latency_max_us) {
            throw ('NativeInputLifecycleV1 performance row has incomplete ReceiveOnly handler-latency samples: ' + $Case.case_id)
        }
        $frequency = [double]$ObserverSummary.qpc_frequency_hz
        $holds = @($upEvents | ForEach-Object { ([long]$_.observed_qpc_ticks - [long]$_.paired_down_event.observed_qpc_ticks) * 1000000.0 / $frequency })
        $downSkews = [System.Collections.Generic.List[double]]::new()
        $commonHolds = [System.Collections.Generic.List[double]]::new()
        $width = [int]$Case.pilot_chord_width
        for ($onset = 0; $onset -lt 150; $onset++) {
            $chordDowns = @($downEvents | Select-Object -Skip ($onset * $width) -First $width)
            if ($chordDowns.Count -ne $width -or @($chordDowns | Group-Object scan_code).Count -ne $width) {
                throw ('NativeInputLifecycleV1 receiver Down events do not form the planned chord geometry: ' + $Case.case_id)
            }
            $ticks = @($chordDowns | ForEach-Object { [long]$_.observed_qpc_ticks })
            $downSkews.Add((([double](($ticks | Measure-Object -Maximum).Maximum) - [double](($ticks | Measure-Object -Minimum).Minimum)) * 1000000.0 / $frequency))
            $chordHolds = @($upEvents | Where-Object { [long]$_.paired_down_event.sequence -in @($chordDowns | ForEach-Object { [long]$_.sequence }) } |
                ForEach-Object { ([long]$_.observed_qpc_ticks - [long]$_.paired_down_event.observed_qpc_ticks) * 1000000.0 / $frequency })
            if ($chordHolds.Count -ne $width) { throw ('NativeInputLifecycleV1 receiver hold projection omitted a key in a chord: ' + $Case.case_id) }
            $commonHolds.Add([double](($chordHolds | Measure-Object -Average).Average))
        }
        $percentiles = {
            param([double[]]$Values)
            $orderedValues = @($Values | Sort-Object)
            $n = $orderedValues.Count
            $quantile = { param([double]$p) if ($n -eq 0) { return $null }; $orderedValues[[Math]::Max(0, [int][Math]::Ceiling($p * $n) - 1)] }
            [ordered]@{ p50 = & $quantile 0.50; p95 = & $quantile 0.95; p99 = & $quantile 0.99; max = if ($n) { $orderedValues[-1] } else { $null }; sample_count = $n; quantile = 'nearest_rank_ceiling' }
        }
        $observerLatency = [ordered]@{
            p50 = $ObserverSummary.handler_latency_p50_us; p95 = $ObserverSummary.handler_latency_p95_us
            p99 = $ObserverSummary.handler_latency_p99_us; max = $ObserverSummary.handler_latency_max_us
            sample_count = [long]$ObserverSummary.handler_latency_sample_count
            sample_dropped = [long]$ObserverSummary.handler_latency_sample_dropped
            timestamp_definition = 'ReceiveOnly WindowProc QPC to queued observer handler completion'
        }
        $receiverMetrics = [ordered]@{
            per_key_receive_hold_us = & $percentiles ([double[]]$holds)
            chord_common_receive_hold_us = & $percentiles ($commonHolds.ToArray())
            down_chord_receive_skew_us = & $percentiles ($downSkews.ToArray())
            observer_handler_latency_us = $observerLatency
            hold_timestamp_definition = 'ReceiveOnly key message observed QPC; describes receiver arrival interval, not sender completion-anchored H'
            skew_timestamp_definition = 'max minus min observed QPC within each authored Down chord'
        }
    } elseif ($Case.case_kind -ne 'safety' -or
        [string]::IsNullOrWhiteSpace([string]$Case.expected_safety_contract)) {
        throw ('NativeInputLifecycleV1 row has no supported performance/safety projection: ' + $Case.case_id)
    } else {
        $controlActions = $details.control_actions
        $expectedSafetyDown = [int]$Case.expected_down_events
        $expectedSafetyUp = [int]$Case.expected_up_events
        $pressCount = @($events | Where-Object kind -eq 'key_press').Count
        $releaseCount = @($events | Where-Object kind -eq 'key_release').Count
        $scenarioCorrect = switch ([string]$Case.scenario) {
            'focus-return-no-resume' {
                [bool]$details.focus_gate_observed -and [long]$details.focus_probe_event_count -eq 0 -and
                    [long]$details.final_gate_target_changes -eq 0 -and [bool]$controlActions.stop_requested -and
                    -not [bool]$controlActions.resume_requested
            }
            'pause-resume-active-cleanup' {
                [bool]$controlActions.first_physical_commit_observed -and [bool]$controlActions.pause_observed -and
                    [bool]$controlActions.pause_cleanup_verified -and [bool]$controlActions.resume_requested -and
                    ([long]$controlActions.pause_cleanup_obligation_mask -band 1) -ne 0 -and
                    [long]$controlActions.resume_worker_commit_qpc_ticks -gt [long]$controlActions.pause_cleanup_verified_qpc_ticks -and
                    [long]$details.expected_down_key_count -eq 2 -and [long]$details.expected_up_key_count -eq 2
            }
            'stop-cleanup' {
                [bool]$controlActions.first_physical_commit_observed -and [bool]$controlActions.stop_requested -and
                    [string]$details.outcome -ceq 'quit' -and [long]$details.release_outcome.attempted_mask -band 1
            }
            'skip-cleanup' {
                [bool]$controlActions.first_physical_commit_observed -and [bool]$controlActions.skip_requested -and
                    [string]$details.outcome -ceq 'skipped' -and [long]$details.release_outcome.attempted_mask -band 1
            }
            'cleanup-full-release' {
                [long]$details.release_outcome.attempted_mask -eq 32767 -and
                    [long]$details.release_outcome.attempts -ge 1 -and [bool]$details.release_outcome.released_successfully
            }
            'supervisor-lease-expiry' {
                [string]$details.terminal_trigger_reason -ceq 'supervisor_lease_expired' -and
                    [long]$details.final_gate_lease_expirations -gt 0 -and
                    [long]$details.independent_helper_liveness_ticks -gt 0 -and $events.Count -eq 0 -and
                    [long]$details.precision_packet_attempts -eq 0
            }
            default { $false }
        }
        if ($Report.status -cne 'PASS' -or -not $scenarioCorrect -or
            $pressCount -ne $expectedSafetyDown -or $releaseCount -ne $expectedSafetyUp -or
            [long]$details.expected_down_key_count -ne [int]$Case.expected_down_key_count -or
            [long]$details.expected_up_key_count -ne [int]$Case.expected_up_key_count -or
            [long]$details.active_count -ne 0 -or [long]$details.possibly_active_count -ne 0 -or
            [long]$details.final_release_obligation_mask -ne 0 -or
            [long]$details.production_forensics_anomaly_count -ne 0 -or
            [long]$details.production_structural_anomaly_count -ne 0 -or
            [long]$details.sendinput_partial_events -ne 0 -or
            [long]$details.sendinput_zero_progress_failures -ne 0) {
            throw ('NativeInputLifecycleV1 safety row failed its scenario-specific disposition or cleanup oracle: ' + $Case.case_id)
        }
    }
    if ($Case.scenario -eq 'focus-return-no-resume' -and @($FocusProbeEvents).Count -ne 0) {
        throw ('NativeInputLifecycleV1 focus probe received input during the no-resume safety row: ' + $Case.case_id)
    }
    [pscustomobject][ordered]@{
        case_id = [string]$Case.case_id
        role = [string]$Case.role
        load = [string]$Case.load
        report_status = [string]$Report.status
        expected_observer_events = if ($Case.case_kind -eq 'performance') { 300 * [int]$Case.pilot_chord_width } else { $null }
        observed_observer_events = [long]$ObserverSummary.events_written
        receiver_metrics = $receiverMetrics
        correctness_projection = if ($Case.case_kind -eq 'performance') { 'EXACT_ONSET_EVENT_COUNTS_AND_CLEAN_OBSERVER' } else { [string]$Case.expected_safety_contract }
        disposition = if ($Case.case_kind -eq 'performance') { 'PASS' } else { 'SCENARIO_SPECIFIC_REVIEW_REQUIRED' }
    }
}

function New-NativeInputLifecycleV1RoleBinding {
    param(
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$Role,
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] [string]$ReceiverHostSha256
    )
    $entries = @($Manifest.runner_script_provenance)
    $caseRunner = @($entries | Where-Object source_path -ceq 'scripts/run_native_acceptance_case.ps1')
    $qualifier = @($entries | Where-Object source_path -ceq 'scripts/qualify_dispatch_core.ps1')
    $receiver = @($entries | Where-Object source_path -ceq 'scripts/native_acceptance_sink.ps1')
    foreach ($entry in @($caseRunner + $qualifier + $receiver)) {
        if ([string]$entry.sha256 -notmatch '^[0-9a-f]{64}$') {
            throw ('NativeInputLifecycleV1 role manifest lacks a valid runner/receiver SHA-256 for ' + $entry.source_path)
        }
    }
    if ($caseRunner.Count -ne 1 -or $qualifier.Count -ne 1 -or $receiver.Count -ne 1 -or
        $ReceiverHostSha256 -notmatch '^[0-9a-f]{64}$') {
        throw 'NativeInputLifecycleV1 role requires exactly one runner, qualifier, receiver, and receiver-host hash'
    }
    [ordered]@{
        role = $Role
        source_revision = [string]$Manifest.source_revision
        source_tree = [string]$Manifest.source_tree_sha
        source_tree_clean = [bool]$Manifest.source_tree_clean
        cargo_lock_sha256 = [string]$Manifest.cargo_lock_sha256
        binary_sha256 = [string]$Manifest.binary_sha256
        manifest_sha256 = [string]$Manifest.manifest_sha256
        target = [string]$Manifest.target
        rustc_version = [string]$Manifest.rustc_version
        cargo_version = [string]$Manifest.cargo_version
        source_branch = [string]$Manifest.source_branch
        case_runner_sha256 = [string]$caseRunner[0].sha256
        qualifier_sha256 = [string]$qualifier[0].sha256
        receiver_script_sha256 = [string]$receiver[0].sha256
        receiver_host_sha256 = $ReceiverHostSha256
    }
}

function Get-NativeInputLifecycleV1MachineContext {
    $os = Get-CimInstance Win32_OperatingSystem
    $identity = [System.Security.Principal.WindowsIdentity]::GetCurrent()
    $machineGuid = [string](Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Cryptography' -Name MachineGuid).MachineGuid
    if ([string]::IsNullOrWhiteSpace($machineGuid)) { throw 'NativeInputLifecycleV1 could not identify the current machine' }
    $machineGuidBytes = [System.Text.Encoding]::UTF8.GetBytes($machineGuid)
    $machineGuidSha = [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($machineGuidBytes)).ToLowerInvariant()
    $machineNameSha = [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData([System.Text.Encoding]::UTF8.GetBytes([Environment]::MachineName))).ToLowerInvariant()
    $userSidSha = [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData([System.Text.Encoding]::UTF8.GetBytes([string]$identity.User.Value))).ToLowerInvariant()
    [ordered]@{
        machine_name_sha256 = $machineNameSha
        machine_guid_sha256 = $machineGuidSha
        windows_build = [string]$os.BuildNumber
        user_sid_sha256 = $userSidSha
        session_id = [int](Get-Process -Id $PID).SessionId
        session_name = [string]$env:SESSIONNAME
        boot_time_utc = $os.LastBootUpTime.ToUniversalTime().ToString('O')
        user_interactive = [bool][Environment]::UserInteractive
    }
}

function Get-NativeInputLifecycleV1OwnerBindingSha256 {
    param([Parameter(Mandatory)] $Plan, [Parameter(Mandatory)] $Receipt, [Parameter(Mandatory)] [string]$Stage)
    $roleFields = @('role','source_revision','source_tree','source_tree_clean','cargo_lock_sha256',
        'binary_sha256','manifest_sha256','target','rustc_version','cargo_version','source_branch',
        'case_runner_sha256','qualifier_sha256','receiver_script_sha256','receiver_host_sha256')
    $roleRows = [System.Collections.Generic.List[object]]::new()
    foreach ($roleName in @('Baseline','Candidate')) {
        $binding = @($Plan.role_bindings | Where-Object role -ceq $roleName)
        if ($binding.Count -ne 1) { throw ('NativeInputLifecycleV1 owner digest cannot bind unique ' + $roleName + ' artifacts') }
        $row = [ordered]@{}
        foreach ($field in $roleFields) { $row[$field] = $binding[0].$field }
        $roleRows.Add($row)
    }
    $scope = $Receipt.execution_scope
    $payload = [ordered]@{
        schema_version = 1
        qualification_profile = 'NativeInputLifecycleV1'
        stage = $Stage
        plan_sha256 = [string]$Receipt.plan_sha256
        source_revision = [string]$Plan.generated_from.source_revision
        source_tree = [string]$Plan.generated_from.source_tree
        machine_session_context = $Plan.machine_session_context
        role_bindings = $roleRows.ToArray()
        receiver = [ordered]@{
            role = [string]$Receipt.receiver.role; target_class = [string]$Receipt.receiver.target_class
            target_name = [string]$Receipt.receiver.target_name; game_target = [bool]$Receipt.receiver.game_target
            input_policy = [string]$Receipt.receiver.input_policy; observer_version = [string]$Receipt.receiver.observer_version
            event_schema_version = [int]$Receipt.receiver.event_schema_version
            script_sha256 = [string]$Receipt.receiver.script_sha256; host_sha256 = [string]$Receipt.receiver.host_sha256
        }
        focus_probe = if ($Receipt.focus_probe) { [ordered]@{
            role = [string]$Receipt.focus_probe.role; target_class = [string]$Receipt.focus_probe.target_class
            game_target = [bool]$Receipt.focus_probe.game_target
            script_sha256 = [string]$Receipt.focus_probe.script_sha256; host_sha256 = [string]$Receipt.focus_probe.host_sha256
        } } else { $null }
        execution_scope = [ordered]@{
            profile = [string]$scope.profile; stage = [string]$scope.stage
            case_ids = @($scope.case_ids | ForEach-Object { [string]$_ })
            canonical_scan_codes = @($scope.canonical_scan_codes | ForEach-Object { [string]$_ })
            widths = @($scope.widths | ForEach-Object { [int]$_ })
            game_execution_allowed = [bool]$scope.game_execution_allowed
            receive_only_only = [bool]$scope.receive_only_only
            manual_foreground_only = [bool]$scope.manual_foreground_only
            stop_on_first_failure = [bool]$scope.stop_on_first_failure
            automatic_retry = [bool]$scope.automatic_retry
            other_input_allowed = [bool]$scope.other_input_allowed
            wall_clock_admission_cap_seconds = [int]$scope.wall_clock_admission_cap_seconds
        }
    }
    $json = ConvertTo-Json -InputObject $payload -Depth 16 -Compress
    $bytes = [System.Text.UTF8Encoding]::new($false).GetBytes($json)
    [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
}

function Get-NativeInputLifecycleV1LeaderBindingSha256 {
    param([Parameter(Mandatory)] $Plan, [Parameter(Mandatory)] $Receipt)
    $ownerId = [regex]::Match([string]$Receipt.owner_approval.source_url, '#issuecomment-(\d+)$').Groups[1].Value
    $payload = [ordered]@{
        schema_version = 1
        order_id = [string]$Receipt.leader_execution_order.order_id
        stage = [string]$Receipt.execution_scope.stage
        owner_comment_id = $ownerId
        owner_binding_sha256 = [string]$Receipt.owner_approval.binding_sha256
        plan_sha256 = [string]$Receipt.plan_sha256
        source_revision = [string]$Plan.generated_from.source_revision
        source_tree = [string]$Plan.generated_from.source_tree
        case_ids = @($Receipt.execution_scope.case_ids | ForEach-Object { [string]$_ })
    }
    $json = ConvertTo-Json -InputObject $payload -Depth 8 -Compress
    $bytes = [System.Text.UTF8Encoding]::new($false).GetBytes($json)
    [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
}

function Get-NativeInputLifecycleV1VerifiedIssueEvidence {
    param([Parameter(Mandatory)] $Plan, [Parameter(Mandatory)] $Receipt)
    $ownerUrl = [string]$Receipt.owner_approval.source_url
    $leaderUrl = [string]$Receipt.leader_execution_order.source_url
    $ownerMatch = [regex]::Match($ownerUrl, '^https://github\.com/pumni/Sky-Auto-Player/issues/708#issuecomment-(\d+)$')
    $leaderMatch = [regex]::Match($leaderUrl, '^https://github\.com/pumni/Sky-Auto-Player/issues/708#issuecomment-(\d+)$')
    if (-not $ownerMatch.Success -or -not $leaderMatch.Success -or $ownerMatch.Groups[1].Value -eq $leaderMatch.Groups[1].Value) {
        throw 'NativeInputLifecycleV1 approvals must reference two distinct exact Issue #708 comments'
    }
    $headers = @{
        Accept = 'application/vnd.github+json'
        'X-GitHub-Api-Version' = '2022-11-28'
        'User-Agent' = 'Sky-Auto-Player-NativeInputLifecycleV1'
    }
    try {
        $ownerComment = Invoke-RestMethod -Method Get -Uri ('https://api.github.com/repos/pumni/Sky-Auto-Player/issues/comments/' + $ownerMatch.Groups[1].Value) -Headers $headers -TimeoutSec 15 -ErrorAction Stop
        $leaderComment = Invoke-RestMethod -Method Get -Uri ('https://api.github.com/repos/pumni/Sky-Auto-Player/issues/comments/' + $leaderMatch.Groups[1].Value) -Headers $headers -TimeoutSec 15 -ErrorAction Stop
    } catch {
        throw ('NativeInputLifecycleV1 could not independently verify approval comments from GitHub: ' + $_.Exception.Message)
    }
    $ownerDigest = Get-NativeInputLifecycleV1OwnerBindingSha256 -Plan $Plan -Receipt $Receipt -Stage ([string]$Receipt.execution_scope.stage)
    $leaderDigest = Get-NativeInputLifecycleV1LeaderBindingSha256 -Plan $Plan -Receipt $Receipt
    $ownerCreated = [DateTimeOffset]::Parse([string]$ownerComment.created_at).ToUniversalTime()
    $leaderCreated = [DateTimeOffset]::Parse([string]$leaderComment.created_at).ToUniversalTime()
    if ([long]$ownerComment.id -ne [long]$ownerMatch.Groups[1].Value -or
        [long]$leaderComment.id -ne [long]$leaderMatch.Groups[1].Value -or
        [string]$ownerComment.html_url -cne $ownerUrl -or [string]$leaderComment.html_url -cne $leaderUrl -or
        [string]$ownerComment.issue_url -cne 'https://api.github.com/repos/pumni/Sky-Auto-Player/issues/708' -or
        [string]$leaderComment.issue_url -cne 'https://api.github.com/repos/pumni/Sky-Auto-Player/issues/708' -or
        [string]$ownerComment.user.login -cne [string]$Receipt.owner_approval.owner -or
        [string]::IsNullOrWhiteSpace([string]$Receipt.leader_execution_order.leader) -or
        [string]$leaderComment.user.login -cne [string]$Receipt.leader_execution_order.leader -or
        [string]$ownerComment.author_association -cne 'OWNER' -or
        [string]$leaderComment.author_association -cne 'OWNER' -or
        $ownerCreated -ge $leaderCreated -or
        [string]$Receipt.owner_approval.binding_sha256 -cne $ownerDigest -or
        [string]$Receipt.leader_execution_order.binding_sha256 -cne $leaderDigest -or
        [string]$ownerComment.body -notmatch ('(?m)^NATIVE_INPUT_LIFECYCLE_V1_OWNER_APPROVAL_V1 sha256=' + [regex]::Escape($ownerDigest) + '$') -or
        [string]$leaderComment.body -notmatch ('(?m)^NATIVE_INPUT_LIFECYCLE_V1_LEADER_EXECUTION_ORDER_V1 sha256=' + [regex]::Escape($leaderDigest) + '$')) {
        throw 'NativeInputLifecycleV1 receipt is synthetic, stale, misordered, or does not match the independently fetched approval comments and exact scope'
    }
    [pscustomobject][ordered]@{
        status = 'VERIFIED_FROM_GITHUB'
        owner_comment_id = [long]$ownerComment.id
        owner_login = [string]$ownerComment.user.login
        owner_author_association = [string]$ownerComment.author_association
        owner_created_at = $ownerCreated.ToString('O')
        owner_binding_sha256 = $ownerDigest
        leader_comment_id = [long]$leaderComment.id
        leader_login = [string]$leaderComment.user.login
        leader_author_association = [string]$leaderComment.author_association
        leader_created_at = $leaderCreated.ToString('O')
        leader_binding_sha256 = $leaderDigest
    }
}

function Assert-NativeInputLifecycleV1ExecutionApproval {
    param(
        [Parameter(Mandatory)] $Plan,
        [Parameter(Mandatory)] $Receipt,
        [Parameter(Mandatory)] [string]$ActualReceiptSha256,
        [Parameter(Mandatory)] [string]$ExpectedReceiptSha256,
        [Parameter(Mandatory)] [string]$PlanSha256,
        [Parameter(Mandatory)] [ValidateSet('Canary', 'Final')] [string]$Stage,
        [Parameter(Mandatory)] [string]$CaseId,
        [Parameter(Mandatory)] $MachineContext,
        [Parameter(Mandatory)] $VerifiedIssueEvidence
    )
    if ($ExpectedReceiptSha256 -notmatch '^[0-9a-f]{64}$' -or
        $ActualReceiptSha256 -cne $ExpectedReceiptSha256 -or
        $PlanSha256 -notmatch '^[0-9a-f]{64}$' -or
        $Receipt.schema_version -ne 1 -or
        $Receipt.qualification_profile -cne 'NativeInputLifecycleV1' -or
        $Receipt.plan_sha256 -cne $PlanSha256 -or
        $Receipt.owner_approval.status -cne 'APPROVED' -or
        $Receipt.owner_approval.source_url -notmatch '^https://github\.com/pumni/Sky-Auto-Player/issues/708#issuecomment-[0-9]+$' -or
        [string]::IsNullOrWhiteSpace([string]$Receipt.owner_approval.owner) -or
        $Receipt.leader_execution_order.status -cne 'AUTHORIZED' -or
        $Receipt.leader_execution_order.source_url -notmatch '^https://github\.com/pumni/Sky-Auto-Player/issues/708#issuecomment-[0-9]+$' -or
        [string]::IsNullOrWhiteSpace([string]$Receipt.leader_execution_order.order_id) -or
        $Receipt.leader_execution_order.ordered_after_source_revision -cne $Plan.generated_from.source_revision) {
        throw 'NativeInputLifecycleV1 requires a hash-bound Owner approval receipt and a subsequent Leader execution order bound to this source and plan'
    }
    $scope = $Receipt.execution_scope
    if ($scope.profile -cne 'NativeInputLifecycleV1' -or $scope.stage -cne $Stage -or
        [bool]$scope.game_execution_allowed -or -not [bool]$scope.receive_only_only -or
        -not [bool]$scope.manual_foreground_only -or -not [bool]$scope.stop_on_first_failure -or
        [bool]$scope.automatic_retry -or [bool]$scope.other_input_allowed -or
        [int]$scope.wall_clock_admission_cap_seconds -le 0 -or
        ($Stage -eq 'Canary' -and [int]$scope.wall_clock_admission_cap_seconds -gt 300) -or
        ($Stage -eq 'Final' -and [int]$scope.wall_clock_admission_cap_seconds -gt 7200)) {
        throw 'NativeInputLifecycleV1 Owner/Leader scope is incomplete or exceeds the fail-closed physical boundary'
    }
    $expectedCaseIds = if ($Stage -eq 'Canary') {
        @($Plan.canary_case_ids)
    } else {
        @($Plan.execution_cases | ForEach-Object { [string]$_.case_id })
    }
    if ($Stage -eq 'Final' -and @($Plan.execution_cases | Where-Object execution_eligibility -eq 'NON_COMPARABLE').Count -gt 0) {
        throw 'NativeInputLifecycleV1 Final is blocked while a frozen safety row is NON_COMPARABLE'
    }
    $approvedCaseIds = @($scope.case_ids | ForEach-Object { [string]$_ })
    if (($approvedCaseIds -join '|') -cne ($expectedCaseIds -join '|') -or
        $CaseId -cnotin $approvedCaseIds) {
        throw 'NativeInputLifecycleV1 approval receipt case order or current row does not match the frozen plan stage'
    }
    $stageCases = @($Plan.execution_cases | Where-Object { [string]$_.case_id -cin $expectedCaseIds })
    $expectedWidths = @(
        foreach ($stageCase in $stageCases) {
            if ([string]$stageCase.case_kind -eq 'performance' -and [int]$stageCase.pilot_chord_width -gt 0) {
                [int]$stageCase.pilot_chord_width
            } elseif ([int]$stageCase.expected_down_key_count -gt 0) {
                [int]$stageCase.expected_down_key_count
            }
        }
    ) | Sort-Object -Unique
    $actualWidths = @($scope.widths | ForEach-Object { [int]$_ })
    $keyScope = @($scope.canonical_scan_codes | ForEach-Object { [string]$_ })
    $expectedKeys = @('0x15','0x16','0x17','0x18','0x19','0x23','0x24','0x25','0x26','0x27','0x31','0x32','0x33','0x34','0x35')
    if (($keyScope -join ',') -cne ($expectedKeys -join ',') -or
        ($actualWidths -join ',') -cne ($expectedWidths -join ',') -or
        $actualWidths.Count -ne $expectedWidths.Count) {
        throw 'NativeInputLifecycleV1 approval receipt key or width scope differs from the exact frozen stage rows'
    }
    foreach ($property in @('machine_name_sha256','machine_guid_sha256','windows_build','user_sid_sha256','session_id','session_name','boot_time_utc','user_interactive')) {
        if ([string]$Receipt.machine_session_context.$property -cne [string]$MachineContext[$property] -or
            [string]$Plan.machine_session_context.$property -cne [string]$MachineContext[$property]) {
            throw ('NativeInputLifecycleV1 approval machine/session mismatch: ' + $property)
        }
    }
    if (-not [bool]$MachineContext.user_interactive) {
        throw 'NativeInputLifecycleV1 requires the approved interactive Windows session'
    }
    if ($VerifiedIssueEvidence.status -cne 'VERIFIED_FROM_GITHUB' -or
        [long]$VerifiedIssueEvidence.owner_comment_id -ne [long]([regex]::Match([string]$Receipt.owner_approval.source_url, '#issuecomment-(\d+)$').Groups[1].Value) -or
        [long]$VerifiedIssueEvidence.leader_comment_id -ne [long]([regex]::Match([string]$Receipt.leader_execution_order.source_url, '#issuecomment-(\d+)$').Groups[1].Value) -or
        [string]$VerifiedIssueEvidence.owner_login -cne [string]$Receipt.owner_approval.owner -or
        [string]$VerifiedIssueEvidence.leader_login -cne [string]$Receipt.leader_execution_order.leader -or
        [string]$VerifiedIssueEvidence.owner_author_association -cne 'OWNER' -or
        [string]$VerifiedIssueEvidence.leader_author_association -cne 'OWNER' -or
        [long]$VerifiedIssueEvidence.owner_comment_id -eq [long]$VerifiedIssueEvidence.leader_comment_id -or
        [DateTimeOffset]::Parse([string]$VerifiedIssueEvidence.owner_created_at) -ge [DateTimeOffset]::Parse([string]$VerifiedIssueEvidence.leader_created_at)) {
        throw 'NativeInputLifecycleV1 has no independently verified Owner comment and subsequent Leader order'
    }
    $expectedOwnerDigest = Get-NativeInputLifecycleV1OwnerBindingSha256 -Plan $Plan -Receipt $Receipt -Stage $Stage
    $expectedLeaderDigest = Get-NativeInputLifecycleV1LeaderBindingSha256 -Plan $Plan -Receipt $Receipt
    if ([string]$Receipt.owner_approval.binding_sha256 -cne $expectedOwnerDigest -or
        [string]$Receipt.leader_execution_order.binding_sha256 -cne $expectedLeaderDigest -or
        [string]$VerifiedIssueEvidence.owner_binding_sha256 -cne $expectedOwnerDigest -or
        [string]$VerifiedIssueEvidence.leader_binding_sha256 -cne $expectedLeaderDigest) {
        throw 'NativeInputLifecycleV1 approval comments do not bind the exact plan, role artifacts, machine, receiver, stage, and ordered case scope'
    }
    $bindings = @($Receipt.role_bindings)
    if ($bindings.Count -ne 2) { throw 'NativeInputLifecycleV1 receipt must independently bind both role artifacts' }
    foreach ($role in @('Baseline', 'Candidate')) {
        $planRole = @($Plan.role_bindings | Where-Object role -ceq $role)
        $receiptRole = @($bindings | Where-Object role -ceq $role)
        if ($planRole.Count -ne 1 -or $receiptRole.Count -ne 1) {
            throw ('NativeInputLifecycleV1 receipt is missing unique ' + $role + ' artifact binding')
        }
        foreach ($field in @('source_revision','source_tree','source_tree_clean','cargo_lock_sha256','binary_sha256','manifest_sha256','target','rustc_version','cargo_version','source_branch','case_runner_sha256','qualifier_sha256','receiver_script_sha256','receiver_host_sha256')) {
            if ([string]$receiptRole[0].$field -cne [string]$planRole[0].$field) {
                throw ('NativeInputLifecycleV1 receipt ' + $role + ' binding mismatch: ' + $field)
            }
        }
    }
    $receiver = $Receipt.receiver
    $candidateBinding = @($Plan.role_bindings | Where-Object role -ceq 'Candidate')[0]
    if ($receiver.role -cne 'ReceiveOnly' -or $receiver.target_class -cne 'project-owned-non-game-receive-only' -or
        $receiver.target_name -cne 'Sky Auto Player — Native Acceptance Sink' -or
        [bool]$receiver.game_target -or $receiver.input_policy -cne 'receives_only' -or
        $receiver.observer_version -cne 'scheduler-receiveonly-queue-v3-compat3' -or
        [int]$receiver.event_schema_version -ne 3 -or
        $receiver.script_sha256 -cne $candidateBinding.receiver_script_sha256 -or
        $receiver.host_sha256 -cne $candidateBinding.receiver_host_sha256) {
        throw 'NativeInputLifecycleV1 receiver approval does not bind the exact project-owned ReceiveOnly sink and observer'
    }
    $plannedCase = @($Plan.execution_cases | Where-Object case_id -ceq $CaseId)
    if ($plannedCase.Count -ne 1 -or $plannedCase[0].execution_eligibility -eq 'NON_COMPARABLE') {
        throw 'NativeInputLifecycleV1 current plan row is missing, duplicated, or explicitly NON_COMPARABLE'
    }
    if ($plannedCase[0].scenario -eq 'focus-return-no-resume' -and
        ($null -eq $Receipt.focus_probe -or
            $Receipt.focus_probe.role -cne 'InertFocusProbe' -or
            $Receipt.focus_probe.target_class -cne 'project-owned-inert-focus-probe' -or
            [bool]$Receipt.focus_probe.game_target -or
            $Receipt.focus_probe.script_sha256 -cne $candidateBinding.receiver_script_sha256 -or
            $Receipt.focus_probe.host_sha256 -cne $candidateBinding.receiver_host_sha256)) {
        throw 'NativeInputLifecycleV1 focus-return row requires the separately bound project-owned inert focus probe'
    }
    [pscustomobject][ordered]@{
        status = 'APPROVED_FOR_THIS_ROW'
        stage = $Stage
        case_id = $CaseId
        plan_sha256 = $PlanSha256
        receipt_sha256 = $ActualReceiptSha256
        owner_approval_url = [string]$Receipt.owner_approval.source_url
        leader_order_url = [string]$Receipt.leader_execution_order.source_url
        leader_order_id = [string]$Receipt.leader_execution_order.order_id
        verified_issue_evidence = $VerifiedIssueEvidence
        role_case_runner_sha256 = [string]$candidateBinding.case_runner_sha256
        machine_session_context = $MachineContext
        receiver_script_sha256 = [string]$receiver.script_sha256
        receiver_host_sha256 = [string]$receiver.host_sha256
    }
}

function Assert-NativeInputLifecycleV1AuthoredStreamParityEvidence {
    param(
        [Parameter(Mandatory)] [string]$Path,
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [string]$CandidateRevision,
        [Parameter(Mandatory)] [string]$CandidateTree
    )
    $profile = Get-PlaybackCoreLifecycleProfile -Version 5
    $fullPath = [System.IO.Path]::GetFullPath($Path)
    if (-not (Test-DispatchM3PathOutside -Path $fullPath -RepositoryRoot $RepositoryRoot) -or
        -not (Test-Path -LiteralPath $fullPath -PathType Leaf)) {
        throw 'NativeInputLifecycleV1 authored-stream parity evidence must be an existing external file'
    }
    $evidence = Get-Content -LiteralPath $fullPath -Raw | ConvertFrom-Json
    $expectedDigests = @{
        '1' = 'b0810a9f997ec63598caacc63bc15c798efd86be420a82c22bb396764f4d735a'
        '5' = '81a047f01d0c919b0c6f775e2d175126138203bab6d060deefcc24cc8b4ad1d0'
        '15' = '58c787d47ec23e0d575f4295fd592e4682dd7b537dcc6f25aeddec914b5ea07b'
    }
    $scenarioPath = 'crates/sky_player/src/bin/acceptance/benchmark_schedule_tests.rs'
    $sourceIds = @(
        [pscustomobject]@{ role = 'Baseline'; revision = $profile.BaselineRevision; tree = $profile.BaselineTree; run = $evidence.baseline },
        [pscustomobject]@{ role = 'Candidate'; revision = $CandidateRevision; tree = $CandidateTree; run = $evidence.candidate }
    )
    $fixtureBlobs = @()
    foreach ($source in $sourceIds) {
        if ($source.run.status -ne 'PASS' -or
            $source.run.test_name -ne 'chord_width_pilot_v1_geometry_rotation_digests_and_trace_capacities' -or
            $source.run.source_revision -ne $source.revision -or $source.run.source_tree -ne $source.tree -or
            $source.run.cargo_lock_sha256 -ne $profile.BaselineCargoLockSha256 -or
            $source.run.test_exit_code -ne 0) {
            throw ('NativeInputLifecycleV1 ' + $source.role + ' parity test is missing or bound to the wrong source/lock')
        }
        $blob = (& git -C $RepositoryRoot rev-parse ($source.revision + ':' + $scenarioPath)).Trim()
        if ($LASTEXITCODE -ne 0 -or $blob -notmatch '^[0-9a-f]{40}$' -or
            $source.run.test_source_blob_sha -ne $blob) {
            throw ('NativeInputLifecycleV1 ' + $source.role + ' parity test source blob does not match Git')
        }
        $fixtureBlobs += $blob
        foreach ($width in @(1, 5, 15)) {
            $actual = [string]$source.run.width_digests.([string]$width)
            if ($actual -ne $expectedDigests[[string]$width]) {
                throw ('NativeInputLifecycleV1 ' + $source.role + ' authored stream digest mismatch at width ' + $width)
            }
        }
    }
    if ($evidence.schema_version -ne 1 -or
        $evidence.contract -ne $profile.AuthoredStreamParityContract -or
        $evidence.candidate.cargo_lock_sha256 -ne $profile.BaselineCargoLockSha256 -or
        $fixtureBlobs[0] -ne $fixtureBlobs[1]) {
        throw 'NativeInputLifecycleV1 authored-stream parity evidence contract or shared test source differs'
    }
    [pscustomobject]@{
        path = $fullPath
        sha256 = (Get-FileHash -LiteralPath $fullPath -Algorithm SHA256).Hash.ToLowerInvariant()
        contract = $profile.AuthoredStreamParityContract
        test_name = 'chord_width_pilot_v1_geometry_rotation_digests_and_trace_capacities'
        test_source_blob_sha = $fixtureBlobs[0]
        width_digests = $expectedDigests
        baseline_revision = $profile.BaselineRevision
        baseline_tree = $profile.BaselineTree
        candidate_revision = $CandidateRevision
        candidate_tree = $CandidateTree
        status = 'PASS'
    }
}

function Assert-NativeInputLifecycleV1PlanBinding {
    param(
        [Parameter(Mandatory)] $Plan,
        [Parameter(Mandatory)] $Manifest,
        [Parameter(Mandatory)] [string]$ActualPlanSha256,
        [Parameter(Mandatory)] [string]$ExpectedPlanSha256,
        [Parameter(Mandatory)] [string]$Scenario,
        [Parameter(Mandatory)] [string]$Workload,
        [int]$PilotChordWidth,
        [Parameter(Mandatory)] [string]$CaseId,
        [string]$PairId,
        [string]$PairOrder,
        [ValidateSet('Quiet', 'Contention')] [string]$LoadCondition = 'Quiet',
        [switch]$PreflightOnly,
        [string]$ActualCaseRunnerSha256,
        [string]$ActualQualifierSha256,
        [string]$ActualReceiverScriptSha256,
        [string]$ActualReceiverHostSha256
    )
    $profile = Get-PlaybackCoreLifecycleProfile -Version 5
    $role = [string]$Manifest.source_role
    $binding = @($Plan.role_bindings | Where-Object { $_.role -ceq $role })
    $baselineBinding = @($Plan.role_bindings | Where-Object { $_.role -ceq 'Baseline' })
    $candidateBinding = @($Plan.role_bindings | Where-Object { $_.role -ceq 'Candidate' })
    $performance = $Plan.performance_plan
    $machineContextValid = $null -ne $Plan.machine_session_context -and
        [string]$Plan.machine_session_context.machine_name_sha256 -match '^[0-9a-f]{64}$' -and
        [string]$Plan.machine_session_context.machine_guid_sha256 -match '^[0-9a-f]{64}$' -and
        [string]$Plan.machine_session_context.user_sid_sha256 -match '^[0-9a-f]{64}$' -and
        -not [string]::IsNullOrWhiteSpace([string]$Plan.machine_session_context.windows_build) -and
        [int]$Plan.machine_session_context.session_id -ge 0 -and
        [bool]$Plan.machine_session_context.user_interactive
    $receiverContractValid = $Plan.receiver_contract.role -ceq 'ReceiveOnly' -and
        $Plan.receiver_contract.target_class -ceq 'project-owned-non-game-receive-only' -and
        $Plan.receiver_contract.target_name -ceq 'Sky Auto Player — Native Acceptance Sink' -and
        -not [bool]$Plan.receiver_contract.game_target -and
        $Plan.receiver_contract.input_policy -ceq 'receives_only' -and
        $Plan.receiver_contract.observer_version -ceq $profile.ObserverVersion -and
        [int]$Plan.receiver_contract.event_schema_version -eq $profile.ObserverEventSchemaVersion -and
        $Plan.receiver_contract.foreground_policy -ceq 'manual foreground only; no activation request'
    $schedule = New-NativeInputLifecycleV1CaseSchedule -Profile $profile
    $expectedWidths = @(1, 5, 15)
    $expectedLoads = @('Quiet', 'Contention')
    $performanceMatrixValid = $null -ne $performance -and
        $performance.workload -ceq 'chord-width-pilot-v1' -and
        @($performance.widths).Count -eq $expectedWidths.Count -and
        (@(Compare-Object -ReferenceObject $expectedWidths -DifferenceObject @($performance.widths) -SyncWindow 0)).Count -eq 0 -and
        @($performance.loads).Count -eq $expectedLoads.Count -and
        (@(Compare-Object -ReferenceObject $expectedLoads -DifferenceObject @($performance.loads) -SyncWindow 0)).Count -eq 0 -and
        [int]$performance.pairs_per_width_load_cell -eq 6 -and
        [int]$performance.pair_count -eq $schedule.performance_pair_count -and
        [int]$performance.role_sessions -eq $schedule.performance_role_session_count -and
        [int]$performance.pair_order_count -eq 6 -and
        $performance.pair_order -ceq 'AB/BA alternating' -and
        [int]$performance.onset_count -eq $profile.CharacterizationOnsetCount -and
        [int]$performance.cadence_us -eq $profile.CharacterizationCadenceUs -and
        [int]$performance.sample_seconds -eq $profile.SampleSeconds -and
        [int]$performance.game_fps -eq 60 -and
        [int]$performance.timing_margin_us -eq $profile.PerformanceTimingMarginUs -and
        [int]$performance.configured_H_us -eq 17167 -and
        $performance.observer_mode -ceq $profile.ObserverMode -and
        $performance.observer_version -ceq $profile.ObserverVersion -and
        [int]$performance.expected_width_1_events -eq 300 -and
        [int]$performance.expected_width_5_events -eq 1500 -and
        [int]$performance.expected_width_15_events -eq 4500 -and
        $performance.status -ceq 'PLANNED_NOT_OBSERVED'
    $safetyScenariosValid = $Plan.safety_status -ceq 'PLANNED_NOT_OBSERVED' -and
        (@($Plan.safety_scenarios | ForEach-Object { [string]$_ }) -join '|') -ceq (@($profile.SafetyScenarios) -join '|')
    $actualExecutionCases = @($Plan.execution_cases)
    $actualPreflightCases = @($Plan.preflight_cases)
    $executionCasesValid = $actualExecutionCases.Count -eq $schedule.planned_case_count
    $preflightCasesValid = $actualPreflightCases.Count -eq $schedule.planned_case_count
    $manifestCaseRunner = @($Manifest.runner_script_provenance | Where-Object source_path -ceq 'scripts/run_native_acceptance_case.ps1')
    $manifestQualifier = @($Manifest.runner_script_provenance | Where-Object source_path -ceq 'scripts/qualify_dispatch_core.ps1')
    $manifestReceiver = @($Manifest.runner_script_provenance | Where-Object source_path -ceq 'scripts/native_acceptance_sink.ps1')
    $fields = @('case_id','case_kind','role','cell_id','scenario','workload','pilot_chord_width','load','pair_id','pair_index','pair_order','role_position','game_fps','timing_margin_us','configured_H_us','sample_seconds','onset_count','cadence_us','observer_mode','observer_version','observer_event_schema_version','admission_variant','expected_down_key_count','expected_up_key_count','expected_down_events','expected_up_events','expected_total_observer_events','expected_safety_contract','execution_eligibility','non_comparable_reason')
    for ($caseIndex = 0; $caseIndex -lt $schedule.execution_cases.Count; $caseIndex++) {
        $expectedCase = $schedule.execution_cases[$caseIndex]
        if ([string]$actualExecutionCases[$caseIndex].case_id -cne [string]$expectedCase.case_id -or
            [string]$actualPreflightCases[$caseIndex].case_id -cne [string]$expectedCase.case_id) {
            $executionCasesValid = $false; $preflightCasesValid = $false; break
        }
        $plannedMatches = @($actualExecutionCases | Where-Object case_id -ceq $expectedCase.case_id)
        $preflightMatches = @($actualPreflightCases | Where-Object case_id -ceq $expectedCase.case_id)
        if ($plannedMatches.Count -ne 1 -or $preflightMatches.Count -ne 1) {
            $executionCasesValid = $false; $preflightCasesValid = $false; break
        }
        foreach ($field in $fields) {
            if ([string]$plannedMatches[0].$field -cne [string]$expectedCase.$field -or
                [string]$preflightMatches[0].$field -cne [string]$expectedCase.$field) {
                $executionCasesValid = $false; $preflightCasesValid = $false; break
            }
        }
    }
    $canaryCasesValid = (@($Plan.canary_case_ids | ForEach-Object { [string]$_ }) -join '|') -ceq ($schedule.canary_case_ids -join '|')
    $roleBindingProvenanceValid = $baselineBinding.Count -eq 1 -and $candidateBinding.Count -eq 1
    if ($roleBindingProvenanceValid) {
        foreach ($roleBinding in @($baselineBinding[0], $candidateBinding[0])) {
            if ([string]$roleBinding.source_revision -notmatch '^[0-9a-f]{40}$' -or
                [string]$roleBinding.source_tree -notmatch '^[0-9a-f]{40}$' -or
                [string]$roleBinding.cargo_lock_sha256 -cne $profile.BaselineCargoLockSha256 -or
                [string]$roleBinding.manifest_sha256 -notmatch '^[0-9a-f]{64}$' -or
                [string]$roleBinding.binary_sha256 -notmatch '^[0-9a-f]{64}$' -or
                [string]$roleBinding.case_runner_sha256 -notmatch '^[0-9a-f]{64}$' -or
                [string]$roleBinding.qualifier_sha256 -notmatch '^[0-9a-f]{64}$' -or
                [string]$roleBinding.receiver_script_sha256 -notmatch '^[0-9a-f]{64}$' -or
                [string]$roleBinding.receiver_host_sha256 -notmatch '^[0-9a-f]{64}$' -or
                -not [bool]$roleBinding.source_tree_clean -or
                [string]$roleBinding.target -cne $profile.Target -or
                [string]$roleBinding.rustc_version -notmatch '(?m)^release: 1\.99\.1\r?$' -or
                [string]$roleBinding.rustc_version -notmatch ('(?m)^host: ' + [regex]::Escape($profile.Target) + '\r?$') -or
                [string]$roleBinding.cargo_version -notmatch '^cargo 1\.99\.1(?:\s|$)') {
                $roleBindingProvenanceValid = $false
                break
            }
        }
    }
    if ($ExpectedPlanSha256 -notmatch '^[0-9a-f]{64}$' -or
        $ActualPlanSha256 -cne $ExpectedPlanSha256 -or
        $role -notin @('Baseline', 'Candidate') -or
        $Plan.schema_version -ne 2 -or $Plan.qualification_profile -cne $profile.Name -or
        $Plan.workload_version -cne $profile.WorkloadVersion -or
        $Plan.mode -cne 'PlanOnly' -or $Plan.plan_status -cne 'PLANNED_NOT_OBSERVED' -or
        $Plan.physical_execution_status -cne 'LOCKED_NO_OWNER_AND_LEADER_AUTHORIZATION' -or
        $Plan.execution_gate_status -cne 'REQUIRES_EXTERNAL_OWNER_RECEIPT_AND_SUBSEQUENT_LEADER_ORDER' -or
        [bool]$Plan.receiver_started -or [bool]$Plan.harness_started -or
        [long]$Plan.sendinput_calls -ne 0 -or [long]$Plan.native_attempts -ne 0 -or
        @($Plan.role_bindings).Count -ne 2 -or $baselineBinding.Count -ne 1 -or $candidateBinding.Count -ne 1 -or
        $baselineBinding[0].source_revision -cne $profile.BaselineRevision -or
        $baselineBinding[0].source_tree -cne $profile.BaselineTree -or
        $baselineBinding[0].cargo_lock_sha256 -cne $profile.BaselineCargoLockSha256 -or
        $candidateBinding[0].cargo_lock_sha256 -cne $profile.BaselineCargoLockSha256 -or
        $candidateBinding[0].source_branch -cne $profile.CandidateLineageBranch -or
        $Plan.generated_from.branch -cne $profile.CandidateLineageBranch -or
        -not $roleBindingProvenanceValid -or -not $machineContextValid -or -not $receiverContractValid -or
        $Plan.generated_from.source_revision -cne $candidateBinding[0].source_revision -or
        $Plan.generated_from.source_tree -cne $candidateBinding[0].source_tree -or
        $Plan.generated_from.remote_tip_revision -cne $candidateBinding[0].source_revision -or
        -not [bool]$Plan.generated_from.remote_tip_verified -or
        -not $performanceMatrixValid -or -not $safetyScenariosValid -or -not $executionCasesValid -or
        -not $preflightCasesValid -or -not $canaryCasesValid -or
        $binding.Count -ne 1 -or
        $binding[0].source_revision -cne [string]$Manifest.source_revision -or
        $binding[0].source_tree -cne [string]$Manifest.source_tree_sha -or
        $binding[0].cargo_lock_sha256 -cne [string]$Manifest.cargo_lock_sha256 -or
        $binding[0].manifest_sha256 -cne [string]$Manifest.manifest_sha256 -or
        $binding[0].binary_sha256 -cne [string]$Manifest.binary_sha256 -or
        $binding[0].target -cne [string]$Manifest.target -or
        $binding[0].rustc_version -cne [string]$Manifest.rustc_version -or
        $binding[0].cargo_version -cne [string]$Manifest.cargo_version -or
        $binding[0].source_branch -cne [string]$Manifest.source_branch -or
        $manifestCaseRunner.Count -ne 1 -or $manifestQualifier.Count -ne 1 -or $manifestReceiver.Count -ne 1 -or
        $binding[0].case_runner_sha256 -cne [string]$manifestCaseRunner[0].sha256 -or
        $binding[0].qualifier_sha256 -cne [string]$manifestQualifier[0].sha256 -or
        $binding[0].receiver_script_sha256 -cne [string]$manifestReceiver[0].sha256 -or
        ($ActualCaseRunnerSha256 -and $ActualCaseRunnerSha256 -cne [string]$binding[0].case_runner_sha256) -or
        ($ActualQualifierSha256 -and $ActualQualifierSha256 -cne [string]$binding[0].qualifier_sha256) -or
        ($ActualReceiverScriptSha256 -and $ActualReceiverScriptSha256 -cne [string]$binding[0].receiver_script_sha256) -or
        ($ActualReceiverHostSha256 -and $ActualReceiverHostSha256 -cne [string]$binding[0].receiver_host_sha256) -or
        $Plan.authored_stream_parity_contract -cne $profile.AuthoredStreamParityContract -or
        $Plan.authored_stream_parity_status -cne 'PASS' -or
        $Plan.authored_stream_parity_sha256 -notmatch '^[0-9a-f]{64}$') {
        throw 'NativeInputLifecycleV1 PlanOnly identity, schedule, role artifacts, parity, or execution lock is invalid'
    }
    $case = @($Plan.execution_cases | Where-Object {
        $_.case_id -ceq $CaseId -and $_.role -ceq $role -and $_.scenario -ceq $Scenario -and
        $_.workload -ceq $Workload -and [int]$_.pilot_chord_width -eq $PilotChordWidth -and
        [string]$_.load -ceq $LoadCondition -and [string]$_.pair_id -ceq [string]$PairId -and
        [string]$_.pair_order -ceq [string]$PairOrder
    })
    if ($case.Count -ne 1 -or
        (($case[0].execution_eligibility -eq 'NON_COMPARABLE') -and -not $PreflightOnly)) {
        throw ('NativeInputLifecycleV1 plan does not admit this exact row: ' + $CaseId)
    }
    $true
}

function New-CompletionAnchoredPulseV1SafetyRow {
    param(
        [Parameter(Mandatory)] [string]$Id,
        [Parameter(Mandatory)] [int]$EffectiveHoldUs,
        [Parameter(Mandatory)] [ValidateSet('acceptance-floor', 'acceptance-floor-unused-no-down', 'isolated-long-hold')] [string]$HoldSource,
        [Parameter(Mandatory)] [ValidateSet('planned native', 'controlled mock', 'conditional')] [string]$EvidenceClass,
        [switch]$PreDownFailClosed,
        [Parameter(Mandatory)] [string]$Trigger,
        [Parameter(Mandatory)] [string]$ObligationAtTrigger,
        [Parameter(Mandatory)] [string]$Mask,
        [Parameter(Mandatory)] [string]$Verdict,
        [Parameter(Mandatory)] [string]$Proof,
        [Parameter(Mandatory)] [string]$RustRef
    )
    [pscustomobject][ordered]@{
        id = $Id
        scenario = $Id
        workload = 'safety-smoke'
        effective_hold_us = $EffectiveHoldUs
        hold_source = $HoldSource
        evidence_class = $EvidenceClass
        pre_down_fail_closed = [bool]$PreDownFailClosed
        control_trigger = $Trigger
        obligation_at_trigger = $ObligationAtTrigger
        expected_active_obligation_mask = $Mask
        proof_criteria = $Proof
        harness_classification = $Verdict
        rust_source_ref = $RustRef
    }
}

function Get-CompletionAnchoredPulseV1Profile {
    [pscustomobject]@{
        Name = 'CompletionAnchoredPulseV1'
        WorkloadVersion = 'completion-anchored-pulse-v1'
        HarnessManifestSchemaVersion = 4
        BaselineRevision = '1901cff6e2db3617b57145c7eae8d44a6c877fa2'
        BaselineTree = 'c15bcacb45245f1a29f9a4a7043dbdf33839a468'
        BaselineLockSha256 = '9b9ba6c03131d96029421bfa9f6f69f9ce331e003e32e095eac54a714e73021e'
        CandidateLineageBranch = 'refactor/completion-anchored-pulse-engine'
        Target = 'x86_64-pc-windows-msvc'
        CargoProfile = 'dist'
        RequiredFeatures = @('real-input-acceptance')
        RustVersion = '1.99.1'
        CargoVersion = '1.99.1'
        ObserverMode = 'SchedulerQueuedV3Compat3'
        ObserverVersion = 'scheduler-receiveonly-queue-v3-compat3'
        ObserverSchemaVersion = 3
        ObserverEventSchemaVersion = 3
        GameFps = 60
        ConfiguredHUs = 17167
        PerformanceTimingMarginUs = 500
        SafetyTimingMarginUs = 500
        PairCount = 6
        SampleSeconds = 15
        PairOrder = 'AB/BA alternating'
        LoadCells = @('Quiet', 'Contention')
        PairedPerformanceWorkloads = @('dense-alternating', 'near-minimum-retrigger', 'long-idle')
        ExcludedFromPairedPerformance = @('mixed-up-down', 'canonical-max-chord')
        CandidateOnlyGeometryWorkloads = @('mixed-up-down', 'canonical-max-chord')
        ExpectedAuthoredStreams = @{
            'dense-alternating' = [pscustomobject]@{ event_count = 896; group_count = 896; first_us = 50000; last_us = 15414465; sha256 = '802e84e0d9fa26cec3b293ed20af9a03202b5eb49b5f0cf66531d5b81f41fe73' }
            'near-minimum-retrigger' = [pscustomobject]@{ event_count = 880; group_count = 880; first_us = 50000; last_us = 15139793; sha256 = '2a01c69071ecfc28deafcfe719e3c35be882c15bcd41b291ba99d0a63306247c' }
            'long-idle' = [pscustomobject]@{ event_count = 32; group_count = 32; first_us = 50000; last_us = 16324672; sha256 = '7da0dce05f83dc76ee9429b3d5a2b820a43dea2274c12b18ce1e00774459f672' }
        }
        SafetyScenarios = @(
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'focus-loss' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor' -EvidenceClass 'planned native' `
                -Trigger 'After the first Down/Up pair is observed, a project-owned probe window takes foreground and a foreground hint reports target focus loss; the sink is restored and an explicit Resume is issued only after the exact foreground check' `
                -ObligationAtTrigger 'zero: first note pair already released; the session is idle until the 3 s second onset' `
                -Mask 'zero_at_trigger_idle_between_notes' `
                -Verdict 'Pass when focus_evidence_clean holds (gate observed, focus-loss and target-change counters, probe and sink windows clean) and the common cleanup checks are clean; Inconclusive when a focus transition or explicit Resume cannot be established within the bounded proof deadline; Fail otherwise' `
                -Proof 'Session stays paused after focus return until explicit Resume; no probe-window key events or residue' `
                -RustRef 'scenarios.rs FocusLoss; rt_native_acceptance.rs needs_focus_probe branch and focus_evidence_clean'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'owner-mismatch' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor-unused-no-down' -EvidenceClass 'controlled mock' -PreDownFailClosed `
                -Trigger 'Test-only owner identity override makes the prepared Down fail window-owner verification before the sender' `
                -ObligationAtTrigger 'zero: no Down is sent' `
                -Mask 'zero_pre_down_fail_closed' `
                -Verdict 'Pass when terminal error is prepared_down_owner_mismatch, ReceiveOnly sink events are empty and the release obligation mask is zero; Fail otherwise' `
                -Proof 'Prepared-Down owner authority failure stops before gameplay delivery with zero sink events' `
                -RustRef 'scenarios.rs OwnerMismatch (no Down slots); owner_identity.rs failure_result'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'owner-process-termination' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor-unused-no-down' -EvidenceClass 'conditional' -PreDownFailClosed `
                -Trigger 'At first Down admission the harness terminates the identity-bound project-owned ReceiveOnly owner process' `
                -ObligationAtTrigger 'zero: first Down is not yet sent; zero Down sender attempts required' `
                -Mask 'zero_pre_down_fail_closed' `
                -Verdict 'Pass only when OS process termination is verified, terminal error is prepared_down_owner_process_terminated or focus_lost_during_preroll, sink events are empty, mask is zero and Down sender attempts are zero; Inconclusive when the checkpoint stops before the sender but termination is not verified; Fail otherwise' `
                -Proof 'Owner process termination fails closed before the sender; no cleanup transport is required' `
                -RustRef 'scenarios.rs OwnerProcessTermination (no Down slots); owner_identity.rs failure_result'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'pause-resume' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor' -EvidenceClass 'planned native' `
                -Trigger 'Pause after the first Down/Up pair is observed (keys idle), 50 ms later Resume; second onset at 500 ms' `
                -ObligationAtTrigger 'zero: ordinary Pause between notes; this is not the active-key cleanup case' `
                -Mask 'zero_at_pause_idle_between_notes' `
                -Verdict 'Pass when the pause commits, Resume is requested and common cleanup, sink-sequence and residue checks are clean; Fail when pause/resume control evidence is incomplete' `
                -Proof 'Pause observed, Resume requested, both notes delivered, no residue' `
                -RustRef 'scenarios.rs PauseResume; rt_native_acceptance.rs PauseResume branch'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'pause-resume-active-cleanup' -EffectiveHoldUs 450000 -HoldSource 'isolated-long-hold' -EvidenceClass 'planned native' `
                -Trigger 'Pause while the first Down (onset 50 ms, H 450 ms) is still held; Resume; second same-key onset at 600 ms' `
                -ObligationAtTrigger 'nonzero: slot 0 held, bit 0 of the pause cleanup obligation mask must be set' `
                -Mask 'nonzero_bit0_at_pause_cleared_while_paused' `
                -Verdict 'Pass when pause cleanup is verified with bit 0 set, QPC ordering of pause, cleanup-verified, Resume request/call/worker-commit and resume Down sender pre-call holds, and the sink sequence is press/release/press/release; Fail otherwise; Inconclusive on bounded-wait or ordering-evidence unavailability' `
                -Proof 'Active key released and verified at Pause; worker-committed Resume follows; fresh Down after Resume' `
                -RustRef 'scenarios.rs isolated_long_hold_us PauseResumeActiveCleanup=450000; rt_native_acceptance.rs PauseResumeActiveCleanup branch and active_cleanup_resume_evidence_is_ordered'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'suspend-resume' -EffectiveHoldUs 450000 -HoldSource 'isolated-long-hold' -EvidenceClass 'controlled mock' `
                -Trigger 'After the first Down is committed the harness injects a synthetic system-suspend notification (no real OS suspend); no resume notification is injected' `
                -ObligationAtTrigger 'nonzero: slot 0 held; cleanup attempted_mask bit 0 and at least one cleanup attempt are required' `
                -Mask 'nonzero_bit0_at_suspend_cleared' `
                -Verdict 'Pass when the session terminates with outcome system_suspend within the bounded deadline, suspend notifications are nonzero, resume notifications are zero, Down remains blocked, timeline rebase count is zero and the sink sequence is press/release; Fail on incomplete evidence; Inconclusive when suspend is not accepted or does not terminate in time. Does not prove cleanup before a real OS suspend completes, and no resume phase is exercised' `
                -Proof 'Synthetic suspend terminal cleanup of the held key; Down blocked afterward' `
                -RustRef 'scenarios.rs isolated_long_hold_us SuspendResume=450000; rt_native_acceptance.rs SuspendResume branch (notify_system_power(true) only)'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'stop-cleanup' -EffectiveHoldUs 9950000 -HoldSource 'isolated-long-hold' -EvidenceClass 'planned native' `
                -Trigger 'Stop (session quit) requested after the first Down is committed and while H 9.95 s keeps the key held' `
                -ObligationAtTrigger 'nonzero: slot 0 held; cleanup attempted_mask bit 0 and at least one attempt required' `
                -Mask 'nonzero_bit0_at_stop_cleared' `
                -Verdict 'Pass when outcome is quit, sink events are nonempty, cleanup attempted_mask bit 0 is set with nonzero attempts and common residue checks are clean; Fail otherwise; stop-to-release latency is recorded, not gated by this plan' `
                -Proof 'Terminal cleanup releases the active physical key; raw terminal Up calls recorded where available' `
                -RustRef 'scenarios.rs isolated_long_hold_us StopCleanup=9950000; rt_native_acceptance.rs StopCleanup branch'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'skip-cleanup' -EffectiveHoldUs 9950000 -HoldSource 'isolated-long-hold' -EvidenceClass 'planned native' `
                -Trigger 'Skip requested after the first Down is committed and while H 9.95 s keeps the key held' `
                -ObligationAtTrigger 'nonzero: slot 0 held; cleanup attempted_mask bit 0 and at least one attempt required' `
                -Mask 'nonzero_bit0_at_skip_cleared' `
                -Verdict 'Pass when outcome is skipped, sink events are nonempty, cleanup attempted_mask bit 0 is set with nonzero attempts and common residue checks are clean; Fail otherwise' `
                -Proof 'Owned key released by skip cleanup; no residue' `
                -RustRef 'scenarios.rs isolated_long_hold_us SkipCleanup=9950000; rt_native_acceptance.rs SkipCleanup branch'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'cleanup-full-release' -EffectiveHoldUs 9950000 -HoldSource 'isolated-long-hold' -EvidenceClass 'planned native' `
                -Trigger 'All 15 keys are Down in one chord (H 9.95 s), the harness waits for all Down events, then requests quit' `
                -ObligationAtTrigger 'nonzero: all 15 key slots held (mask 0x7fff)' `
                -Mask 'nonzero_all_15_at_quit_cleared' `
                -Verdict 'Pass when the full-release cleanup evidence is clean (cleanup_evidence_clean with full release requested) and common residue checks are clean; Fail otherwise; Inconclusive when the Down events are not observed before the proof deadline' `
                -Proof 'Full 15-key terminal release verified with zero stuck keys' `
                -RustRef 'scenarios.rs CleanupFullRelease (MAX_KEYS=15) and isolated_long_hold_us=9950000; rt_native_acceptance.rs CleanupFullRelease branch'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'supervisor-lease-expiry' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor-unused-no-down' -EvidenceClass 'planned native' -PreDownFailClosed `
                -Trigger 'A session supervisor progress point is seeded once and then not renewed; the only onset is at 5 s, so the lease watchdog expires before any Down' `
                -ObligationAtTrigger 'zero: no Down is sent before expiry' `
                -Mask 'zero_pre_down_fail_closed' `
                -Verdict 'Pass when the supervisor-expiry cleanup exception holds, the wait was interrupted, timeline rebase count is zero, sink events are empty and the independent helper liveness probe advanced; Fail otherwise' `
                -Proof 'Session watchdog fails closed while an unrelated helper stays alive' `
                -RustRef 'scenarios.rs SupervisorLeaseExpiry (no Down slots); rt_native_acceptance.rs SupervisorLeaseExpiry branch'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'short-up-gap-stress' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor' -EvidenceClass 'planned native' `
                -Trigger 'Authored same-key Down at exactly onset + H for 513 consecutive cycles; the executor must send Up first, commit it, then re-evaluate Down' `
                -ObligationAtTrigger 'alternating: key held for each hold and released at each boundary' `
                -Mask 'alternating_held_and_released' `
                -Verdict 'Pass when physical hold-floor violations are zero and at least 512 hold samples are observed with clean residue checks; Fail on any hold-floor violation or sample shortfall' `
                -Proof 'Zero hold-floor violations; every observed physical hold meets H' `
                -RustRef 'generation_stress.rs SHORT_UP_GAP_STRESS_CYCLES=513, SHORT_UP_GAP_STRESS_MIN_HOLD_SAMPLES=512, production_visibility_qualification'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'target-hwnd-change' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor-unused-no-down' -EvidenceClass 'controlled mock' -PreDownFailClosed `
                -Trigger 'After Armed publication the harness invalidates the pinned target through the test seam; the only onset is at 500 ms' `
                -ObligationAtTrigger 'zero: no Down is sent' `
                -Mask 'zero_pre_down_fail_closed' `
                -Verdict 'Pass when the target-change preflight error and cleanup exception hold with zero sink transport events and zero release obligation; Fail otherwise' `
                -Proof 'Target change fails closed before gameplay delivery with zero transport events' `
                -RustRef 'scenarios.rs TargetHwndChange (no Down slots); rt_native_acceptance.rs invalidate_target_for_test and TargetHwndChange assertion'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'modifier-held-final-boundary' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor-unused-no-down' -EvidenceClass 'controlled mock' -PreDownFailClosed `
                -Trigger 'Test-support GetAsyncKeyState seam reports Shift (VK 0x10) held before the first Down; this is not physical user input' `
                -ObligationAtTrigger 'zero: first-Down modifier rejection; no gameplay and no manufactured cleanup' `
                -Mask 'zero_pre_down_fail_closed' `
                -Verdict 'Pass when terminal error contains physical_modifier_held, sink events are empty and cleanup attempted_mask and attempts are zero; Fail otherwise' `
                -Proof 'Modifier guard rejects the first Down with zero events and zero cleanup' `
                -RustRef 'modifier_guard.rs query_for_scenario and validate_rejection (ModifierHeldFinalBoundary)'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'modifier-held-after-owned' -EffectiveHoldUs 100000 -HoldSource 'isolated-long-hold' -EvidenceClass 'controlled mock' `
                -Trigger 'After the first owned Down is committed (H 100 ms) the test-support seam asserts Shift held; the second onset at 100 ms is rejected. The modifier is a seam value, not journal-owned' `
                -ObligationAtTrigger 'nonzero journal-owned: slot 0 only; the modifier is externally held and never owned' `
                -Mask 'owned_bit0_cleared_modifier_not_owned' `
                -Verdict 'Pass when terminal error contains physical_modifier_held, the sink sequence is press/release of the first key, and cleanup attempted_mask is 1 with exactly 1 attempt; Fail otherwise; Inconclusive when the first committed Down cannot be confirmed' `
                -Proof 'Cleanup is limited to the prior owned key; no modifier release is attempted' `
                -RustRef 'scenarios.rs isolated_long_hold_us ModifierHeldAfterOwned=100000; modifier_guard.rs arm_after_owned_down and validate_rejection'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'ambiguous-packet' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor' -EvidenceClass 'conditional' `
                -Trigger 'Injected partial SendInput outcome (mask 0b11) on a mixed Up+Down packet, only if timely split dispatch actually produces a mixed packet' `
                -ObligationAtTrigger 'conditional: nonzero cleanup mask 0b11 only when the injection is reached' `
                -Mask 'conditional_cleanup_mask_0b11' `
                -Verdict 'Inconclusive when sendinput_partial_events is zero (mixed packet never reached); Pass when the cleanup mask is exactly 0b11 with release verified and the exact bounded event sequence; Fail otherwise' `
                -Proof 'If a mixed packet is reached, exactly the bounded active keys are released and verified' `
                -RustRef 'scenarios.rs AmbiguousPacket; rt_native_acceptance.rs AmbiguousPacket verdicts; snapshot_report.rs ambiguous_packet_cleanup_qualified'),
            (New-CompletionAnchoredPulseV1SafetyRow -Id 'preflight-user-held' -EffectiveHoldUs 17167 -HoldSource 'acceptance-floor-unused-no-down' -EvidenceClass 'controlled mock' -PreDownFailClosed `
                -Trigger 'Preflight user-held injection reports a playback key held before session start' `
                -ObligationAtTrigger 'zero: the session is rejected before arming' `
                -Mask 'zero_pre_start_aborted' `
                -Verdict 'Pass when the pre-arm UserHeld preflight rejection holds with zero keyboard transport events; Fail otherwise' `
                -Proof 'Preflight refuses dispatch before any key event or cleanup transport' `
                -RustRef 'snapshot_report.rs preflight_user_held_result')
        )
        TargetIdentity = [ordered]@{
            target_class = 'project-owned-non-game-receive-only'
            target_name = 'Sky Auto Player — Native Acceptance Sink'
            game_target = $false
            capture_status = 'NOT_RUN'
            required_at_run = 'owner-approved exact project-owned ReceiveOnly HWND, PID, and retained process identity'
        }
        RunnerProvenancePaths = @(
            'scripts/build_dispatch_core_harness.ps1',
            'scripts/dispatch_harness_manifest.psm1',
            'scripts/dispatch_qualification_profiles.psm1',
            'scripts/qualify_dispatch_core.ps1',
            'scripts/run_native_acceptance_case.ps1',
            'scripts/dispatch_qualification_report.psm1',
            'scripts/dispatch_qualification_orchestration.psm1',
            'scripts/dispatch_pair_screen.psm1',
            'scripts/native_acceptance_sink.ps1',
            'scripts/test_qualify_dispatch_core_contracts.ps1',
            'docs/playback-verification.md'
        )
    }
}

function Assert-CompletionAnchoredPulseV1LockfileBytes {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$SourceRole
    )
    $profile = Get-CompletionAnchoredPulseV1Profile
    $root = Get-DispatchM3PathIdentity $RepositoryRoot
    $lockPath = Join-Path $root 'rust\Cargo.lock'
    if (-not (Test-Path -LiteralPath $lockPath -PathType Leaf)) {
        throw ('CompletionAnchoredPulseV1 ' + $SourceRole + ' checkout is missing rust/Cargo.lock')
    }
    $bytes = [System.IO.File]::ReadAllBytes($lockPath)
    if ([Array]::IndexOf($bytes, [byte]13) -ge 0) {
        throw ('CompletionAnchoredPulseV1 ' + $SourceRole + ' rust/Cargo.lock contains CR bytes; LF bytes required')
    }
    $actualHash = (Get-FileHash -LiteralPath $lockPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $profile.BaselineLockSha256) {
        throw ('CompletionAnchoredPulseV1 ' + $SourceRole + ' rust/Cargo.lock SHA-256 confounder: expected ' + $profile.BaselineLockSha256 + ', got ' + $actualHash)
    }
    $actualHash
}

function Assert-CompletionAnchoredPulseV1Lineage {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [string]$CandidateRevision,
        [Parameter(Mandatory)] [string]$RemoteTipRevision,
        [Parameter(Mandatory)] [ValidateSet('Baseline', 'Candidate')] [string]$SourceRole = 'Candidate',
        [string]$SourceTreeSha = ''
    )
    $profile = Get-CompletionAnchoredPulseV1Profile
    if ($SourceRole -eq 'Baseline') {
        if ($CandidateRevision -ne $profile.BaselineRevision) {
            throw 'CompletionAnchoredPulseV1 baseline revision differs from pinned 1901cff6'
        }
        if ([string]::IsNullOrWhiteSpace($SourceTreeSha) -or $SourceTreeSha -ne $profile.BaselineTree) {
            throw 'CompletionAnchoredPulseV1 baseline tree is missing or differs from pinned 1901cff6 tree'
        }
        return $true
    }
    if ([string]::IsNullOrWhiteSpace($RemoteTipRevision) -or $CandidateRevision -ne $RemoteTipRevision) {
        throw 'CompletionAnchoredPulseV1 candidate must match the exact pushed branch tip'
    }
    if (-not (Test-DispatchGitAncestor -RepositoryRoot $RepositoryRoot -AncestorRevision $profile.BaselineRevision -DescendantRevision $CandidateRevision)) {
        throw 'CompletionAnchoredPulseV1 candidate does not descend from pinned baseline 1901cff6'
    }
    $true
}

function Get-GitObjectRawSha256 {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [Parameter(Mandatory)] [string]$ObjectSpec
    )
    $psi = [System.Diagnostics.ProcessStartInfo]::new('git', ('-C "' + $RepositoryRoot + '" cat-file blob ' + $ObjectSpec))
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.UseShellExecute = $false
    $proc = [System.Diagnostics.Process]::Start($psi)
    $ms = [System.IO.MemoryStream]::new()
    $proc.StandardOutput.BaseStream.CopyTo($ms)
    $errText = $proc.StandardError.ReadToEnd()
    $proc.WaitForExit()
    if ($proc.ExitCode -ne 0) {
        throw ('git cat-file blob failed for ' + $ObjectSpec + ': ' + $errText.Trim())
    }
    $bytes = $ms.ToArray()
    if ([Array]::IndexOf($bytes, [byte]13) -ge 0) {
        throw ('Git blob ' + $ObjectSpec + ' contains CR bytes; LF bytes required')
    }
    [System.BitConverter]::ToString([System.Security.Cryptography.SHA256]::HashData($bytes)).Replace('-', '').ToLowerInvariant()
}

function Test-CompletionAnchoredPulseV1ParityInt {
    param($Value, [long]$Minimum)
    ($Value -is [int] -or $Value -is [long]) -and ([long]$Value -ge $Minimum)
}

function Get-CompletionAnchoredPulseV1ParityRejection {
    param(
        [Parameter(Mandatory)] $Entry,
        [Parameter(Mandatory)] $Profile,
        [Parameter(Mandatory)] [hashtable]$Identities
    )
    $expected = $Profile.ExpectedAuthoredStreams[[string]$Entry.workload]
    $names = @($Entry.PSObject.Properties.Name)
    $settings = [ordered]@{ game_fps = $Profile.GameFps; timing_margin_us = $Profile.PerformanceTimingMarginUs; configured_H_us = $Profile.ConfiguredHUs; sample_seconds = $Profile.SampleSeconds }
    if ($names -notcontains 'evidence_origin' -or [string]::IsNullOrWhiteSpace([string]$Entry.evidence_origin)) { return 'missing evidence_origin' }
    foreach ($key in $settings.Keys) {
        if ($names -notcontains $key -or -not (Test-CompletionAnchoredPulseV1ParityInt $Entry.$key 0)) { return ('missing or non-integer workload setting ' + $key) }
        if ([long]$Entry.$key -ne [long]$settings[$key]) { return ('workload setting ' + $key + ' is ' + $Entry.$key + ', expected ' + $settings[$key]) }
    }
    foreach ($role in @('baseline', 'candidate')) {
        foreach ($field in @('revision', 'tree', 'lock_sha256')) {
            $name = $role + '_' + $field
            $pattern = if ($field -eq 'lock_sha256') { '^[0-9a-f]{64}$' } else { '^[0-9a-f]{40}$' }
            if ($names -notcontains $name -or [string]$Entry.$name -cnotmatch $pattern) { return ('missing or malformed ' + $name) }
            if ([string]$Entry.$name -ne [string]$Identities[$name]) { return ('stale or mismatched ' + $name + ': evidence ' + $Entry.$name + ', verified ' + $Identities[$name]) }
        }
        if ($names -notcontains ($role + '_verified') -or $Entry.($role + '_verified') -isnot [bool] -or $Entry.($role + '_verified') -ne $true) { return ($role + '_verified must be boolean true') }
        $sha = $role + '_sha256'
        if ($names -notcontains $sha -or [string]$Entry.$sha -cnotmatch '^[0-9a-f]{64}$') { return ('missing or invalid ' + $sha + ' (64 lowercase hex required)') }
        foreach ($field in @('event_count', 'group_count')) {
            $name = $role + '_' + $field
            if ($names -notcontains $name -or -not (Test-CompletionAnchoredPulseV1ParityInt $Entry.$name 1)) { return ('missing or non-positive ' + $name) }
        }
        $first = $role + '_first_us'; $last = $role + '_last_us'
        if ($names -notcontains $first -or -not (Test-CompletionAnchoredPulseV1ParityInt $Entry.$first 0)) { return ('missing or negative ' + $first) }
        if ($names -notcontains $last -or -not (Test-CompletionAnchoredPulseV1ParityInt $Entry.$last 0)) { return ('missing or negative ' + $last) }
        if ([long]$Entry.$last -lt [long]$Entry.$first) { return ($role + ' last_us precedes first_us') }
        if ([long]$Entry.($role + '_group_count') -gt [long]$Entry.($role + '_event_count')) { return ($role + ' group_count exceeds event_count') }
        if ([string]$Entry.$sha -ne $expected.sha256 -or
            [long]$Entry.($role + '_event_count') -ne $expected.event_count -or
            [long]$Entry.($role + '_group_count') -ne $expected.group_count -or
            [long]$Entry.$first -ne $expected.first_us -or
            [long]$Entry.$last -ne $expected.last_us) { return ($role + ' stream digest or geometry differs from the immutable expected authored stream') }
    }
    $null
}

function New-CompletionAnchoredPulseV1NonphysicalPlan {
    param(
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [switch]$PlanOnly,
        [switch]$OwnerApprovedReceiveOnlyRun,
        [object[]]$ParityEvidence
    )
    if ($PlanOnly -and $OwnerApprovedReceiveOnlyRun) {
        throw '-OwnerApprovedReceiveOnlyRun cannot be combined with -PlanOnly'
    }
    if (-not $PlanOnly) {
        throw 'CompletionAnchoredPulseV1 physical execution requires explicit owner authorization (use -PlanOnly for nonphysical plan)'
    }
    $profile = Get-CompletionAnchoredPulseV1Profile
    $identity = Get-DispatchM3GitCheckoutIdentity $RepositoryRoot
    if (-not $identity.clean) {
        throw 'CompletionAnchoredPulseV1 PlanOnly requires a clean checkout'
    }
    if ($identity.branch -ne $profile.CandidateLineageBranch) {
        throw ('CompletionAnchoredPulseV1 PlanOnly requires branch ' + $profile.CandidateLineageBranch)
    }

    # Verify actual pushed remote tip on origin via git ls-remote
    $remoteRef = 'refs/heads/' + $profile.CandidateLineageBranch
    $remoteLines = @(& git -C $identity.root ls-remote origin $remoteRef 2>&1)
    $remoteExit = $LASTEXITCODE
    if ($remoteExit -ne 0) {
        throw ('CompletionAnchoredPulseV1 could not verify remote branch tip against origin: ' + ($remoteLines -join ' '))
    }
    $remoteRows = @($remoteLines | ForEach-Object { [string]$_ } | Where-Object { $_ -match ('^([0-9a-f]{40})\s+' + [regex]::Escape($remoteRef) + '$') })
    if ($remoteRows.Count -ne 1) {
        throw ('origin does not advertise exactly one remote tip for ' + $remoteRef)
    }
    $remoteTipRevision = [regex]::Match($remoteRows[0], '^([0-9a-f]{40})').Groups[1].Value

    # Independently validate baseline commit, tree, and lockfile from immutable Git objects
    $actualBaselineCommit = (& git -C $identity.root rev-parse --verify ($profile.BaselineRevision + '^{commit}') 2>$null | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $actualBaselineCommit -ne $profile.BaselineRevision) {
        throw ('CompletionAnchoredPulseV1 baseline commit ' + $profile.BaselineRevision + ' is missing or unresolvable in repository')
    }
    $actualBaselineTree = (& git -C $identity.root rev-parse --verify ($profile.BaselineRevision + '^{tree}') 2>$null | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or $actualBaselineTree -ne $profile.BaselineTree) {
        throw ('CompletionAnchoredPulseV1 baseline tree mismatch: expected ' + $profile.BaselineTree + ', got ' + $actualBaselineTree)
    }
    [void](Assert-CompletionAnchoredPulseV1Lineage -RepositoryRoot $identity.root -CandidateRevision $actualBaselineCommit -RemoteTipRevision $actualBaselineCommit -SourceRole Baseline -SourceTreeSha $actualBaselineTree)
    $actualBaselineLockSha = Get-GitObjectRawSha256 -RepositoryRoot $identity.root -ObjectSpec ($profile.BaselineRevision + ':rust/Cargo.lock')
    if ($actualBaselineLockSha -ne $profile.BaselineLockSha256) {
        throw ('CompletionAnchoredPulseV1 baseline rust/Cargo.lock SHA-256 mismatch: expected ' + $profile.BaselineLockSha256 + ', got ' + $actualBaselineLockSha)
    }

    $candidateLock = Assert-CompletionAnchoredPulseV1LockfileBytes -RepositoryRoot $identity.root -SourceRole Candidate
    [void](Assert-CompletionAnchoredPulseV1Lineage -RepositoryRoot $identity.root -CandidateRevision $identity.revision -RemoteTipRevision $remoteTipRevision -SourceRole Candidate)

    # Bind caller-supplied authored-stream parity evidence to the exact verified identities, settings and
    # immutable expected streams. The plan never executes the parity test itself.
    $identities = @{
        baseline_revision = $actualBaselineCommit
        baseline_tree = $actualBaselineTree
        baseline_lock_sha256 = $actualBaselineLockSha
        candidate_revision = $identity.revision
        candidate_tree = $identity.tree
        candidate_lock_sha256 = $candidateLock
    }
    $parityByWorkload = @{}
    $parityRejections = @()
    $evidenceIndex = 0
    if ($null -ne $ParityEvidence) {
        foreach ($item in @($ParityEvidence)) {
            $evidenceIndex++
            if ($null -eq $item -or $null -eq $item.PSObject.Properties['workload'] -or [string]::IsNullOrWhiteSpace([string]$item.workload)) {
                $parityRejections += [pscustomobject][ordered]@{ index = $evidenceIndex; workload = $null; reason = 'entry is null or has no workload' }
                continue
            }
            $name = [string]$item.workload
            if ($profile.PairedPerformanceWorkloads -cnotcontains $name) {
                $parityRejections += [pscustomobject][ordered]@{ index = $evidenceIndex; workload = $name; reason = 'unknown workload is not a paired performance workload' }
                continue
            }
            if (-not $parityByWorkload.ContainsKey($name)) { $parityByWorkload[$name] = @() }
            $parityByWorkload[$name] += ,$item
        }
    }
    $eligiblePairedWorkloads = @()
    $excludedByParity = @()
    $paritySummary = @()
    foreach ($workload in $profile.PairedPerformanceWorkloads) {
        $entries = @()
        if ($parityByWorkload.ContainsKey($workload)) { $entries = @($parityByWorkload[$workload]) }
        $entry = $null
        $bound = $false
        $reason = 'no parity evidence supplied'
        if ($entries.Count -gt 1) {
            $reason = 'duplicate parity evidence entries (' + $entries.Count + '); workload excluded'
        } elseif ($entries.Count -eq 1) {
            $entry = $entries[0]
            $rejection = Get-CompletionAnchoredPulseV1ParityRejection -Entry $entry -Profile $profile -Identities $identities
            if ($null -eq $rejection) {
                $bound = $true
                $reason = 'caller-supplied evidence bound to exact baseline/candidate identities, settings and immutable expected authored stream; not executed by this plan'
            } else {
                $reason = 'evidence rejected: ' + $rejection
            }
        }
        $summary = [ordered]@{
            workload = $workload
            evidence_bound = $bound
            reason = $reason
            evidence_origin = if ($bound) { [string]$entry.evidence_origin } else { $null }
            baseline_sha256 = if ($bound) { [string]$entry.baseline_sha256 } else { $null }
            candidate_sha256 = if ($bound) { [string]$entry.candidate_sha256 } else { $null }
            baseline_revision = if ($bound) { [string]$entry.baseline_revision } else { $null }
            baseline_tree = if ($bound) { [string]$entry.baseline_tree } else { $null }
            candidate_revision = if ($bound) { [string]$entry.candidate_revision } else { $null }
            candidate_tree = if ($bound) { [string]$entry.candidate_tree } else { $null }
            event_count = if ($bound) { [long]$entry.candidate_event_count } else { $null }
            group_count = if ($bound) { [long]$entry.candidate_group_count } else { $null }
            first_us = if ($bound) { [long]$entry.candidate_first_us } else { $null }
            last_us = if ($bound) { [long]$entry.candidate_last_us } else { $null }
            game_fps = if ($bound) { [long]$entry.game_fps } else { $null }
            timing_margin_us = if ($bound) { [long]$entry.timing_margin_us } else { $null }
            configured_H_us = if ($bound) { [long]$entry.configured_H_us } else { $null }
            sample_seconds = if ($bound) { [long]$entry.sample_seconds } else { $null }
        }
        $paritySummary += [pscustomobject]$summary
        if ($bound) {
            $eligiblePairedWorkloads += $workload
        } else {
            $excludedByParity += $workload
        }
    }
    $pairedEligibilityStatus = if ($eligiblePairedWorkloads.Count -eq $profile.PairedPerformanceWorkloads.Count) {
        'EVIDENCE_BOUND_ALL_PAIRED_WORKLOADS'
    } elseif ($eligiblePairedWorkloads.Count -gt 0) {
        'PARTIAL_EVIDENCE_BOUND'
    } else {
        'UNVERIFIED_NO_PARITY_EVIDENCE_SUPPLIED'
    }

    $plannedPairedSessions = @()
    foreach ($workload in $eligiblePairedWorkloads) {
        foreach ($load in $profile.LoadCells) {
            for ($pair = 1; $pair -le $profile.PairCount; $pair++) {
                $firstRole = if (($pair % 2) -eq 1) { 'Baseline' } else { 'Candidate' }
                $secondRole = if ($firstRole -eq 'Baseline') { 'Candidate' } else { 'Baseline' }
                foreach ($role in @($firstRole, $secondRole)) {
                    $plannedPairedSessions += [pscustomobject][ordered]@{
                        workload = $workload
                        load = $load
                        pair_index = $pair
                        role = $role
                        game_fps = $profile.GameFps
                        timing_margin_us = $profile.PerformanceTimingMarginUs
                        configured_H_us = $profile.ConfiguredHUs
                        sample_seconds = $profile.SampleSeconds
                        observer_mode = $profile.ObserverMode
                    }
                }
            }
        }
    }
    [pscustomobject][ordered]@{
        qualification_profile = $profile.Name
        workload_version = $profile.WorkloadVersion
        schema_version = $profile.HarnessManifestSchemaVersion
        plan_only = $true
        receiver_started = $false
        harness_started = $false
        no_native_invocation = $true
        native_build_status = 'NOT BUILT'
        native_manifest_status = 'NOT VERIFIED'
        binary_sha256 = 'NOT_BUILT'
        sendinput_calls = 0
        baseline_revision = $actualBaselineCommit
        baseline_tree = $actualBaselineTree
        baseline_lock_sha256 = $actualBaselineLockSha
        baseline_identity_verified_from_git_objects = $true
        candidate_revision = $identity.revision
        remote_tip_revision = $remoteTipRevision
        candidate_tree = $identity.tree
        candidate_branch = $identity.branch
        candidate_lock_sha256 = $candidateLock
        locks_identical = ($candidateLock -eq $actualBaselineLockSha)
        paired_eligibility_status = $pairedEligibilityStatus
        parity_evidence_origin = 'caller_supplied_test_output'
        parity_executed_by_plan = $false
        parity_evidence_rejections = @($parityRejections)
        paired_performance_workloads = @($eligiblePairedWorkloads)
        excluded_due_to_unbound_parity = @($excludedByParity)
        parity_evidence_summary = @($paritySummary)
        excluded_from_paired_performance = @($profile.ExcludedFromPairedPerformance)
        planned_paired_session_count = $plannedPairedSessions.Count
        planned_paired_session_count_if_all_verified = ($profile.PairedPerformanceWorkloads.Count * $profile.LoadCells.Count * $profile.PairCount * 2)
        planned_paired_sessions = $plannedPairedSessions
        candidate_only_geometry_workloads = @($profile.CandidateOnlyGeometryWorkloads)
        safety_scenarios = @($profile.SafetyScenarios)
        target_identity = $profile.TargetIdentity
    }
}

Export-ModuleMember -Function Get-DispatchSessionRedesignM3Profile, Get-DispatchCleanupM3Profile, Get-PlaybackCoreLifecycleProfile, Get-PlaybackCoreLifecycleProfileForName, Test-DispatchGitAncestor, Assert-PlaybackCoreLifecycleV3BaselineSuccessor, Assert-PlaybackCoreLifecycleV3CandidateLineage, Assert-PlaybackCoreLifecyclePairLineage, Assert-PlaybackCoreLifecycleV3LockfileBytes, Get-DispatchM3PathIdentity, Test-DispatchM3PathOutside, Get-DispatchM3GitCheckoutIdentity, Assert-DispatchCleanupM3SourceCheckout, Get-DispatchCleanupM3RunnerIdentity, Get-DispatchSessionRedesignM3RunnerIdentity, Assert-DispatchSessionRedesignM3SourceCheckout, Get-PlaybackCoreLifecycleRunnerIdentity, Get-PlaybackCoreLifecycleLocalRunnerIdentity, Get-PlaybackCoreLifecycleV4RemoteTipProof, Assert-PlaybackCoreLifecycleV4RemoteTipProof, Assert-PlaybackCoreLifecycleSourceCheckout, Assert-NativeInputLifecycleV1Invocation, New-NativeInputLifecycleV1CaseSchedule, Get-NativeInputLifecycleV1ChildArgumentTail, Get-NativeInputLifecycleV1CaseRunnerArgumentTail, New-NativeInputLifecycleV1RoleBinding, Get-NativeInputLifecycleV1MachineContext, Get-NativeInputLifecycleV1OwnerBindingSha256, Get-NativeInputLifecycleV1LeaderBindingSha256, Get-NativeInputLifecycleV1VerifiedIssueEvidence, Assert-NativeInputLifecycleV1ExecutionApproval, Assert-NativeInputLifecycleV1RunEvidence, Assert-NativeInputLifecycleV1AuthoredStreamParityEvidence, Assert-NativeInputLifecycleV1PlanBinding, Get-CompletionAnchoredPulseV1Profile, Assert-CompletionAnchoredPulseV1LockfileBytes, Assert-CompletionAnchoredPulseV1Lineage, New-CompletionAnchoredPulseV1NonphysicalPlan
