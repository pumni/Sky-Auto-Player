param(
    [Parameter(Mandatory)]
    [string]$OutputRoot
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$branch = 'refactor/lean-native-playback-core'
$profileName = 'PlaybackCoreLifecycleV4'
$fixtureRelative = 'scripts/fixtures/lean-native-playback-wp4b-v1.json'
$fixturePath = Join-Path $root $fixtureRelative
$fullOutputRoot = [System.IO.Path]::GetFullPath($OutputRoot)

function Assert-NoReparsePointInPath([string]$Path, [string]$Label) {
    $current = [System.IO.Path]::GetFullPath($Path)
    while ($current) {
        if (Test-Path -LiteralPath $current) {
            $item = Get-Item -LiteralPath $current -Force
            if (($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw ($Label + ' contains a reparse point at ' + $current)
            }
        }
        $parent = Split-Path -Path $current -Parent
        if ([string]::IsNullOrWhiteSpace($parent) -or $parent -eq $current) { break }
        $current = $parent
    }
}

function Assert-ExternalPath([string]$Path, [string]$Label) {
    $full = [System.IO.Path]::GetFullPath($Path)
    $repoPrefix = $root.TrimEnd('\') + '\'
    if ([string]::Equals($full.TrimEnd('\'), $root.TrimEnd('\'), [System.StringComparison]::OrdinalIgnoreCase) -or
        $full.StartsWith($repoPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw ($Label + ' must be outside the repository checkout')
    }
    Assert-NoReparsePointInPath $full $Label
    $full
}

if (-not [System.IO.Path]::IsPathFullyQualified($OutputRoot)) {
    throw 'WP4B OutputRoot must be an absolute local external path'
}
$null = Assert-ExternalPath $fullOutputRoot 'WP4B output root'
if (Test-Path -LiteralPath $fullOutputRoot) {
    throw 'WP4B OutputRoot must be fresh and nonexistent; preserve earlier preparation artifacts and select a new path'
}
if (-not (Test-Path -LiteralPath $fixturePath -PathType Leaf)) { throw 'WP4B versioned fixture is missing' }
$fixture = Get-Content -LiteralPath $fixturePath -Raw | ConvertFrom-Json
if ($fixture.schema_version -ne 1 -or $fixture.profile -cne $profileName -or
    $fixture.workload_version -cne 'lean-native-playback-wp4-explicit-resume-v1' -or
    $fixture.execution.physical_execution -cne 'NOT_AUTHORIZED' -or
    $fixture.execution.wp4b_mode -cne 'EXECUTION_INTEGRATION_PREPARED_NOT_AUTHORIZED' -or
    $fixture.execution.integration_checkpoint -cne 'safety-canonical-single' -or
    $fixture.execution.row_count -ne 32 -or
    $fixture.timing_workload.rows.Count -ne 9 -or
    $fixture.native_lifecycle_scenarios.Count -ne 23) {
    throw 'WP4B fixture schema, authorization boundary, checkpoint or finite scenario counts are invalid'
}

Import-Module (Join-Path $PSScriptRoot 'dispatch_harness_manifest.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'dispatch_qualification_profiles.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'lib\lean_native_playback_wp4b.psm1') -Force
$profile = Get-PlaybackCoreLifecycleProfile -Version 4
$fixtureSafetyIds = @($fixture.native_lifecycle_scenarios | ForEach-Object { [string]$_.scenario })
if ((@($fixtureSafetyIds | Select-Object -Unique)).Count -ne $fixtureSafetyIds.Count -or
    ($profile.SafetyScenarios -join "`n") -cne ($fixtureSafetyIds -join "`n") -or
    (@(Compare-Object -ReferenceObject @(1, 5, 15) -DifferenceObject @($profile.CharacterizationWidths) -SyncWindow 0)).Count -ne 0) {
    throw 'WP4B fixture scenario/width matrix differs from the immutable V4 profile'
}

$initialIdentity = Get-PlaybackCoreLifecycleRunnerIdentity -RunnerRoot $root -ProfileVersion 4
if ($initialIdentity.branch -cne $branch -or -not $initialIdentity.clean -or
    $initialIdentity.revision -notmatch '^[0-9a-f]{40}$' -or
    $initialIdentity.tree -notmatch '^[0-9a-f]{40}$') {
    throw 'WP4B preparation requires a clean exact pushed branch tip'
}
$baseline = Get-PlaybackCoreLifecycleProfile -Version 4
& git -C $root merge-base --is-ancestor $baseline.BaselineRevision $initialIdentity.revision
if ($LASTEXITCODE -ne 0) { throw 'WP4B source does not descend from the accepted WP3 baseline' }

[void][System.IO.Directory]::CreateDirectory($fullOutputRoot)
Assert-NoReparsePointInPath $fullOutputRoot 'WP4B output root'
$buildRoot = Join-Path $fullOutputRoot 'build'
$caseLogRoot = Join-Path $fullOutputRoot 'case-preflight-logs'
$caseRoot = Join-Path $fullOutputRoot 'case-preflight'
[void][System.IO.Directory]::CreateDirectory($caseLogRoot)
[void][System.IO.Directory]::CreateDirectory($caseRoot)
$builder = Join-Path $PSScriptRoot 'build_dispatch_core_harness.ps1'
$caseRunner = Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'
$pwsh = (Get-Command pwsh.exe -ErrorAction Stop).Source
$buildLogPath = Join-Path $fullOutputRoot 'builder.stdout.log'
$builderArgs = @(
    '-NoProfile', '-File', $builder,
    '-QualificationProfile', $profileName,
    '-SourceRole', 'Candidate',
    '-SourceRoot', $root,
    '-OutputRoot', $buildRoot
)
Write-Output ('WP4B_BUILD command=pwsh -NoProfile -File scripts/build_dispatch_core_harness.ps1 -QualificationProfile ' + $profileName + ' -SourceRole Candidate -SourceRoot <this-checkout> -OutputRoot "' + $buildRoot + '"')
$buildOutput = @(& $pwsh @builderArgs 2>&1)
$buildExit = $LASTEXITCODE
$buildOutput | ForEach-Object { [string]$_ } | Set-Content -LiteralPath $buildLogPath -Encoding UTF8
if ($buildExit -ne 0) { throw ('WP4B immutable dist build failed with exit ' + $buildExit + '; see ' + $buildLogPath) }

$manifestPath = Join-Path $buildRoot 'manifest.json'
$senderPath = Join-Path $buildRoot 'rt-native-acceptance.exe'
$minimalPath = Join-Path $buildRoot 'lean-receive-only.exe'
foreach ($required in @($manifestPath, $senderPath, $minimalPath)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) { throw ('WP4B builder omitted required artifact: ' + $required) }
}
$manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
Assert-PlaybackCoreLifecycleManifestIdentity -Manifest $manifest -ExpectedRole Candidate -RepositoryRoot $root | Out-Null
$manifestHash = Get-Wp4bSha256 $manifestPath
$senderHash = Get-Wp4bSha256 $senderPath
$minimalHash = Get-Wp4bSha256 $minimalPath
if ($senderHash -ne $manifest.binary_sha256 -or $minimalHash -ne $manifest.minimal_receiver_sha256 -or
    $manifest.source_revision -ne $initialIdentity.revision -or $manifest.source_tree_sha -ne $initialIdentity.tree -or
    $manifest.minimal_receiver_build_exit_code -ne 0 -or $manifest.qualification_plan.physical_execution_status -ne 'LOCKED_WP4B_AUTHORIZATION_REQUIRED') {
    throw 'WP4B built artifact identities do not match their exact source-bound manifest'
}

$preflightResults = [System.Collections.Generic.List[object]]::new()
$allRows = [System.Collections.Generic.List[object]]::new()
foreach ($row in $fixture.native_lifecycle_scenarios) {
    $allRows.Add([pscustomobject]@{
        row_id = [string]$row.row_id
        scenario = [string]$row.scenario
        workload = 'safety-smoke'
        width = 0
        row_kind = 'lifecycle-safety'
        receiver = 'WinForms'
        sample_seconds = 0
        timing_observer = $false
        expected = [string]$row.expected
        expected_report_status = [string]$row.expected_report_status
        operator_action = [string]$row.operator_action
        evidence = [string]$row.evidence
        conditional_unreached_status = [string]$row.conditional_unreached_status
    })
}
foreach ($row in $fixture.timing_workload.rows) {
    $allRows.Add([pscustomobject]@{
        row_id = [string]$row.row_id
        scenario = [string]$fixture.timing_workload.scenario
        workload = [string]$fixture.timing_workload.workload
        width = [int]$row.width
        row_kind = 'timing-characterization'
        receiver = 'lean-receive-only-v1'
        sample_seconds = 15
        timing_observer = $true
        expected = 'Complete 150-onset sender telemetry and exactly ' + (300 * [int]$row.width) + ' minimal receiver keyboard events; strict analyzer PASS.'
        expected_report_status = 'PASS'
        operator_action = 'Manually foreground only this run project-owned minimal ReceiveOnly window when prompted; confirm ENG-US and non-composition; do not type.'
        evidence = 'Minimal ready/live PID-HWND-image-hash-FILETIME-run binding; sender report and QPC telemetry; post-join signal/proof/settle/capture/actual receiver exit; strict minimal analyzer and observed case-exit receipt.'
        independent_run = [int]$row.independent_run
        block = [int]$row.block
        position = [int]$row.position
    })
}
if ($allRows.Count -ne 32 -or
    (@($allRows | ForEach-Object row_id | Select-Object -Unique)).Count -ne $allRows.Count -or
    (($allRows | ForEach-Object row_id) -join '|') -cne ($fixture.execution.row_order -join '|') -or
    $allRows[0].row_id -cne 'safety-canonical-single' -or
    (($allRows | Where-Object row_kind -eq 'timing-characterization' | ForEach-Object width) -join ',') -cne '1,5,15,5,15,1,15,1,5') {
    throw 'WP4B exact finite schedule must place the canonical-single checkpoint first, then all 22 safety rows, then timing widths 1,5,15 / 5,15,1 / 15,1,5'
}

$caseIndex = 0
foreach ($row in $allRows) {
    $caseIndex++
    $caseOutputRoot = Join-Path $caseRoot $row.row_id
    $caseLogPath = Join-Path $caseLogRoot ($row.row_id + '.log')
    if (Test-Path -LiteralPath $caseOutputRoot) { throw ('WP4B case preflight output path already exists: ' + $caseOutputRoot) }
    $caseArgs = @(
        '-NoProfile', '-File', $caseRunner,
        '-QualificationProfile', $profileName,
        '-Scenario', $row.scenario,
        '-Workload', $row.workload,
        '-TimingMarginUs', '500',
        '-GameFps', '60',
        '-HarnessPath', $senderPath,
        '-HarnessManifestPath', $manifestPath,
        '-OutputRoot', $caseOutputRoot,
        '-PreflightOnly'
    )
    if ($row.row_kind -eq 'timing-characterization') {
        $caseArgs += @('-PilotChordWidth', [string]$row.width, '-SampleSeconds', '15', '-TimingObserverForQualification')
    }
    Write-Output ('WP4B_PREFLIGHT row=' + $row.row_id + ' scenario=' + $row.scenario + ' kind=' + $row.row_kind + ' receiver=' + $row.receiver + ' width=' + $row.width)
    $caseOutput = @(& $pwsh @caseArgs 2>&1)
    $caseExit = $LASTEXITCODE
    $caseText = ($caseOutput | ForEach-Object { [string]$_ }) -join [Environment]::NewLine
    Set-Content -LiteralPath $caseLogPath -Value $caseText -Encoding UTF8
    $expectedWidthText = if ($row.width -gt 0) { ' pilot_chord_width=' + $row.width } else { '' }
    if ($caseExit -ne 0 -or
        $caseText -notmatch ('CASE_PREFLIGHT_ONLY PASS profile=' + [regex]::Escape($profileName) + ' role=Candidate schema=5 scenario=' + [regex]::Escape($row.scenario) + ' workload=' + [regex]::Escape($row.workload)) -or
        ($row.width -gt 0 -and $caseText -notmatch [regex]::Escape($expectedWidthText)) -or
        $caseText -notmatch 'receiver_started=false harness_started=false output_created=false' -or
        (Test-Path -LiteralPath $caseOutputRoot)) {
        throw ('WP4B case preflight failed or created output (exit=' + $caseExit + ', row=' + $row.row_id + '); see ' + $caseLogPath)
    }
    $preflightResults.Add([ordered]@{
        row_id = $row.row_id
        scenario = $row.scenario
        row_kind = $row.row_kind
        width = $row.width
        exit_code = $caseExit
        status = 'CASE_PREFLIGHT_ONLY PASS'
        output_created = $false
        receiver_started = $false
        harness_started = $false
        case_output_log = [System.IO.Path]::GetFullPath($caseLogPath)
        case_output_log_sha256 = Get-Wp4bSha256 $caseLogPath
        case_output_root_absent = $true
        receiver = $row.receiver
    })
}

$machine = Get-Wp4bMachineContext
$machine.receiver_pid = 'NOT_RUN'
$machine.receiver_hwnd = 'NOT_RUN'
$machine.receiver_thread_hkl = 'NOT_RUN'
$machine.ime_composition_state = 'NOT_RUN'

$provenanceBindings = Get-Wp4bProvenanceBindings -RepositoryRoot $root
$machineContextSha256 = Get-Wp4bMachineContextHash -Value $machine
$finalIdentity = Get-PlaybackCoreLifecycleRunnerIdentity -RunnerRoot $root -ProfileVersion 4
if ($finalIdentity.revision -ne $initialIdentity.revision -or $finalIdentity.tree -ne $initialIdentity.tree -or
    -not $finalIdentity.clean -or $finalIdentity.candidate_lineage_tip_revision -ne $initialIdentity.candidate_lineage_tip_revision -or
    (Get-Wp4bSha256 $manifestPath) -ne $manifestHash -or (Get-Wp4bSha256 $senderPath) -ne $senderHash -or (Get-Wp4bSha256 $minimalPath) -ne $minimalHash -or
    (Get-Wp4bMachineContextHash -Value (Get-Wp4bMachineContext)) -ne $machineContextSha256) {
    throw 'WP4B source, remote tip, machine context or built artifact identity changed during preparation'
}
foreach ($binding in $provenanceBindings.entries) {
    if ((Get-Wp4bSha256 (Join-Path $root ($binding.path.Replace('/', '\')))) -cne $binding.sha256) {
        throw ('WP4B source provenance changed during preparation: ' + $binding.path)
    }
}

$manifestProvenance = @($manifest.runner_script_provenance | ForEach-Object {
    [ordered]@{ path = [string]$_.source_path; sha256 = [string]$_.sha256 }
})
$artifactHashes = [ordered]@{
    cargo_lock_sha256 = [string]$manifest.cargo_lock_sha256
    fixture_sha256 = Get-Wp4bSha256 $fixturePath
    sender_manifest_sha256 = $manifestHash
    sender_binary_sha256 = $senderHash
    minimal_receiver_sha256 = $minimalHash
    minimal_receiver_build_exit_code = [int]$manifest.minimal_receiver_build_exit_code
    winforms_sink_script_sha256 = [string](@($manifest.runner_script_provenance | Where-Object source_path -eq 'scripts/native_acceptance_sink.ps1')[0].sha256)
    winforms_host_executable_path = $pwsh
    winforms_host_executable_sha256 = Get-Wp4bSha256 $pwsh
    preparation_script_sha256 = Get-Wp4bSha256 $PSCommandPath
    case_runner_script_sha256 = Get-Wp4bSha256 $caseRunner
    harness_builder_script_sha256 = Get-Wp4bSha256 $builder
    wp4b_provenance_sha256 = $provenanceBindings.sha256
    machine_context_sha256 = $machineContextSha256
}
$executionRoot = Join-Path $fullOutputRoot 'execution'
$plan = [ordered]@{
    schema_version = 2
    execution_contract = 'lean-native-playback-wp4b-execution-v1'
    status = 'PREPARED_NOT_AUTHORIZED'
    profile = $profileName
    workload_version = $fixture.workload_version
    mode = 'PreflightOnly'
    physical_execution = 'NOT_AUTHORIZED'
    prepared_utc = [DateTimeOffset]::UtcNow.ToString('O')
    source = [ordered]@{
        branch = $finalIdentity.branch
        revision = $finalIdentity.revision
        tree = $finalIdentity.tree
        clean = $finalIdentity.clean
        remote_branch = $profile.CandidateLineageBranch
        remote_tip = $finalIdentity.candidate_lineage_tip_revision
        baseline_revision = $profile.BaselineRevision
        baseline_tree = $profile.BaselineTree
        checkout_root = $finalIdentity.root
        byte_identical_checkout_required = $true
        cargo_lock_sha256 = [string]$manifest.cargo_lock_sha256
    }
    machine_context = $machine
    machine_context_sha256 = $machineContextSha256
    execution_root = [System.IO.Path]::GetFullPath($executionRoot)
    execution_root_must_be_fresh = $true
    build = [ordered]@{
        rustc = $manifest.rustc_version
        cargo = $manifest.cargo_version
        target = $manifest.target
        profile = $manifest.cargo_profile
        sender_features = @($manifest.cargo_features)
        minimal_receiver_feature = $manifest.minimal_receiver_feature
        sender_build_exit_code = [int]$manifest.cargo_build_exit_code
        minimal_receiver_build_exit_code = [int]$manifest.minimal_receiver_build_exit_code
        output_root = $fullOutputRoot
        manifest_path = [System.IO.Path]::GetFullPath($manifestPath)
        sender_binary_path = [System.IO.Path]::GetFullPath($senderPath)
        minimal_receiver_path = [System.IO.Path]::GetFullPath($minimalPath)
        manifest_sha256 = $manifestHash
        sender_binary_sha256 = $senderHash
        minimal_receiver_sha256 = $minimalHash
        cargo_lock_sha256 = [string]$manifest.cargo_lock_sha256
        runner_provenance = $manifestProvenance
        wp4b_runner_provenance = $provenanceBindings.entries
        wp4b_runner_provenance_sha256 = $provenanceBindings.sha256
        artifacts = $artifactHashes
    }
    finite_matrix = $fixture
    approved_row_order = @($allRows | ForEach-Object { [string]$_.row_id })
    integration_checkpoint = 'safety-canonical-single'
    scheduled_rows = $allRows.ToArray()
    preflights = [ordered]@{
        planned_rows = $allRows.Count
        passed_rows = $preflightResults.Count
        results = $preflightResults.ToArray()
    }
    independent_approval_hashes = [ordered]@{
        status = 'NOT_PROVIDED; preparation hashes are not owner authorization'
        independently_supply = @(
            'plan SHA-256', 'source.revision', 'source.tree', 'source.cargo_lock_sha256',
            'build.manifest_sha256', 'build.sender_binary_sha256', 'build.minimal_receiver_sha256',
            'build.artifacts.winforms_sink_script_sha256', 'build.artifacts.winforms_host_executable_path',
            'build.artifacts.winforms_host_executable_sha256', 'build.artifacts.fixture_sha256',
            'build.wp4b_runner_provenance_sha256', 'machine_context_sha256',
            'execution_root', 'approved_row_order'
        )
        plan_sha256_location = 'plan.sha256 sidecar, produced after serializing plan.json'
    }
    owner_authorization = [ordered]@{
        status = 'NOT_AUTHORIZED_IN_WP4B_PREPARATION'
        leader_review_of_runnable_entry_gates_required = $true
        owner_consent_required = $true
        exact_scope = $fixture.owner_scope
    }
    native_evidence = [ordered]@{
        status = 'NOT RUN'
        native_receiver_launched = $false
        native_harness_launched = $false
        sendinput_calls = 0
        physical_stream_parity = 'NOT RUN'
        physical_timing = 'NOT RUN'
        wp2_wp3_physical_speedup = 'NOT ESTABLISHED'
    }
}
$planPath = Join-Path $fullOutputRoot 'plan.json'
if (Test-Path -LiteralPath $planPath) { throw 'WP4B plan path already exists' }
$json = $plan | ConvertTo-Json -Depth 40
[System.IO.File]::WriteAllText($planPath, $json + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
$planHash = Get-Wp4bSha256 $planPath
$planHashPath = Join-Path $fullOutputRoot 'plan.sha256'
[System.IO.File]::WriteAllText($planHashPath, $planHash + '  plan.json' + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))

Write-Output ('WP4B_PLAN ' + $planPath + ' sha256=' + $planHash)
Write-Output ('WP4B_MANIFEST ' + $manifestPath + ' sha256=' + $manifestHash)
Write-Output ('WP4B_SENDER ' + $senderPath + ' sha256=' + $senderHash)
Write-Output ('WP4B_MINIMAL_RECEIVER ' + $minimalPath + ' sha256=' + $minimalHash)
Write-Output ('WP4B_PREFLIGHTS ' + $preflightResults.Count + '/' + $allRows.Count + ' passed; receiver_started=false harness_started=false SendInput=0')
Write-Output ('WP4B_EXECUTION_ROOT ' + $executionRoot + ' exists=' + (Test-Path -LiteralPath $executionRoot))
Write-Output ('WP4B_MACHINE ' + ($machine | ConvertTo-Json -Compress -Depth 8))
Write-Output ('WP4B_PROVENANCE ' + $provenanceBindings.sha256 + ' files=' + $provenanceBindings.entries.Count)
Write-Output ('WP4B_MACHINE_CONTEXT_SHA256 ' + $machineContextSha256)
Write-Output 'WP4B_NATIVE_NOT_RUN physical_execution=NOT_AUTHORIZED'
