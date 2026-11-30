# Dot-sourced by the existing V4 acceptance runner and the ordered campaign
# coordinator. This is a narrow WP4B binding adapter, not a second runner.

function Get-Wp4bBindingArguments {
    [ordered]@{
        plan_sha256 = [string]$Wp4bExpectedPlanSha256
        source_revision = [string]$Wp4bExpectedSourceRevision
        source_tree = [string]$Wp4bExpectedSourceTree
        cargo_lock_sha256 = [string]$Wp4bExpectedCargoLockSha256
        manifest_sha256 = [string]$Wp4bExpectedManifestSha256
        sender_sha256 = [string]$Wp4bExpectedSenderSha256
        minimal_receiver_sha256 = [string]$Wp4bExpectedMinimalReceiverSha256
        winforms_sink_script_sha256 = [string]$Wp4bExpectedWinFormsScriptSha256
        winforms_host_path = [string]$Wp4bExpectedWinFormsHostPath
        winforms_host_sha256 = [string]$Wp4bExpectedWinFormsHostSha256
        fixture_sha256 = [string]$Wp4bExpectedFixtureSha256
        runner_provenance_sha256 = [string]$Wp4bExpectedProvenanceSha256
        machine_context_sha256 = [string]$Wp4bExpectedMachineContextSha256
    }
}

function Get-Wp4bCurrentLocalIdentity {
    param([Parameter(Mandatory)] [string]$ExpectedRemoteTip)
    Get-PlaybackCoreLifecycleLocalRunnerIdentity -RunnerRoot $root -ProfileVersion 4 -ExpectedRemoteTip $ExpectedRemoteTip
}

function Assert-Wp4bLocalBindings {
    param([Parameter(Mandatory)] [object]$Context)
    $expected = Get-Wp4bBindingArguments
    $planPath = [string]$Context.plan_path
    $manifestPath = [string]$Context.manifest_path
    $senderPath = [string]$Context.sender_path
    $minimalPath = [string]$Context.minimal_receiver_path
    $fixturePath = Join-Path $root 'scripts\fixtures\lean-native-playback-wp4b-v1.json'
    $manifest = $Context.manifest
    $plan = $Context.plan

    $current = Get-Wp4bCurrentLocalIdentity -ExpectedRemoteTip $expected.source_revision
    if ($current.revision -cne $expected.source_revision -or $current.tree -cne $expected.source_tree -or
        -not $current.clean -or $current.root -ine [string]$plan.source.checkout_root -or
        $current.branch -cne 'refactor/lean-native-playback-core') {
        throw 'WP4B local source revision, tree, branch, checkout or cleanliness drifted'
    }
    if ((Get-Wp4bSha256 (Join-Path $root 'Cargo.lock')) -cne $expected.cargo_lock_sha256 -or
        (Get-Wp4bSha256 $planPath) -cne $expected.plan_sha256 -or
        (Get-Wp4bSha256 $manifestPath) -cne $expected.manifest_sha256 -or
        (Get-Wp4bSha256 $senderPath) -cne $expected.sender_sha256 -or
        (Get-Wp4bSha256 $minimalPath) -cne $expected.minimal_receiver_sha256 -or
        (Get-Wp4bSha256 $fixturePath) -cne $expected.fixture_sha256) {
        throw 'WP4B local plan, lock, manifest, sender, minimal receiver or fixture hash drifted'
    }
    $actualProvenance = Get-Wp4bProvenanceBindings -RepositoryRoot $root
    if ($actualProvenance.sha256 -cne $expected.runner_provenance_sha256 -or
        $actualProvenance.sha256 -cne [string]$plan.build.wp4b_runner_provenance_sha256) {
        throw 'WP4B runner-provenance bundle hash drifted'
    }
    if ((Get-Wp4bMachineContextHash -Value $Context.machine_context) -cne $expected.machine_context_sha256 -or
        $expected.machine_context_sha256 -cne [string]$plan.machine_context_sha256) {
        throw 'WP4B exact machine UUID, boot, session, desktop, QPC, AC or power-scheme context drifted'
    }
    if ([string]$manifest.source_revision -cne $expected.source_revision -or
        [string]$manifest.source_tree_sha -cne $expected.source_tree -or
        [string]$manifest.cargo_lock_sha256 -cne $expected.cargo_lock_sha256 -or
        [string]$manifest.binary_sha256 -cne $expected.sender_sha256 -or
        [string]$manifest.minimal_receiver_sha256 -cne $expected.minimal_receiver_sha256 -or
        [string]$manifest.minimal_receiver_path -ine $minimalPath -or
        [string]$manifest.binary_path -ine $senderPath -or
        [string]$manifest.qualification_profile -cne 'PlaybackCoreLifecycleV4' -or
        [string]$manifest.source_role -cne 'Candidate') {
        throw 'WP4B built manifest or executable paths do not match independent bindings'
    }
    if ((Get-Wp4bSha256 $expected.winforms_host_path) -cne $expected.winforms_host_sha256 -or
        [string]::Equals([string]$expected.winforms_host_path, [string]$pwshPath, [StringComparison]::OrdinalIgnoreCase) -eq $false -or
        (Get-Wp4bSha256 (Join-Path $root 'scripts\native_acceptance_sink.ps1')) -cne $expected.winforms_sink_script_sha256) {
        throw 'WP4B WinForms host path/hash or ReceiveOnly sink script hash changed'
    }
    $machine = Get-Wp4bMachineContext
    $machine.receiver_pid = 'NOT_RUN'
    $machine.receiver_hwnd = 'NOT_RUN'
    $machine.receiver_thread_hkl = 'NOT_RUN'
    $machine.ime_composition_state = 'NOT_RUN'
    if ((Get-Wp4bMachineContextHash -Value $machine) -cne $expected.machine_context_sha256) {
        throw 'WP4B machine or desktop/power/QPC context changed during row execution'
    }
    Assert-PlaybackCoreLifecycleManifestIdentity -Manifest $manifest -ExpectedRole Candidate -RepositoryRoot $root | Out-Null
    Assert-ImmutableHarnessManifestIntegrity -Manifest $manifest -ManifestPath $manifestPath | Out-Null
    Assert-PlaybackCoreLifecycleRunnerProvenance -Manifest $manifest -RunnerIdentity $current -RunnerRoot $root | Out-Null
    $true
}

function Assert-Wp4bCaseEntry {
    param(
        [Parameter(Mandatory)] [string]$PlanPath,
        [Parameter(Mandatory)] [string]$ManifestPath,
        [Parameter(Mandatory)] [string]$OutputRoot,
        [Parameter(Mandatory)] [string]$RowId,
        [Parameter(Mandatory)] [string]$RunId,
        [Parameter(Mandatory)] [string]$AttemptPath
    )
    if (-not $OwnerApprovedReceiveOnlyRun -or -not $Wp4bObservedInner -or
        [string]::IsNullOrWhiteSpace($Wp4bRowId) -or [string]::IsNullOrWhiteSpace($Wp4bRunId) -or
        [string]::IsNullOrWhiteSpace($Wp4bPlanPath) -or [string]::IsNullOrWhiteSpace($Wp4bAttemptPath) -or
        $ConfirmedImeState -cne 'non-composition') {
        throw 'PlaybackCoreLifecycleV4 execution is locked to the exact WP4B campaign entry with explicit owner approval and non-composition confirmation'
    }
    if ($RunId -notmatch '^[a-f0-9]{32}$') { throw 'WP4B run identity must be a generated 32-hex row token' }

    $planFull = Assert-Wp4bExternalPath -Path $PlanPath -RepositoryRoot $root -Label 'WP4B approved plan' -MustExist
    $manifestFull = Assert-Wp4bExternalPath -Path $ManifestPath -RepositoryRoot $root -Label 'WP4B immutable manifest' -MustExist
    $outputFull = Assert-Wp4bExternalPath -Path $OutputRoot -RepositoryRoot $root -Label 'WP4B execution root'
    $attemptFull = Assert-Wp4bExternalPath -Path $AttemptPath -RepositoryRoot $root -Label 'WP4B observed attempt record' -MustExist
    if ((Get-Wp4bSha256 $planFull) -cne $Wp4bExpectedPlanSha256) { throw 'WP4B approved plan SHA-256 mismatch' }
    $plan = Get-Content -LiteralPath $planFull -Raw | ConvertFrom-Json
    if ($plan.schema_version -ne 2 -or $plan.execution_contract -cne 'lean-native-playback-wp4b-execution-v1' -or
        $plan.status -cne 'PREPARED_NOT_AUTHORIZED' -or $plan.physical_execution -cne 'NOT_AUTHORIZED' -or
        $plan.profile -cne 'PlaybackCoreLifecycleV4' -or $plan.mode -cne 'PreflightOnly' -or
        $plan.source.revision -cne $Wp4bExpectedSourceRevision -or $plan.source.tree -cne $Wp4bExpectedSourceTree -or
        $plan.source.cargo_lock_sha256 -cne $Wp4bExpectedCargoLockSha256 -or
        $plan.build.manifest_sha256 -cne $Wp4bExpectedManifestSha256 -or
        $plan.build.sender_binary_sha256 -cne $Wp4bExpectedSenderSha256 -or
        $plan.build.minimal_receiver_sha256 -cne $Wp4bExpectedMinimalReceiverSha256 -or
        $plan.build.artifacts.winforms_sink_script_sha256 -cne $Wp4bExpectedWinFormsScriptSha256 -or
        $plan.build.artifacts.winforms_host_executable_path -ine $Wp4bExpectedWinFormsHostPath -or
        $plan.build.artifacts.winforms_host_executable_sha256 -cne $Wp4bExpectedWinFormsHostSha256 -or
        $plan.build.artifacts.fixture_sha256 -cne $Wp4bExpectedFixtureSha256 -or
        $plan.build.wp4b_runner_provenance_sha256 -cne $Wp4bExpectedProvenanceSha256 -or
        $plan.machine_context_sha256 -cne $Wp4bExpectedMachineContextSha256 -or
        [System.IO.Path]::GetFullPath([string]$plan.execution_root) -ine $outputFull -or
        $plan.approved_row_order.Count -ne 32 -or $plan.scheduled_rows.Count -ne 32 -or
        $plan.preflights.planned_rows -ne 32 -or $plan.preflights.passed_rows -ne 32 -or
        $plan.preflights.results.Count -ne 32 -or $plan.integration_checkpoint -cne 'safety-canonical-single') {
        throw 'WP4B plan contract, row matrix, independent approval values or execution root mismatch'
    }
    if (-not [System.IO.Path]::IsPathFullyQualified($Wp4bExpectedWinFormsHostPath) -or
        $Wp4bExpectedWinFormsHostPath -ine (Get-Command pwsh.exe -ErrorAction Stop).Source) {
        throw 'WP4B expected WinForms host must be the exact local pwsh.exe path'
    }
    if ((Get-Wp4bSha256 (Join-Path $root 'Cargo.lock')) -cne $Wp4bExpectedCargoLockSha256) {
        throw 'WP4B Cargo.lock bytes differ from approved lock digest'
    }
    $manifest = Get-Content -LiteralPath $manifestFull -Raw | ConvertFrom-Json
    $senderPath = [System.IO.Path]::GetFullPath([string]$plan.build.sender_binary_path)
    $minimalPath = [System.IO.Path]::GetFullPath([string]$plan.build.minimal_receiver_path)
    if ((Get-Wp4bSha256 $Wp4bExpectedWinFormsHostPath) -cne $Wp4bExpectedWinFormsHostSha256) {
        throw 'WP4B PowerShell host executable SHA-256 mismatch'
    }

    $machine = Get-Wp4bMachineContext
    $machine.receiver_pid = 'NOT_RUN'
    $machine.receiver_hwnd = 'NOT_RUN'
    $machine.receiver_thread_hkl = 'NOT_RUN'
    $machine.ime_composition_state = 'NOT_RUN'
    $machineHash = Get-Wp4bMachineContextHash -Value $machine
    if ($machineHash -cne $Wp4bExpectedMachineContextSha256) { throw 'WP4B current machine context differs from independent owner scope' }

    $rowIds = @($plan.approved_row_order | ForEach-Object { [string]$_ })
    if (($rowIds | Select-Object -Unique).Count -ne 32 -or
        $rowIds[0] -cne 'safety-canonical-single' -or
        (@($plan.scheduled_rows | ForEach-Object row_id) -join '|') -cne ($rowIds -join '|')) {
        throw 'WP4B approved row order has a duplicate, missing or substituted row'
    }
    for ($preflightIndex = 0; $preflightIndex -lt 32; $preflightIndex++) {
        $preflight = $plan.preflights.results[$preflightIndex]
        if ([string]$preflight.row_id -cne $rowIds[$preflightIndex] -or
            [string]$preflight.status -cne 'CASE_PREFLIGHT_ONLY PASS' -or
            [bool]$preflight.receiver_started -or [bool]$preflight.harness_started -or [bool]$preflight.output_created) {
            throw ('WP4B exact row lacks a positive nonphysical preflight result: ' + $rowIds[$preflightIndex])
        }
        $preflightLog = Assert-Wp4bExternalPath -Path ([string]$preflight.case_output_log) `
            -RepositoryRoot $root -Label ('WP4B preflight log ' + $rowIds[$preflightIndex]) -MustExist
        if ((Get-Wp4bSha256 $preflightLog) -cne [string]$preflight.case_output_log_sha256) {
            throw ('WP4B preflight log hash mismatch: ' + $rowIds[$preflightIndex])
        }
    }
    $index = [Array]::IndexOf($rowIds, $RowId)
    if ($index -lt 0 -or [string]$plan.scheduled_rows[$index].row_id -cne $RowId) {
        throw ('WP4B row identity is not in the approved plan: ' + $RowId)
    }
    $row = $plan.scheduled_rows[$index]
    if ([string]$row.scenario -cne $Scenario -or [string]$row.workload -cne $Workload -or
        [int]$row.width -ne [int]$PilotChordWidth -or [int]$row.sample_seconds -ne [int]$SampleSeconds -or
        [string]$row.row_kind -cne $(if ($row.receiver -eq 'lean-receive-only-v1') { 'timing-characterization' } else { 'lifecycle-safety' })) {
        throw 'WP4B row command line scenario, workload, width, sample or receiver differs from exact approved row'
    }
    if ([string]$plan.preflights.results[$index].row_id -cne $RowId -or
        [string]$plan.preflights.results[$index].status -cne 'CASE_PREFLIGHT_ONLY PASS' -or
        [bool]$plan.preflights.results[$index].receiver_started -or
        [bool]$plan.preflights.results[$index].harness_started -or
        [bool]$plan.preflights.results[$index].output_created) {
        throw 'WP4B exact row lacks a positive nonphysical preflight result'
    }
    if ([string]$plan.scheduled_rows[0].row_id -cne 'safety-canonical-single' -or
        [string]$plan.scheduled_rows[0].scenario -cne 'canonical-single') {
        throw 'WP4B canonical-single row is not the first in-campaign integration checkpoint'
    }

    $attempt = $null
    $attemptDeadline = [Diagnostics.Stopwatch]::StartNew()
    while ($attemptDeadline.ElapsedMilliseconds -lt 10000) {
        if (Test-Path -LiteralPath $attemptFull -PathType Leaf) {
            try { $attempt = Get-Content -LiteralPath $attemptFull -Raw | ConvertFrom-Json } catch { $attempt = $null }
            if ($attempt -and $attempt.case_process_id -and $attempt.case_process_start_filetime) { break }
        }
        Start-Sleep -Milliseconds 20
    }
    $self = [Diagnostics.Process]::GetCurrentProcess()
    $selfStart = $self.StartTime.ToUniversalTime().ToFileTimeUtc().ToString()
    $token = [string]$env:SKY_WP4B_CAMPAIGN_TOKEN
    $tokenBytes = [System.Text.UTF8Encoding]::new($false).GetBytes($token)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { $tokenHash = [Convert]::ToHexString($sha.ComputeHash($tokenBytes)).ToLowerInvariant() }
    finally { $sha.Dispose() }
    if (-not $attempt -or $attempt.row_id -cne $RowId -or $attempt.run_id -cne $RunId -or
        $attempt.plan_sha256 -cne $Wp4bExpectedPlanSha256 -or $attempt.manifest_sha256 -cne $Wp4bExpectedManifestSha256 -or
        [int]$attempt.case_process_id -ne $PID -or [string]$attempt.case_process_start_filetime -cne $selfStart -or
        $attempt.campaign_token_sha256 -cne $tokenHash -or
        $attempt.remote_proof.contract -cne 'playback-core-lifecycle-v4-remote-tip-proof-v1' -or
        $attempt.remote_proof.status -cne 'VERIFIED' -or
        $attempt.remote_proof.expected_tip -cne $Wp4bExpectedSourceRevision -or
        $attempt.remote_proof.observed_tip -cne $Wp4bExpectedSourceRevision -or
        $attempt.remote_proof.branch -cne 'refactor/lean-native-playback-core' -or
        $attempt.remote_proof.timeout_ms -ne 30000 -or
        [DateTimeOffset]::Parse([string]$attempt.remote_proof.started_utc) -gt [DateTimeOffset]::Parse([string]$attempt.remote_proof.completed_utc)) {
        throw 'WP4B campaign attempt, observer process identity or one bounded pre-receiver remote proof is missing or mismatched'
    }
    $reportScript = Join-Path $PSScriptRoot 'report_lean_playback_wp4b.mjs'
    for ($priorIndex = 0; $priorIndex -lt $index; $priorIndex++) {
        & node $reportScript continuation $planFull $Wp4bExpectedPlanSha256 $manifestFull `
            $Wp4bExpectedManifestSha256 $outputFull ([string]$rowIds[$priorIndex])
        if ($LASTEXITCODE -ne 0) {
            throw ('WP4B row is out of approved order or a previous row is not strictly finalized: ' + $rowIds[$priorIndex])
        }
    }
    if ((Get-Wp4bSha256 $manifestFull) -cne $Wp4bExpectedManifestSha256) { throw 'WP4B immutable manifest SHA-256 mismatch' }
    if ([System.IO.Path]::GetFullPath([string]$manifest.binary_path) -ine $senderPath -or
        [System.IO.Path]::GetFullPath([string]$manifest.minimal_receiver_path) -ine $minimalPath) {
        throw 'WP4B approved sender or minimal receiver path does not match the manifest'
    }

    $rowDir = Join-Path $outputFull $RowId
    if (-not (Test-Path -LiteralPath $rowDir -PathType Container) -or
        (Test-Path -LiteralPath (Join-Path $rowDir 'completion-receipt.json')) -or
        (Test-Path -LiteralPath (Join-Path $rowDir 'analysis.json')) -or
        (Test-Path -LiteralPath (Join-Path $rowDir 'failure.json')) -or
        (Test-Path -LiteralPath (Join-Path $rowDir 'runner-failure.json'))) {
        throw 'WP4B row was already attempted, finalized, failed or substituted; retry is forbidden'
    }

    $bindings = Get-Wp4bBindingArguments
    $context = [pscustomobject]@{
        plan = $plan; plan_path = $planFull; manifest = $manifest; manifest_path = $manifestFull
        sender_path = $senderPath; minimal_receiver_path = $minimalPath; output_root = $outputFull
        row = $row; row_index = $index; attempt = $attempt; attempt_path = $attemptFull
        machine_context = $machine; bindings = $bindings; runner_identity = $null
        row_directory = $rowDir
    }
    $context.runner_identity = Get-Wp4bCurrentLocalIdentity -ExpectedRemoteTip $Wp4bExpectedSourceRevision
    Assert-Wp4bLocalBindings -Context $context | Out-Null
    $context
}

function Wait-Wp4bReadyRecord {
    param([Parameter(Mandatory)] [string]$Path, [Parameter(Mandatory)] [Diagnostics.Process]$Process)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.ElapsedMilliseconds -lt 20000 -and -not $Process.HasExited -and
        -not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        Start-Sleep -Milliseconds 50
    }
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw ('WP4B minimal receiver did not publish ready.json; exited=' + $Process.HasExited)
    }
    Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
}

function New-Wp4bInvocationRecord {
    param(
        [Parameter(Mandatory)] [System.Collections.IDictionary]$Base,
        [Parameter(Mandatory)] [object]$Context,
        [Parameter(Mandatory)] [string]$ReceiverSha256,
        [Parameter(Mandatory)] [string]$Hkl,
        [Parameter(Mandatory)] [string]$ImeState,
        [switch]$OperatorFocusScenario
    )
    $row = $Context.row
    $base['row_id'] = [string]$row.row_id
    $base['receiver'] = if ([string]$row.receiver -ceq 'WinForms') { 'WinForms' } else { 'Minimal' }
    $base['plan_sha256'] = [string]$Context.bindings.plan_sha256
    $base['manifest_sha256'] = [string]$Context.bindings.manifest_sha256
    $base['receiver_sha256'] = $ReceiverSha256
    $base['hkl'] = $Hkl
    $base['ime_state'] = $ImeState
    $base['operator_foreground_only'] = $true
    $base['foreground_activation_policy'] = 'operator-only-fail-closed'
    $base['receiver_admission_path'] = 'receiver-admission.json'
    $base['owner_process_termination_path'] = if ([string]$row.scenario -ceq 'owner-process-termination') {
        'owner-process-termination.json'
    } else { $null }
    $base['wp4b'] = [ordered]@{
        contract = 'lean-native-playback-wp4b-execution-v1'
        row_id = [string]$row.row_id
        row_index = [int]$Context.row_index
        receiver = [string]$row.receiver
        receiver_sha256 = $ReceiverSha256
        plan_sha256 = [string]$Context.bindings.plan_sha256
        manifest_sha256 = [string]$Context.bindings.manifest_sha256
        fixture_sha256 = [string]$Context.bindings.fixture_sha256
        runner_provenance_sha256 = [string]$Context.bindings.runner_provenance_sha256
        machine_context_sha256 = [string]$Context.bindings.machine_context_sha256
        attempt_path = [IO.Path]::GetFileName([string]$Context.attempt_path)
        operator_foreground_only = $true
        foreground_activation_policy = 'operator-only-fail-closed'
        operator_foreground_contract = if ($OperatorFocusScenario) {
            'sampled-20ms-exact-sink-probe-third-party-fail-closed-transient-edges-may-be-unobserved'
        } else { $null }
    }
    $Base
}

function New-Wp4bReceiverAdmissionReceipt {
    param(
        [Parameter(Mandatory)] [ValidateSet('WinForms', 'Minimal')] [string]$Receiver,
        [Parameter(Mandatory)] [string]$RunId,
        [Parameter(Mandatory)] [object]$Identity,
        [Parameter(Mandatory)] [object]$OperatorWait,
        [Parameter(Mandatory)] [object]$BeforeSenderLaunch,
        [Parameter(Mandatory)] [string]$ImeState
    )
    [ordered]@{
        schema = 1
        contract = 'wp4b-structured-receiver-admission-v1'
        receiver = $Receiver
        run_id = $RunId
        ime_state = $ImeState
        identity = $Identity
        operator_wait = $OperatorWait
        before_sender_launch = $BeforeSenderLaunch
    }
}

function Get-Wp4bReceiverAdmissionClassification {
    param(
        [Parameter(Mandatory)] [object]$ProcessObservation,
        [Parameter(Mandatory)] [object]$WindowObservation,
        [Parameter(Mandatory)] [object]$Ready,
        [Parameter(Mandatory)] [ValidateSet('WinForms', 'Minimal')] [string]$Receiver,
        [Parameter(Mandatory)] [string]$Phase,
        [Parameter(Mandatory)] [string]$ExpectedImagePath,
        [Parameter(Mandatory)] [string]$ExpectedProcessStartFiletime,
        [Parameter(Mandatory)] [int]$ExpectedSessionId,
        [Parameter(Mandatory)] [string]$ExpectedReceiverSha256,
        [Parameter(Mandatory)] [string]$ImeState
    )
    $readyStartField = if ($Receiver -eq 'Minimal') { 'process_start_filetime' } else { 'process_start_time_filetime' }
    $otherReadyStartField = if ($Receiver -eq 'Minimal') { 'process_start_time_filetime' } else { 'process_start_filetime' }
    $readyStartPresent = $false
    $otherReadyStartPresent = $false
    $readyStartValue = $null
    if ($Ready -is [System.Collections.IDictionary]) {
        foreach ($key in $Ready.Keys) {
            if ([string]$key -ceq $readyStartField) { $readyStartPresent = $true; $readyStartValue = $Ready[$key] }
            if ([string]$key -ceq $otherReadyStartField) { $otherReadyStartPresent = $true }
        }
    } else {
        $readyStartProperty = @($Ready.PSObject.Properties | Where-Object { [string]$_.Name -ceq $readyStartField })
        $otherReadyStartProperty = @($Ready.PSObject.Properties | Where-Object { [string]$_.Name -ceq $otherReadyStartField })
        if ($readyStartProperty.Count -eq 1) { $readyStartPresent = $true; $readyStartValue = $readyStartProperty[0].Value }
        $otherReadyStartPresent = $otherReadyStartProperty.Count -gt 0
    }
    $readyStartText = if ($readyStartPresent -and $null -ne $readyStartValue) {
        [Convert]::ToString($readyStartValue, [Globalization.CultureInfo]::InvariantCulture)
    } else { '' }
    $readyStartDecimal = $readyStartText -cmatch '^[0-9]+$'
    $failures = [System.Collections.Generic.List[string]]::new()
    if ($ImeState -cne 'non-composition') { $failures.Add('operator_ime_state_not_non_composition') }
    if ([bool]$ProcessObservation.process_exited -or [int]$ProcessObservation.session_id -ne $ExpectedSessionId) {
        $failures.Add('receiver_exited_or_session_mismatch')
    }
    $hwnd = [long]$Ready.hwnd
    if ($hwnd -le 0 -or [int]$WindowObservation.thread_id -eq 0 -or
        [int]$WindowObservation.owner_pid -ne [int]$ProcessObservation.pid -or
        [int]$Ready.pid -ne [int]$ProcessObservation.pid) {
        $failures.Add('receiver_window_owner_mismatch')
    }
    $actualStartFiletime = [string]$ProcessObservation.process_start_filetime
    $actualImagePath = [string]$ProcessObservation.process_image_path
    $imageMatches = $false
    if ($actualImagePath) {
        try { $imageMatches = [IO.Path]::GetFullPath($actualImagePath) -ieq [IO.Path]::GetFullPath($ExpectedImagePath) }
        catch { $imageMatches = $false }
    }
    if ([int]$ProcessObservation.pid -ne [int]$Ready.pid -or
        $actualStartFiletime -cne $ExpectedProcessStartFiletime -or -not $imageMatches) {
        $failures.Add('receiver_process_incarnation_or_image_mismatch')
    }
    if (-not $readyStartPresent -or -not $readyStartDecimal) {
        $failures.Add('receiver_ready_process_start_field_missing_or_invalid')
    } elseif ($readyStartText -cne $ExpectedProcessStartFiletime) {
        $failures.Add('receiver_ready_process_start_filetime_mismatch')
    }
    if ($otherReadyStartPresent) { $failures.Add('receiver_ready_process_start_alias_field_present') }

    $expectedClass = if ($Receiver -eq 'Minimal') { 'Sky Auto Player Minimal ReceiveOnly V1' } else { $null }
    if ($Receiver -eq 'Minimal') {
        if ($Ready.kind -cne 'lean-receive-only-v1' -or $Ready.schema -ne 1 -or
            $Ready.receiver_sha256 -cne $ExpectedReceiverSha256 -or $WindowObservation.window_class -cne $expectedClass) {
            $failures.Add('receiver_window_class_or_artifact_mismatch')
        }
    } elseif ($Ready.schema_version -ne 3 -or $Ready.event_schema_version -ne 3 -or
        $Ready.role -cne 'ReceiveOnly' -or $Ready.sink_kind -cne 'SkyAutoPlayer.NativeAcceptanceSink' -or
        $Ready.target_class -cne 'project-owned-non-game-receive-only' -or [bool]$Ready.game_target -or
        $Ready.process -cne 'native_acceptance_sink.ps1' -or
        -not ([string]$WindowObservation.window_class).StartsWith('WindowsForms10.Window.', [StringComparison]::Ordinal)) {
        $failures.Add('receiver_window_class_or_artifact_mismatch')
    }
    if ([long]$WindowObservation.foreground_hwnd -ne $hwnd -or [long]$WindowObservation.foreground_hwnd -eq 0) {
        $failures.Add('receiver_not_foreground')
    }
    if ([string]$WindowObservation.layout -cne '04090409') { $failures.Add('receiver_hkl_not_eng_us') }
    [ordered]@{
        phase = $Phase; receiver = $Receiver; run_id = [string]$Ready.run_id
        expected_hwnd = $hwnd; expected_pid = [int]$ProcessObservation.pid
        foreground_hwnd = [long]$WindowObservation.foreground_hwnd; owner_pid = [int]$WindowObservation.owner_pid
        thread_id = [int]$WindowObservation.thread_id; window_class = [string]$WindowObservation.window_class
        hkl = [string]$WindowObservation.layout; expected_hkl = '04090409'
        ime_state = $ImeState; process_exited = [bool]$ProcessObservation.process_exited
        session_id = [int]$ProcessObservation.session_id
        process_start_filetime = $actualStartFiletime; expected_process_start_filetime = $ExpectedProcessStartFiletime
        ready_process_start_field = $readyStartField; ready_process_start_field_present = $readyStartPresent
        ready_process_start_filetime = $readyStartText
        process_image_path = $actualImagePath
        receiver_sha256 = $ExpectedReceiverSha256; failures = $failures.ToArray()
    }
}

function Write-Wp4bReceiverAdmissionRejectionEvidence {
    param(
        [Parameter(Mandatory)] [string]$Path,
        [Parameter(Mandatory)] [ValidateSet('WinForms', 'Minimal')] [string]$Receiver,
        [Parameter(Mandatory)] [object]$Ready,
        [Parameter(Mandatory)] [object]$Sample,
        [Parameter(Mandatory)] [string]$ExpectedImagePath,
        [Parameter(Mandatory)] [string]$ExpectedProcessStartFiletime,
        [Parameter(Mandatory)] [int]$ExpectedSessionId,
        [Parameter(Mandatory)] [string]$ExpectedReceiverSha256,
        [Parameter(Mandatory)] [string]$ImeState
    )
    if (Test-Path -LiteralPath $Path) { throw 'WP4B receiver admission rejection evidence path already exists' }
    $evidence = [ordered]@{
        schema = 1
        contract = 'wp4b-structured-receiver-admission-v1'
        receiver = $Receiver
        run_id = [string]$Ready.run_id
        ime_state = $ImeState
        status = 'REJECTED'
        rejection_phase = 'operator_wait'
        identity_expectations = [ordered]@{
            ready_pid = [int]$Ready.pid; ready_hwnd = [string]$Ready.hwnd
            expected_process_start_filetime = $ExpectedProcessStartFiletime
            expected_image_path = [IO.Path]::GetFullPath($ExpectedImagePath)
            expected_session_id = $ExpectedSessionId; expected_receiver_sha256 = $ExpectedReceiverSha256
        }
        operator_wait = $Sample
        before_sender_launch = $null
    }
    $json = $evidence | ConvertTo-Json -Depth 20
    [System.IO.File]::WriteAllText([IO.Path]::GetFullPath($Path), $json + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
    $evidence
}

function Get-Wp4bReceiverAdmission {
    param(
        [Parameter(Mandatory)] [Diagnostics.Process]$Process,
        [Parameter(Mandatory)] [object]$Ready,
        [Parameter(Mandatory)] [ValidateSet('WinForms', 'Minimal')] [string]$Receiver,
        [Parameter(Mandatory)] [string]$Phase,
        [Parameter(Mandatory)] [string]$ExpectedImagePath,
        [Parameter(Mandatory)] [string]$ExpectedProcessStartFiletime,
        [Parameter(Mandatory)] [int]$ExpectedSessionId,
        [Parameter(Mandatory)] [string]$ExpectedReceiverSha256,
        [Parameter(Mandatory)] [string]$ImeState
    )
    $Process.Refresh()
    $exited = $Process.HasExited
    $hwnd = [long]$Ready.hwnd
    $observation = [NativeAcceptanceForegroundPermission]::ObserveWp1Window([IntPtr]$hwnd, [uint32]$Process.Id)
    $processObservation = [pscustomobject]@{
        pid = [int]$Process.Id
        process_exited = [bool]$exited
        session_id = if (-not $exited) { [int]$Process.SessionId } else { -1 }
        process_start_filetime = if (-not $exited) { $Process.StartTime.ToUniversalTime().ToFileTimeUtc().ToString() } else { '' }
        process_image_path = if (-not $exited) { [IO.Path]::GetFullPath($Process.Path) } else { '' }
    }
    $windowObservation = [pscustomobject]@{
        foreground_hwnd = [long]$observation.ForegroundHwnd
        owner_pid = [int]$observation.OwnerPid
        thread_id = [int]$observation.ThreadId
        window_class = [string]$observation.WindowClass
        layout = [string]$observation.Layout
    }
    Get-Wp4bReceiverAdmissionClassification -ProcessObservation $processObservation `
        -WindowObservation $windowObservation -Ready $Ready -Receiver $Receiver -Phase $Phase `
        -ExpectedImagePath $ExpectedImagePath -ExpectedProcessStartFiletime $ExpectedProcessStartFiletime `
        -ExpectedSessionId $ExpectedSessionId -ExpectedReceiverSha256 $ExpectedReceiverSha256 -ImeState $ImeState
}

function Wait-Wp4bReceiverAdmission {
    param(
        [Parameter(Mandatory)] [Diagnostics.Process]$Process,
        [Parameter(Mandatory)] [object]$Ready,
        [Parameter(Mandatory)] [ValidateSet('WinForms', 'Minimal')] [string]$Receiver,
        [Parameter(Mandatory)] [string]$ExpectedImagePath,
        [Parameter(Mandatory)] [string]$ExpectedProcessStartFiletime,
        [Parameter(Mandatory)] [int]$ExpectedSessionId,
        [Parameter(Mandatory)] [string]$ExpectedReceiverSha256,
        [Parameter(Mandatory)] [string]$ImeState,
        [Parameter(Mandatory)] [string]$EvidencePath
    )
    Write-Host ('Focus only this run project-owned ' + $Receiver + ' ReceiveOnly window with ENG-US and independently confirmed non-composition. Leave it focused and do not type.')
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $lastText = $null
    do {
        $sample = Get-Wp4bReceiverAdmission -Process $Process -Ready $Ready -Receiver $Receiver `
            -Phase 'operator_wait' -ExpectedImagePath $ExpectedImagePath `
            -ExpectedProcessStartFiletime $ExpectedProcessStartFiletime -ExpectedSessionId $ExpectedSessionId `
            -ExpectedReceiverSha256 $ExpectedReceiverSha256 -ImeState $ImeState
        $text = $sample.failures -join ', '
        if ($text -and $text -cne $lastText) { Write-Host ('WP4B receiver admission waits: ' + $text + ' foreground=' + $sample.foreground_hwnd + ' hkl=' + $sample.hkl) }
        $lastText = $text
        if (-not $sample.failures.Count -or $sample.failures -contains 'receiver_exited_or_session_mismatch' -or
            $sample.failures -contains 'receiver_window_owner_mismatch' -or $sample.failures -contains 'receiver_window_class_mismatch' -or
            $sample.failures -contains 'receiver_process_incarnation_or_image_mismatch' -or
            $sample.failures -contains 'receiver_ready_process_start_field_missing_or_invalid' -or
            $sample.failures -contains 'receiver_ready_process_start_filetime_mismatch' -or
            $sample.failures -contains 'receiver_ready_process_start_alias_field_present' -or
            $sample.failures -contains 'receiver_window_class_or_artifact_mismatch' -or
            $sample.failures -contains 'operator_ime_state_not_non_composition' -or
            $clock.ElapsedMilliseconds -ge 12000) { break }
        Start-Sleep -Milliseconds 100
    } while ($true)
    if ($sample.failures.Count) {
        Write-Wp4bReceiverAdmissionRejectionEvidence -Path $EvidencePath -Receiver $Receiver -Ready $Ready `
            -Sample $sample -ExpectedImagePath $ExpectedImagePath `
            -ExpectedProcessStartFiletime $ExpectedProcessStartFiletime -ExpectedSessionId $ExpectedSessionId `
            -ExpectedReceiverSha256 $ExpectedReceiverSha256 -ImeState $ImeState | Out-Null
        throw ('WP4B receiver admission failed: ' + ($sample.failures -join ', '))
    }
    $sample
}

function Invoke-Wp4bMinimalTimingCase {
    param([Parameter(Mandatory)] [object]$Context)
    if ([string]$Context.row.receiver -cne 'lean-receive-only-v1' -or
        [string]$Context.row.row_kind -cne 'timing-characterization' -or
        $Context.row.width -notin @(1, 5, 15)) {
        throw 'WP4B minimal receiver adapter accepts only an exact approved timing-characterization row'
    }
    $runDirectory = [string]$Context.row_directory
    $captureDirectory = Join-Path $runDirectory 'minimal'
    if (Test-Path -LiteralPath $captureDirectory) { throw 'WP4B minimal capture directory is already present' }
    [void][IO.Directory]::CreateDirectory($captureDirectory)
    [void](Assert-Wp4bExternalPath -Path $captureDirectory -RepositoryRoot $root -Label 'WP4B minimal capture directory')
    $readyPath = Join-Path $captureDirectory 'ready.json'
    $capturePath = Join-Path $captureDirectory 'capture.json'
    $admissionPath = Join-Path $runDirectory 'receiver-admission.json'
    $receiver = $null
    $receiverSha = [string]$Context.bindings.minimal_receiver_sha256
    $count = 300 * [int]$Context.row.width
    $remoteProof = $Context.attempt.remote_proof
    $resultCode = 2
    try {
        Assert-Wp4bLocalBindings -Context $Context | Out-Null
        $start = [Diagnostics.ProcessStartInfo]::new([string]$Context.minimal_receiver_path)
        $start.UseShellExecute = $false
        $start.CreateNoWindow = $true
        $start.WorkingDirectory = $runDirectory
        foreach ($argument in @($captureDirectory, [string]$runId, [string]$Context.bindings.sender_sha256, $receiverSha, [string]$count)) {
            $start.ArgumentList.Add([string]$argument)
        }
        $receiver = [Diagnostics.Process]::Start($start)
        if (-not $receiver) { throw 'WP4B minimal ReceiveOnly receiver failed to start' }
        $ready = Wait-Wp4bReadyRecord -Path $readyPath -Process $receiver
        $receiver.Refresh()
        $startFiletime = $receiver.StartTime.ToUniversalTime().ToFileTimeUtc().ToString()
        if ($receiver.HasExited -or $receiver.Id -ne [int]$ready.pid -or
            $receiver.SessionId -ne [int]$Context.machine_context.session_id -or
            [IO.Path]::GetFullPath($receiver.Path) -ine [IO.Path]::GetFullPath($Context.minimal_receiver_path) -or
            (Get-Wp4bSha256 $receiver.Path) -cne $receiverSha -or
            $ready.schema -ne 1 -or $ready.kind -cne 'lean-receive-only-v1' -or
            $ready.run_id -cne $runId -or $ready.pid -ne $receiver.Id -or
            $ready.process_start_filetime -cne $startFiletime -or
            $ready.sender_sha256 -cne [string]$Context.bindings.sender_sha256 -or
            $ready.receiver_sha256 -cne $receiverSha -or $ready.expected_count -ne $count -or
            $ready.qpc_frequency -cne [string]$Context.machine_context.qpc_frequency_hz -or
            $ready.hwnd -le 0) {
            throw 'WP4B minimal receiver ready record/live executable identity mismatch'
        }
    $receiverIdentity = [ordered]@{
            kind = [string]$ready.kind; schema = [int]$ready.schema; run_id = [string]$ready.run_id
            receiver = 'Minimal'
            pid = [int]$receiver.Id; hwnd = [long]$ready.hwnd; process_start_filetime = $startFiletime
            receiver_sha256 = $receiverSha; sender_sha256 = [string]$Context.bindings.sender_sha256
            expected_count = $count; qpc_frequency = [string]$ready.qpc_frequency
            process_image_path = [IO.Path]::GetFullPath($receiver.Path)
            session_id = [int]$receiver.SessionId
            window_class = 'Sky Auto Player Minimal ReceiveOnly V1'
        }
        $receiverIdentity | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $runDirectory 'minimal-live-identity.json') -Encoding UTF8
        $operatorWait = Wait-Wp4bReceiverAdmission -Process $receiver -Ready $ready -Receiver 'Minimal' `
            -ExpectedImagePath $Context.minimal_receiver_path -ExpectedProcessStartFiletime $startFiletime `
            -ExpectedSessionId ([int]$Context.machine_context.session_id) -ExpectedReceiverSha256 $receiverSha `
            -ImeState $ConfirmedImeState -EvidencePath $admissionPath

        $reportPath = Join-Path $runDirectory 'rt-native-acceptance.jsonl'
        $senderArgs = @(
            'run', '--allow-real-input', '--run-id', [string]$runId,
            '--sink-ready', $readyPath, '--sink-events', $capturePath,
            '--target-hwnd', ([long]$ready.hwnd).ToString([Globalization.CultureInfo]::InvariantCulture),
            '--scenario', 'chord-width-pilot-v1', '--pilot-chord-width', [string]$Context.row.width,
            '--timing-observer-for-qualification', '--timing-margin-us', '500', '--game-fps', '60',
            '--sample-seconds', '15', '--evidence', $reportPath,
            '--minimal-receiver-image', [string]$Context.minimal_receiver_path,
            '--operator-foreground-only'
        )
        $env:SKY_WP4B_TARGET_HWND = ([long]$ready.hwnd).ToString([Globalization.CultureInfo]::InvariantCulture)
        Assert-Wp4bLocalBindings -Context $Context | Out-Null
        $finalAdmission = Get-Wp4bReceiverAdmission -Process $receiver -Ready $ready -Receiver 'Minimal' `
            -Phase 'before_sender_launch' -ExpectedImagePath $Context.minimal_receiver_path `
            -ExpectedProcessStartFiletime $startFiletime -ExpectedSessionId ([int]$Context.machine_context.session_id) `
            -ExpectedReceiverSha256 $receiverSha -ImeState $ConfirmedImeState
        $admission = New-Wp4bReceiverAdmissionReceipt -Receiver 'Minimal' -RunId ([string]$runId) `
            -Identity $receiverIdentity -OperatorWait $operatorWait -BeforeSenderLaunch $finalAdmission `
            -ImeState $ConfirmedImeState
        $admission | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath $admissionPath -Encoding UTF8
        if ($finalAdmission.failures.Count) { throw ('WP4B final minimal receiver admission failed: ' + ($finalAdmission.failures -join ', ')) }
        # No artifact reads, foreground requests or other work between the final
        # complete admission receipt and launching the sender.
        & $Context.sender_path @senderArgs *> (Join-Path $runDirectory 'harness-output.log')
        $senderExit = [int]$LASTEXITCODE
        Assert-Wp4bLocalBindings -Context $Context | Out-Null
        if (-not $receiver.WaitForExit(5000)) { throw 'WP4B minimal receiver did not complete its settle/capture/exit handshake within five seconds after sender join' }
        $receiver.Refresh()
        if ($receiver.ExitCode -ne 0) { throw ('WP4B minimal receiver exited nonzero: ' + $receiver.ExitCode) }
        if ($senderExit -ne 0) { throw ('WP4B native sender exited nonzero: ' + $senderExit) }
        Assert-Wp4bLocalBindings -Context $Context | Out-Null
        if (-not (Test-Path -LiteralPath $capturePath -PathType Leaf)) { throw 'WP4B minimal receiver did not write capture.json' }
        $capture = Get-Content -LiteralPath $capturePath -Raw | ConvertFrom-Json
        $live = [ordered]@{
            pid = $receiver.Id; hwnd = [string]$ready.hwnd; process_start_filetime = $startFiletime
            receiver_sha256 = $receiverSha; exit_code = [int]$receiver.ExitCode
        }
        $invocation = [ordered]@{
            run_id = [string]$runId
            plan_sha256 = [string]$Context.bindings.plan_sha256
            manifest_sha256 = [string]$Context.bindings.manifest_sha256
            qualification_profile = 'PlaybackCoreLifecycleV4'
            source_revision = [string]$Context.plan.source.revision; source_tree_sha = [string]$Context.plan.source.tree
            source_tree_clean = $true; harness_source_revision = [string]$Context.plan.source.revision
            harness_source_tree_sha = [string]$Context.plan.source.tree; harness_source_role = 'Candidate'
            harness_binary_sha256 = [string]$Context.bindings.sender_sha256
            workload = 'chord-width-pilot-v1'; workload_version = 'chord-width-pilot-v1'; scenario = 'chord-width-pilot-v1'
            cpu_contention = $false; timing_margin_us = 500; sample_seconds = 15; game_fps = 60; configured_H_us = 17167
            owner_approved_receive_only_run = $true; report_window_match = $true; status = 'PASS'; exit_code = 0
            receiveonly_observer_mode = 'lean-receive-only-v1'; receiveonly_observer_version = 'lean-receive-only-v1'
            hkl = [string]$finalAdmission.hkl; ime_state = 'non-composition'; minimal_live = $live
            event_log_id = $null; target_identity = $null
        }
        $invocation = New-Wp4bInvocationRecord -Base $invocation -Context $Context `
            -ReceiverSha256 $receiverSha -Hkl ([string]$finalAdmission.hkl) -ImeState $ConfirmedImeState
        $invocation | ConvertTo-Json -Depth 16 | Set-Content -LiteralPath (Join-Path $runDirectory 'invocation.json') -Encoding UTF8
        Assert-Wp4bLocalBindings -Context $Context | Out-Null
        & node (Join-Path $root 'scripts/report_lean_playback_wp4b.mjs') case `
            $Wp4bPlanPath $Wp4bExpectedPlanSha256 $HarnessManifestPath $Wp4bExpectedManifestSha256 `
            $OutputRoot ([string]$Context.row.row_id)
        if ($LASTEXITCODE -ne 0) { throw ('WP4B minimal timing analyzer rejected row ' + $Context.row.row_id) }
        $resultCode = 0
    } catch {
        [ordered]@{ status = 'FAIL'; reason = $_.Exception.Message; row_id = [string]$Context.row.row_id
            run_id = [string]$runId; remote_proof = $remoteProof } |
            ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $runDirectory 'failure.json') -Encoding UTF8
        throw
    } finally {
        if ($receiver) {
            $receiver.Refresh()
            if (-not $receiver.HasExited) {
                [void]$receiver.CloseMainWindow()
                if (-not $receiver.WaitForExit(5000)) { $receiver.Kill(); [void]$receiver.WaitForExit(5000) }
            }
            $receiver.Dispose()
        }
    }
    $resultCode
}
