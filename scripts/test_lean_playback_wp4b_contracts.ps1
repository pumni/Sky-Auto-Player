param(
    [Parameter(Mandatory)] [string]$PlanPath,
    [Parameter(Mandatory)] [string]$ManifestPath
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$planFull = [System.IO.Path]::GetFullPath($PlanPath)
$manifestFull = [System.IO.Path]::GetFullPath($ManifestPath)
$plan = Get-Content -LiteralPath $planFull -Raw | ConvertFrom-Json
$manifest = Get-Content -LiteralPath $manifestFull -Raw | ConvertFrom-Json
$sender = [System.IO.Path]::GetFullPath([string]$manifest.binary_path)
$temporaryRoot = Join-Path ([System.IO.Path]::GetTempPath()) ('sky-wp4b-contract-' + [guid]::NewGuid().ToString('N'))
$expectedTemporaryParent = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath()).TrimEnd('\') + '\'
if (-not [System.IO.Path]::GetFullPath($temporaryRoot).StartsWith($expectedTemporaryParent, [System.StringComparison]::OrdinalIgnoreCase) -or
    [System.IO.Path]::GetFileName($temporaryRoot) -notmatch '^sky-wp4b-contract-[0-9a-f]{32}$' -or
    (Test-Path -LiteralPath $temporaryRoot)) {
    throw 'WP4B test temporary root is not the unique expected direct child of the system temp directory'
}
$previousResumeFixture = $env:SKY_WP4B_RESUME_FIXTURE_PATH
Import-Module (Join-Path $root 'scripts\dispatch_qualification_profiles.psm1') -Force
Import-Module (Join-Path $root 'scripts\lib\lean_native_playback_wp4b.psm1') -Force
. (Join-Path $root 'scripts\lean_playback_wp4b.ps1')

function Assert-Test([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

function Get-TestHash([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-InvalidTestHash([string]$Value) {
    if ($Value -notmatch '^[0-9a-f]{64}$') { throw 'WP4B negative-test hash input is invalid' }
    $replacement = if ($Value[0] -ceq '0') { '1' } else { '0' }
    $replacement + $Value.Substring(1)
}

if ($plan.execution_contract -cne 'lean-native-playback-wp4b-execution-v1' -or
    $plan.status -cne 'PREPARED_NOT_AUTHORIZED' -or $plan.physical_execution -cne 'NOT_AUTHORIZED' -or
    $plan.preflights.passed_rows -ne 32 -or $plan.preflights.results.Count -ne 32 -or
    (Test-Path -LiteralPath $plan.execution_root)) {
    throw 'WP4B nonphysical plan or still-absent execution root is invalid'
}
for ($index = 0; $index -lt 32; $index++) {
    $row = $plan.scheduled_rows[$index]
    $preflight = $plan.preflights.results[$index]
    Assert-Test ($preflight.row_id -ceq $row.row_id -and $preflight.status -ceq 'CASE_PREFLIGHT_ONLY PASS' -and
        -not [bool]$preflight.output_created -and -not [bool]$preflight.receiver_started -and -not [bool]$preflight.harness_started -and
        (Get-FileHash -LiteralPath $preflight.case_output_log -Algorithm SHA256).Hash.ToLowerInvariant() -ceq $preflight.case_output_log_sha256) `
        ('WP4B all-row nonphysical preflight binding failed: ' + $row.row_id)
}
Assert-Test ($manifest.cargo_features -join ',' -ceq 'real-input-acceptance,playback-core-lifecycle-v4-entry') `
    'V4 native execution feature gate is absent from the exact built manifest'

[void][System.IO.Directory]::CreateDirectory($temporaryRoot)
$syntheticRoot = Join-Path $temporaryRoot 'synthetic-wp4b'
$syntheticExecutionRoot = Join-Path $syntheticRoot 'execution'
[void][System.IO.Directory]::CreateDirectory($syntheticRoot)
$syntheticManifestPath = Join-Path $syntheticRoot 'manifest.json'
$syntheticPlanPath = Join-Path $syntheticRoot 'plan.json'
$syntheticPlanShaPath = Join-Path $syntheticRoot 'plan.sha256'
$producerFixturePath = Join-Path $syntheticRoot 'producer-fixtures.json'
Copy-Item -LiteralPath $manifestFull -Destination $syntheticManifestPath
$syntheticManifest = Get-Content -LiteralPath $syntheticManifestPath -Raw | ConvertFrom-Json
$syntheticManifestHash = Get-TestHash $syntheticManifestPath
$syntheticPlan = $plan | ConvertTo-Json -Depth 40 | ConvertFrom-Json
$syntheticPlan.execution_root = [System.IO.Path]::GetFullPath($syntheticExecutionRoot)
$syntheticPlan.build.manifest_path = [System.IO.Path]::GetFullPath($syntheticManifestPath)
$syntheticPlan.build.manifest_sha256 = $syntheticManifestHash
$syntheticPlan | Add-Member -MemberType NoteProperty -Name synthetic_test_only -Value $true -Force
$syntheticPlanJson = $syntheticPlan | ConvertTo-Json -Depth 40
[System.IO.File]::WriteAllText($syntheticPlanPath, $syntheticPlanJson + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
$syntheticPlanHash = Get-TestHash $syntheticPlanPath
[System.IO.File]::WriteAllText($syntheticPlanShaPath, $syntheticPlanHash + '  plan.json' + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))

function Copy-AdmissionFixtureObject([object]$Value) {
    $copy = [ordered]@{}
    if ($Value -is [System.Collections.IDictionary]) {
        foreach ($key in $Value.Keys) { $copy[[string]$key] = $Value[$key] }
    } else {
        foreach ($property in $Value.PSObject.Properties) { $copy[[string]$property.Name] = $property.Value }
    }
    $copy
}

$schemaFixtureRoot = Join-Path $temporaryRoot 'receiver-admission-schemas'
[void][System.IO.Directory]::CreateDirectory($schemaFixtureRoot)
$winformsFixtureRoot = Join-Path $schemaFixtureRoot 'winforms-producer-selftest'
$winformsSinkPath = Join-Path $root 'scripts\native_acceptance_sink.ps1'
$testPwsh = (Get-Command pwsh.exe -ErrorAction Stop).Source
$winformsSerializerOutput = @(& $testPwsh -NoProfile -File $winformsSinkPath -SelfTest -SelfTestFixtureRoot $winformsFixtureRoot 2>&1)
$winformsSerializerExit = $LASTEXITCODE
Assert-Test ($winformsSerializerExit -eq 0 -and (Test-Path -LiteralPath (Join-Path $winformsFixtureRoot 'ready.json') -PathType Leaf)) `
    ('WinForms production serializer self-test did not emit its authentic ready record: ' + ($winformsSerializerOutput -join [Environment]::NewLine))
$winformsReady = Get-Content -LiteralPath (Join-Path $winformsFixtureRoot 'ready.json') -Raw | ConvertFrom-Json

$minimalSourcePath = Join-Path $root 'crates\sky_dispatch_win32\examples\lean_receive_only.rs'
$minimalSource = Get-Content -LiteralPath $minimalSourcePath -Raw
$minimalTemplateMatch = [regex]::Match($minimalSource, 'r#"(?<template>"schema":1,"kind":"lean-receive-only-v1".*?"expected_count":\{expected_count\})"#')
Assert-Test ($minimalTemplateMatch.Success) 'Minimal ready-record schema no longer matches the production Rust serializer template'
$minimalTemplate = $minimalTemplateMatch.Groups['template'].Value
$minimalTemplate = $minimalTemplate.Replace('{run_id}', ('b' * 32))
$minimalTemplate = $minimalTemplate.Replace('{pid}', '62001')
$minimalTemplate = $minimalTemplate.Replace('{}', '8429112')
$minimalTemplate = $minimalTemplate.Replace('{start}', '133900000000000001')
$minimalTemplate = $minimalTemplate.Replace('{frequency}', [string]$plan.machine_context.qpc_frequency_hz)
$minimalTemplate = $minimalTemplate.Replace('{ready_ticks}', '900000000')
$minimalTemplate = $minimalTemplate.Replace('{sender_sha}', [string]$manifest.binary_sha256)
$minimalTemplate = $minimalTemplate.Replace('{receiver_sha}', [string]$manifest.minimal_receiver_sha256)
$minimalTemplate = $minimalTemplate.Replace('{expected_count}', '1500')
$minimalReady = ('{' + $minimalTemplate + '}') | ConvertFrom-Json

foreach ($receiver in @('WinForms', 'Minimal')) {
    $ready = if ($receiver -eq 'WinForms') { $winformsReady } else { $minimalReady }
    $startField = if ($receiver -eq 'WinForms') { 'process_start_time_filetime' } else { 'process_start_filetime' }
    $otherStartField = if ($receiver -eq 'WinForms') { 'process_start_filetime' } else { 'process_start_time_filetime' }
    $startFiletime = if ($receiver -eq 'WinForms') { [string]$ready.process_start_time_filetime } else { [string]$ready.process_start_filetime }
    $imagePath = if ($receiver -eq 'WinForms') { [string]$plan.build.artifacts.winforms_host_executable_path } else { [string]$manifest.minimal_receiver_path }
    $receiverSha = if ($receiver -eq 'WinForms') { [string]$plan.build.artifacts.winforms_sink_script_sha256 } else { [string]$manifest.minimal_receiver_sha256 }
    $windowClass = if ($receiver -eq 'WinForms') { 'WindowsForms10.Window.8.app.0.18c' } else { 'Sky Auto Player Minimal ReceiveOnly V1' }
    $readyFields = @($ready.PSObject.Properties | ForEach-Object { [string]$_.Name })
    Assert-Test ($readyFields -contains $startField -and $readyFields -notcontains $otherStartField) `
        ($receiver + ' authentic ready schema did not contain only its required FILETIME field')
    $processObservation = [pscustomobject]@{
        pid = [int]$ready.pid; process_exited = $false; session_id = [int]$plan.machine_context.session_id
        process_start_filetime = $startFiletime; process_image_path = $imagePath
    }
    $windowObservation = [pscustomobject]@{
        foreground_hwnd = [long]$ready.hwnd; owner_pid = [int]$ready.pid; thread_id = 710
        window_class = $windowClass; layout = '04090409'
    }
    foreach ($phase in @('operator_wait', 'before_sender_launch')) {
        $classified = Get-Wp4bReceiverAdmissionClassification -ProcessObservation $processObservation `
            -WindowObservation $windowObservation -Ready $ready -Receiver $receiver -Phase $phase `
            -ExpectedImagePath $imagePath -ExpectedProcessStartFiletime $startFiletime `
            -ExpectedSessionId ([int]$plan.machine_context.session_id) -ExpectedReceiverSha256 $receiverSha `
            -ImeState 'non-composition'
        Assert-Test ($classified.failures.Count -eq 0 -and $classified.ready_process_start_field -ceq $startField -and
            $classified.ready_process_start_field_present -and $classified.ready_process_start_filetime -ceq $startFiletime) `
            ($receiver + ' authentic ready record failed production admission classification in ' + $phase)

        $wrongSchemaReady = Copy-AdmissionFixtureObject $ready
        $wrongSchemaReady.Remove($startField)
        $wrongSchemaReady[$otherStartField] = $startFiletime
        $wrongSchema = Get-Wp4bReceiverAdmissionClassification -ProcessObservation $processObservation `
            -WindowObservation $windowObservation -Ready $wrongSchemaReady -Receiver $receiver -Phase $phase `
            -ExpectedImagePath $imagePath -ExpectedProcessStartFiletime $startFiletime `
            -ExpectedSessionId ([int]$plan.machine_context.session_id) -ExpectedReceiverSha256 $receiverSha `
            -ImeState 'non-composition'
        Assert-Test ($wrongSchema.failures -contains 'receiver_ready_process_start_field_missing_or_invalid' -and
            $wrongSchema.failures -contains 'receiver_ready_process_start_alias_field_present') `
            ($receiver + ' admission accepted the other receiver FILETIME key in ' + $phase)

        $wrongStartReady = Copy-AdmissionFixtureObject $ready
        $wrongStartReady[$startField] = $startFiletime + '1'
        $wrongStart = Get-Wp4bReceiverAdmissionClassification -ProcessObservation $processObservation `
            -WindowObservation $windowObservation -Ready $wrongStartReady -Receiver $receiver -Phase $phase `
            -ExpectedImagePath $imagePath -ExpectedProcessStartFiletime $startFiletime `
            -ExpectedSessionId ([int]$plan.machine_context.session_id) -ExpectedReceiverSha256 $receiverSha `
            -ImeState 'non-composition'
        Assert-Test ($wrongStart.failures -contains 'receiver_ready_process_start_filetime_mismatch') `
            ($receiver + ' admission accepted a mismatched ready FILETIME in ' + $phase)
    }

    $wrongOwnerWindow = Copy-AdmissionFixtureObject $windowObservation
    $wrongOwnerWindow.owner_pid++
    $ownerFailure = Get-Wp4bReceiverAdmissionClassification -ProcessObservation $processObservation `
        -WindowObservation ([pscustomobject]$wrongOwnerWindow) -Ready $ready -Receiver $receiver -Phase 'operator_wait' `
        -ExpectedImagePath $imagePath -ExpectedProcessStartFiletime $startFiletime `
        -ExpectedSessionId ([int]$plan.machine_context.session_id) -ExpectedReceiverSha256 $receiverSha -ImeState 'non-composition'
    Assert-Test ($ownerFailure.failures -contains 'receiver_window_owner_mismatch') ($receiver + ' owner mismatch was admitted')
    $wrongHklWindow = Copy-AdmissionFixtureObject $windowObservation
    $wrongHklWindow.layout = '0409040c'
    $hklFailure = Get-Wp4bReceiverAdmissionClassification -ProcessObservation $processObservation `
        -WindowObservation ([pscustomobject]$wrongHklWindow) -Ready $ready -Receiver $receiver -Phase 'operator_wait' `
        -ExpectedImagePath $imagePath -ExpectedProcessStartFiletime $startFiletime `
        -ExpectedSessionId ([int]$plan.machine_context.session_id) -ExpectedReceiverSha256 $receiverSha -ImeState 'non-composition'
    Assert-Test ($hklFailure.failures -contains 'receiver_hkl_not_eng_us') ($receiver + ' non-ENG-US HKL was admitted')

    $rejectionPath = Join-Path $schemaFixtureRoot ($receiver + '-operator-wait-rejection.json')
    Write-Wp4bReceiverAdmissionRejectionEvidence -Path $rejectionPath -Receiver $receiver -Ready $ready `
        -Sample $ownerFailure -ExpectedImagePath $imagePath -ExpectedProcessStartFiletime $startFiletime `
        -ExpectedSessionId ([int]$plan.machine_context.session_id) -ExpectedReceiverSha256 $receiverSha `
        -ImeState 'non-composition' | Out-Null
    $rejection = Get-Content -LiteralPath $rejectionPath -Raw | ConvertFrom-Json
    Assert-Test ($rejection.status -ceq 'REJECTED' -and $rejection.rejection_phase -ceq 'operator_wait' -and
        $rejection.operator_wait.phase -ceq 'operator_wait' -and
        $rejection.operator_wait.failures -contains 'receiver_window_owner_mismatch' -and
        $rejection.identity_expectations.expected_process_start_filetime -ceq $startFiletime) `
        ($receiver + ' operator-wait failure evidence did not preserve the structured admission sample')
}

$producerFixtures = [System.Collections.Generic.List[object]]::new()
$syntheticBaseStart = [long]133900000000000001
$syntheticRemoteProof = [pscustomobject][ordered]@{
    contract = 'playback-core-lifecycle-v4-remote-tip-proof-v1'
    status = 'VERIFIED'; branch = 'refactor/lean-native-playback-core'
    expected_tip = [string]$syntheticPlan.source.revision; observed_tip = [string]$syntheticPlan.source.revision
    timeout_ms = 30000; started_utc = '2026-11-30T00:00:00.000Z'
    remote_query_started_utc = '2026-11-30T00:00:00.010Z'
    remote_query_completed_utc = '2026-11-30T00:00:00.020Z'
    completed_utc = '2026-11-30T00:00:00.030Z'
    failure = $null
}
for ($index = 0; $index -lt 32; $index++) {
    $row = $syntheticPlan.scheduled_rows[$index]
    $runId = [guid]::NewGuid().ToString('N')
    $syntheticPid = 50000 + $index
    $hwnd = 900000 + $index
    $startFiletime = ($syntheticBaseStart + $index).ToString()
    $isWinForms = [string]$row.receiver -ceq 'WinForms'
    $receiver = if ($isWinForms) { 'WinForms' } else { 'Minimal' }
    $readyStartField = if ($isWinForms) { 'process_start_time_filetime' } else { 'process_start_filetime' }
    $receiverSha = if ($isWinForms) { [string]$syntheticPlan.build.artifacts.winforms_sink_script_sha256 } else { [string]$syntheticManifest.minimal_receiver_sha256 }
    $imagePath = if ($isWinForms) { [string]$syntheticPlan.build.artifacts.winforms_host_executable_path } else { [string]$syntheticManifest.minimal_receiver_path }
    $windowClass = if ($isWinForms) { 'WindowsForms10.Window.8.app.0.18c' } else { 'Sky Auto Player Minimal ReceiveOnly V1' }
    $eventLogId = 'wp4b-test-' + $runId
    $expectedCount = if ($row.row_kind -eq 'timing-characterization') { 300 * [int]$row.width } elseif ($row.scenario -eq 'owner-process-termination' -or $row.scenario -eq 'preflight-user-held') { 0 } elseif ($row.scenario -eq 'focus-return-no-resume') { 2 } elseif ($row.scenario -eq 'focus-loss-background-resume') { 4 } elseif ($row.scenario -eq 'ambiguous-packet') { 5 } else { 2 }
    $identity = if ($isWinForms) {
        [ordered]@{
            receiver = 'WinForms'; run_id = $runId; role = 'ReceiveOnly'
            sink_kind = 'SkyAutoPlayer.NativeAcceptanceSink'; target_class = 'project-owned-non-game-receive-only'
            game_target = $false; event_log_id = $eventLogId; pid = $syntheticPid; hwnd = [string]$hwnd
            process_start_filetime = $startFiletime; process_image_path = $imagePath
            session_id = [int]$syntheticPlan.machine_context.session_id
            receiver_sha256 = $receiverSha; window_class = $windowClass
        }
    } else {
        [ordered]@{
            receiver = 'Minimal'; kind = 'lean-receive-only-v1'; schema = 1; run_id = $runId
            pid = $syntheticPid; hwnd = [string]$hwnd; process_start_filetime = $startFiletime
            receiver_sha256 = $receiverSha; sender_sha256 = [string]$syntheticManifest.binary_sha256
            expected_count = $expectedCount; qpc_frequency = [string]$syntheticPlan.machine_context.qpc_frequency_hz
            process_image_path = $imagePath; session_id = [int]$syntheticPlan.machine_context.session_id
            window_class = $windowClass
        }
    }
    $makePhase = {
        param([string]$PhaseName)
        [ordered]@{
            phase = $PhaseName; receiver = $receiver; run_id = $runId
            expected_hwnd = $hwnd; expected_pid = $syntheticPid; foreground_hwnd = $hwnd; owner_pid = $syntheticPid
            thread_id = 700 + $index; window_class = $windowClass
            hkl = '04090409'; expected_hkl = '04090409'; ime_state = 'non-composition'
            process_exited = $false; session_id = [int]$syntheticPlan.machine_context.session_id
            process_start_filetime = $startFiletime; expected_process_start_filetime = $startFiletime
            ready_process_start_field = $readyStartField; ready_process_start_field_present = $true
            ready_process_start_filetime = $startFiletime; process_image_path = $imagePath
            receiver_sha256 = $receiverSha; failures = @()
        }
    }
    $admission = New-Wp4bReceiverAdmissionReceipt -Receiver $receiver -RunId $runId -Identity $identity `
        -OperatorWait (& $makePhase 'operator_wait') -BeforeSenderLaunch (& $makePhase 'before_sender_launch') `
        -ImeState 'non-composition'
    $admission['synthetic_test_only'] = $true
    $attempt = New-Wp4bAttemptRecord -Row $row -RowIndex $index -RunId $runId `
        -PlanSha256 $syntheticPlanHash -ManifestSha256 $syntheticManifestHash `
        -SourceRevision ([string]$syntheticPlan.source.revision) -SourceTree ([string]$syntheticPlan.source.tree) `
        -RemoteProof $syntheticRemoteProof -CampaignToken ('synthetic-token-' + $runId) `
        -CaseProcessId (60000 + $index) -CaseProcessStartFiletime $startFiletime `
        -ObserverStartedUtc '2026-11-30T00:00:00.040Z'
    $attempt['synthetic_test_only'] = $true
    $targetIdentity = if ($isWinForms) {
        [ordered]@{ role = 'ReceiveOnly'; sink_kind = 'SkyAutoPlayer.NativeAcceptanceSink'
            target_class = 'project-owned-non-game-receive-only'; game_target = $false
            pid = $syntheticPid; hwnd = $hwnd; process_start_time_filetime = [long]$startFiletime; event_log_id = $eventLogId }
    } else { $null }
    $focusProbe = if ($row.scenario -in @('focus-return-no-resume', 'focus-loss-background-resume')) {
        [ordered]@{ pid = 80000 + $index; hwnd = 980000 + $index
            process_start_time_filetime = ($syntheticBaseStart + 1000 + $index).ToString()
            event_log_id = 'wp4b-probe-' + $runId; role = 'InertFocusProbe' }
    } else { $null }
    $base = [ordered]@{
        run_id = $runId; qualification_profile = 'PlaybackCoreLifecycleV4'
        source_revision = [string]$syntheticPlan.source.revision; source_tree_sha = [string]$syntheticPlan.source.tree
        source_tree_clean = $true; harness_source_revision = [string]$syntheticPlan.source.revision
        harness_source_tree_sha = [string]$syntheticPlan.source.tree; harness_source_role = 'Candidate'
        harness_binary_sha256 = [string]$syntheticManifest.binary_sha256
        owner_approved_receive_only_run = $true; status = 'PASS'; exit_code = 0; cpu_contention = $false
        workload = [string]$row.workload
        workload_version = if ($isWinForms) { [string]$syntheticManifest.workload_version } else { [string]$row.workload }
        scenario = [string]$row.scenario; timing_margin_us = 500; game_fps = 60
        sample_seconds = if ($row.row_kind -eq 'timing-characterization') { 15 } else { $null }
        configured_H_us = 17167; report_window_match = $true
        receiveonly_observer_mode = if ($isWinForms) { 'SchedulerQueuedV3Compat3' } else { 'lean-receive-only-v1' }
        receiveonly_observer_version = if ($isWinForms) { 'scheduler-receiveonly-queue-v3-compat3' } else { 'lean-receive-only-v1' }
        event_log_id = if ($isWinForms) { $eventLogId } else { $null }
        target_identity = $targetIdentity
        minimal_live = if (-not $isWinForms) { [ordered]@{ pid = $syntheticPid; hwnd = [string]$hwnd
            process_start_filetime = $startFiletime; receiver_sha256 = $receiverSha; exit_code = 0 } } else { $null }
        owner_process_termination_verified = [bool]($row.scenario -ceq 'owner-process-termination')
        focus_probe_identity = $focusProbe
    }
    $bindings = [pscustomobject]@{
        plan_sha256 = $syntheticPlanHash; manifest_sha256 = $syntheticManifestHash
        fixture_sha256 = [string]$syntheticPlan.build.artifacts.fixture_sha256
        runner_provenance_sha256 = [string]$syntheticPlan.build.wp4b_runner_provenance_sha256
        machine_context_sha256 = [string]$syntheticPlan.machine_context_sha256
    }
    $context = [pscustomobject]@{ row = $row; row_index = $index; plan = $syntheticPlan
        bindings = $bindings; attempt_path = (Join-Path (Join-Path $syntheticExecutionRoot ([string]$row.row_id)) 'attempt.json') }
    $invocation = New-Wp4bInvocationRecord -Base $base -Context $context -ReceiverSha256 $receiverSha `
        -Hkl '04090409' -ImeState 'non-composition' `
        -OperatorFocusScenario:($row.scenario -in @('focus-return-no-resume', 'focus-loss-background-resume'))
    $invocation['synthetic_test_only'] = $true
    $invocationJson = $invocation | ConvertTo-Json -Depth 20 -Compress
    $producerFixtures.Add([ordered]@{
        row_id = [string]$row.row_id; run_id = $runId; pid = $syntheticPid; hwnd = $hwnd
        start_filetime = $startFiletime; event_log_id = $eventLogId; receiver = $receiver
        receiver_sha256 = $receiverSha; image_path = $imagePath; window_class = $windowClass
        expected_count = $expectedCount; attempt = $attempt; invocation = $invocation
        admission = $admission; receiver_identity = $identity; focus_probe = $focusProbe
        invocation_json = $invocationJson
    })
}
[System.IO.File]::WriteAllText($producerFixturePath, ($producerFixtures | ConvertTo-Json -Depth 30) + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
Assert-Test ((Get-Wp4bCampaignVerdict -CaseExitCode 0 -WrapperTimeout:$false -ContinuationExitCode 0 -AnalysisStatus PASS -AnalysisValid:$true).qualified_pass) `
    'WP4B fully finalized PASS must remain qualified'
$unfinishedPass = Get-Wp4bCampaignVerdict -CaseExitCode 0 -WrapperTimeout:$false -ContinuationExitCode 1 -AnalysisStatus PASS -AnalysisValid:$true
Assert-Test (-not $unfinishedPass.qualified_pass -and -not $unfinishedPass.finalized -and $unfinishedPass.status -ceq 'INCOMPLETE') `
    'WP4B unfinalized PASS analysis was reported as a qualified PASS'
$timedOutPass = Get-Wp4bCampaignVerdict -CaseExitCode 0 -WrapperTimeout:$true -ContinuationExitCode 0 -AnalysisStatus PASS -AnalysisValid:$true
Assert-Test (-not $timedOutPass.qualified_pass -and $timedOutPass.status -ceq 'INCOMPLETE') 'WP4B timed-out row was reported as a qualified PASS'
$failedChildPass = Get-Wp4bCampaignVerdict -CaseExitCode 1 -WrapperTimeout:$false -ContinuationExitCode 0 -AnalysisStatus PASS -AnalysisValid:$true
Assert-Test (-not $failedChildPass.qualified_pass -and $failedChildPass.status -ceq 'FAIL') 'WP4B nonzero case exit was reported as a qualified PASS'
$invalidAnalysisPass = Get-Wp4bCampaignVerdict -CaseExitCode 0 -WrapperTimeout:$false -ContinuationExitCode 0 -AnalysisStatus PASS -AnalysisValid:$false
Assert-Test (-not $invalidAnalysisPass.qualified_pass -and $invalidAnalysisPass.status -ceq 'FAIL') 'WP4B invalid analysis PASS was reported as qualified'

$focusFixturePath = Join-Path $temporaryRoot 'background-resume-evidence.json'
$focusFixture = [ordered]@{
    probe_ready = [ordered]@{ hwnd = 8429112 }
    details = [ordered]@{
        focus_gate_observed = $true
        background_resume_request = [ordered]@{
            expected_probe_hwnd = 8429112
            observed_foreground_hwnd = 8429112
            resume_requested = $true
            request_qpc_ticks = 1000
            call_completed_qpc_ticks = 1001
            worker_commit_qpc_ticks = 1010
        }
        control_actions = [ordered]@{
            pause_observed = $true
            resume_requested = $true
            background_resume_request_foreground_hwnd = 8429112
            resume_requested_qpc_ticks = 1000
            resume_call_completed_qpc_ticks = 1001
            resume_worker_commit_qpc_ticks = 1010
        }
    }
}
[System.IO.File]::WriteAllText($focusFixturePath, ($focusFixture | ConvertTo-Json -Depth 12) + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
$env:SKY_WP4B_RESUME_FIXTURE_PATH = $focusFixturePath
$env:SKY_WP4B_SYNTHETIC_MODE = 'build'
$env:SKY_WP4B_SYNTHETIC_PLAN_PATH = $syntheticPlanPath
$env:SKY_WP4B_SYNTHETIC_PLAN_SHA256 = $syntheticPlanHash
$env:SKY_WP4B_SYNTHETIC_MANIFEST_PATH = $syntheticManifestPath
$env:SKY_WP4B_SYNTHETIC_MANIFEST_SHA256 = $syntheticManifestHash
$env:SKY_WP4B_SYNTHETIC_ROOT = $syntheticExecutionRoot
$env:SKY_WP4B_PRODUCER_FIXTURE_PATH = $producerFixturePath

try {
    $node = (Get-Command node.exe -ErrorAction Stop).Source
    & $node --test (Join-Path $PSScriptRoot 'lean_playback_wp4b.test.mjs')
    $nodeExit = $LASTEXITCODE
    Assert-Test ($nodeExit -eq 0) ('WP4B Node serializer/analyzer contract tests failed: exit=' + $nodeExit)

    foreach ($row in $syntheticPlan.scheduled_rows) {
        $rowDirectory = Join-Path $syntheticExecutionRoot ([string]$row.row_id)
        $attempt = Get-Content -LiteralPath (Join-Path $rowDirectory 'attempt.json') -Raw | ConvertFrom-Json
        [void](New-Wp4bCompletionReceipt -Directory $rowDirectory -Attempt $attempt `
            -CaseProcessId ([int]$attempt.case_process_id) -CaseProcessStartFiletime ([string]$attempt.case_process_start_filetime) `
            -ObserverStartedUtc ([string]$attempt.observer_started_utc) -ObservedExitUtc '2026-11-30T00:00:01.000Z' `
            -WrapperTimeout:$false -CaseExitCode 0)
    }
    $env:SKY_WP4B_SYNTHETIC_MODE = 'verify'
    & $node --test (Join-Path $PSScriptRoot 'lean_playback_wp4b.test.mjs')
    $verifyExit = $LASTEXITCODE
    Assert-Test ($verifyExit -eq 0) ('WP4B synthetic observed-completion receipt replay failed: exit=' + $verifyExit)

    $pwsh = (Get-Command pwsh.exe -ErrorAction Stop).Source
    $runner = Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'

    # Exercise the production remote-proof producer against an isolated local
    # Git remote. This remains nonphysical and verifies its PowerShell output
    # shape before any campaign or receiver process can be involved.
    $git = (Get-Command git.exe -ErrorAction Stop).Source
    $remoteProofRoot = Join-Path $temporaryRoot 'remote-proof-producer'
    $remoteProofRepo = Join-Path $remoteProofRoot 'work'
    $remoteProofOrigin = Join-Path $remoteProofRoot 'origin.git'
    [void][IO.Directory]::CreateDirectory($remoteProofRoot)
    $gitOutput = @(& $git init --bare --initial-branch=main $remoteProofOrigin 2>&1)
    Assert-Test ($LASTEXITCODE -eq 0) ('Could not initialize nonphysical remote-proof origin: ' + ($gitOutput -join ' '))
    $gitOutput = @(& $git init --initial-branch=main $remoteProofRepo 2>&1)
    Assert-Test ($LASTEXITCODE -eq 0) ('Could not initialize nonphysical remote-proof checkout: ' + ($gitOutput -join ' '))
    $gitOutput = @(& $git -C $remoteProofRepo config user.name 'WP4B proof contract' 2>&1)
    Assert-Test ($LASTEXITCODE -eq 0) 'Could not configure the nonphysical remote-proof checkout'
    $gitOutput = @(& $git -C $remoteProofRepo config user.email 'wp4b-proof-contract@invalid.example' 2>&1)
    Assert-Test ($LASTEXITCODE -eq 0) 'Could not configure the nonphysical remote-proof checkout email'
    [System.IO.File]::WriteAllText((Join-Path $remoteProofRepo 'proof-fixture.txt'), "nonphysical`n", [System.Text.UTF8Encoding]::new($false))
    $gitOutput = @(& $git -C $remoteProofRepo add proof-fixture.txt 2>&1)
    Assert-Test ($LASTEXITCODE -eq 0) 'Could not stage the nonphysical remote-proof fixture'
    $gitOutput = @(& $git -C $remoteProofRepo commit -m 'nonphysical WP4B remote proof fixture' 2>&1)
    Assert-Test ($LASTEXITCODE -eq 0) ('Could not commit the nonphysical remote-proof fixture: ' + ($gitOutput -join ' '))
    $remoteProofTip = (& $git -C $remoteProofRepo rev-parse HEAD).Trim()
    Assert-Test ($remoteProofTip -match '^[0-9a-f]{40}$') 'Nonphysical remote-proof fixture did not produce a commit id'
    $gitOutput = @(& $git -C $remoteProofRepo remote add origin $remoteProofOrigin 2>&1)
    Assert-Test ($LASTEXITCODE -eq 0) 'Could not add the nonphysical remote-proof origin'
    $gitOutput = @(& $git -C $remoteProofRepo push origin ('HEAD:refs/heads/refactor/lean-native-playback-core') 2>&1)
    Assert-Test ($LASTEXITCODE -eq 0) ('Could not publish the local-only remote-proof fixture: ' + ($gitOutput -join ' '))

    $savedAskpass = @{}
    foreach ($name in @('GIT_ASKPASS', 'SSH_ASKPASS')) {
        $savedAskpass[$name] = [pscustomobject]@{ present = Test-Path ('Env:' + $name); value = [Environment]::GetEnvironmentVariable($name, 'Process') }
    }
    $remoteProofCaseCount = 0
    try {
        foreach ($askpassState in @('present', 'absent')) {
            foreach ($tipState in @('match', 'mismatch')) {
                foreach ($name in @('GIT_ASKPASS', 'SSH_ASKPASS')) {
                    if ($askpassState -eq 'present') { [Environment]::SetEnvironmentVariable($name, ('wp4b-askpass-' + $name), 'Process') }
                    else { [Environment]::SetEnvironmentVariable($name, $null, 'Process') }
                }
                $expectedTip = if ($tipState -eq 'match') { $remoteProofTip } else { 'f' * 40 }
                $proofOutput = @(Get-PlaybackCoreLifecycleV4RemoteTipProof -RepositoryRoot $remoteProofRepo `
                    -Branch 'refactor/lean-native-playback-core' -ExpectedTip $expectedTip)
                Assert-Test ($proofOutput.Count -eq 1 -and $proofOutput[0] -is [pscustomobject]) `
                    ('Remote proof producer emitted extra or unstructured PowerShell output for askpass=' + $askpassState + ' tip=' + $tipState)
                $proof = $proofOutput[0]
                if ($tipState -eq 'match') {
                    $proof = Assert-PlaybackCoreLifecycleV4RemoteTipProof -Proof $proof `
                        -ExpectedTip $remoteProofTip -ExpectedBranch 'refactor/lean-native-playback-core' -Stage 'campaign-admission'
                    Assert-Test ($proof.status -ceq 'VERIFIED' -and $proof.failure -eq $null -and
                        $proof.observed_tip -ceq $remoteProofTip) 'Matching local Git proof did not classify VERIFIED'

                    $attemptRecord = New-Wp4bAttemptRecord -Row $syntheticPlan.scheduled_rows[0] -RowIndex 0 `
                        -RunId ('a' * 32) -PlanSha256 $syntheticPlanHash -ManifestSha256 $syntheticManifestHash `
                        -SourceRevision $remoteProofTip -SourceTree ([string]$syntheticPlan.source.tree) `
                        -RemoteProof $proof -CampaignToken ('b' * 64) -CaseProcessId $PID `
                        -CaseProcessStartFiletime ([Diagnostics.Process]::GetCurrentProcess().StartTime.ToUniversalTime().ToFileTimeUtc().ToString()) `
                        -ObserverStartedUtc ([DateTimeOffset]::UtcNow.ToString('O'))
                    $attemptJson = $attemptRecord | ConvertTo-Json -Depth 16
                    $roundTripAttempt = $attemptJson | ConvertFrom-Json
                    $roundTripProof = Assert-PlaybackCoreLifecycleV4RemoteTipProof -Proof $roundTripAttempt.remote_proof `
                        -ExpectedTip $remoteProofTip -ExpectedBranch 'refactor/lean-native-playback-core' -Stage 'persisted-case-entry'
                    Assert-Test ($roundTripProof -is [pscustomobject] -and $roundTripProof.observed_tip -ceq $remoteProofTip) `
                        'Production attempt builder JSON round trip changed the structured remote proof'
                } else {
                    Assert-Test ($proof.status -ceq 'INCOMPLETE' -and $proof.failure -ceq 'remote_tip_mismatch' -and
                        $proof.expected_tip -ceq $expectedTip -and $proof.observed_tip -ceq $remoteProofTip) `
                        'Mismatching local Git proof did not preserve the expected structured failure'
                }
                $remoteProofCaseCount++
            }
        }
    } finally {
        foreach ($name in @('GIT_ASKPASS', 'SSH_ASKPASS')) {
            if ($savedAskpass[$name].present) { [Environment]::SetEnvironmentVariable($name, $savedAskpass[$name].value, 'Process') }
            else { [Environment]::SetEnvironmentVariable($name, $null, 'Process') }
        }
    }
    Assert-Test ($remoteProofCaseCount -eq 4) 'Remote-proof producer ASKPASS/tip matrix did not cover all four cases'

    $malformedRemoteProof = @($false, $false, $proof)
    foreach ($stage in @('campaign-admission', 'persisted-case-entry', 'campaign-close', 'attempt-builder')) {
        $arrayRejected = $false
        try {
            Assert-PlaybackCoreLifecycleV4RemoteTipProof -Proof $malformedRemoteProof `
                -ExpectedTip $remoteProofTip -ExpectedBranch 'refactor/lean-native-playback-core' -Stage $stage | Out-Null
        } catch { $arrayRejected = $_.Exception.Message -match 'exactly one structured proof object' }
        Assert-Test $arrayRejected ('Malformed remote-proof array was not rejected at ' + $stage)
    }
    $arrayBuilderRejected = $false
    try {
        New-Wp4bAttemptRecord -Row $syntheticPlan.scheduled_rows[0] -RowIndex 0 `
            -RunId ('a' * 32) -PlanSha256 $syntheticPlanHash -ManifestSha256 $syntheticManifestHash `
            -SourceRevision $remoteProofTip -SourceTree ([string]$syntheticPlan.source.tree) `
            -RemoteProof $malformedRemoteProof -CampaignToken ('b' * 64) -CaseProcessId $PID `
            -CaseProcessStartFiletime '133900000000000001' -ObserverStartedUtc ([DateTimeOffset]::UtcNow.ToString('O')) | Out-Null
    } catch { $arrayBuilderRejected = $_.Exception.Message -match 'exactly one structured proof object' }
    Assert-Test $arrayBuilderRejected 'Production attempt builder accepted a malformed remote-proof array'

    $entryGateRoot = Join-Path $temporaryRoot 'persisted-array-entry-gate'
    $entryGateRowRoot = Join-Path $entryGateRoot ([string]$syntheticPlan.scheduled_rows[0].row_id)
    [void][IO.Directory]::CreateDirectory($entryGateRowRoot)
    $entryGatePlan = $syntheticPlan | ConvertTo-Json -Depth 40 | ConvertFrom-Json
    $entryGatePlan.execution_root = [IO.Path]::GetFullPath($entryGateRoot)
    $entryGatePlanPath = Join-Path $temporaryRoot 'persisted-array-entry-plan.json'
    [System.IO.File]::WriteAllText($entryGatePlanPath, ($entryGatePlan | ConvertTo-Json -Depth 40) + [Environment]::NewLine,
        [System.Text.UTF8Encoding]::new($false))
    $entryGatePlanHash = Get-TestHash $entryGatePlanPath
    $entryGateRow = $entryGatePlan.scheduled_rows[0]
    $entryGateRunId = 'c' * 32
    $entryGateToken = 'd' * 64
    $entryGateProof = New-Wp4bAttemptRecord -Row $entryGateRow -RowIndex 0 -RunId $entryGateRunId `
        -PlanSha256 $entryGatePlanHash -ManifestSha256 $syntheticManifestHash `
        -SourceRevision ([string]$entryGatePlan.source.revision) -SourceTree ([string]$entryGatePlan.source.tree) `
        -RemoteProof $syntheticRemoteProof -CampaignToken $entryGateToken -CaseProcessId $PID `
        -CaseProcessStartFiletime ([Diagnostics.Process]::GetCurrentProcess().StartTime.ToUniversalTime().ToFileTimeUtc().ToString()) `
        -ObserverStartedUtc ([DateTimeOffset]::UtcNow.ToString('O'))
    $entryGateProof.remote_proof = @($false, $false, $syntheticRemoteProof)
    $entryGateAttemptPath = Join-Path $temporaryRoot 'persisted-array-entry-attempt.json'
    [System.IO.File]::WriteAllText($entryGateAttemptPath, ($entryGateProof | ConvertTo-Json -Depth 24) + [Environment]::NewLine,
        [System.Text.UTF8Encoding]::new($false))

    $entryGateBindings = @{
        Wp4bExpectedPlanSha256 = $entryGatePlanHash
        Wp4bExpectedSourceRevision = [string]$entryGatePlan.source.revision
        Wp4bExpectedSourceTree = [string]$entryGatePlan.source.tree
        Wp4bExpectedCargoLockSha256 = [string]$entryGatePlan.source.cargo_lock_sha256
        Wp4bExpectedManifestSha256 = $syntheticManifestHash
        Wp4bExpectedSenderSha256 = [string]$entryGatePlan.build.sender_binary_sha256
        Wp4bExpectedMinimalReceiverSha256 = [string]$entryGatePlan.build.minimal_receiver_sha256
        Wp4bExpectedWinFormsScriptSha256 = [string]$entryGatePlan.build.artifacts.winforms_sink_script_sha256
        Wp4bExpectedWinFormsHostPath = [string]$entryGatePlan.build.artifacts.winforms_host_executable_path
        Wp4bExpectedWinFormsHostSha256 = [string]$entryGatePlan.build.artifacts.winforms_host_executable_sha256
        Wp4bExpectedFixtureSha256 = [string]$entryGatePlan.build.artifacts.fixture_sha256
        Wp4bExpectedProvenanceSha256 = [string]$entryGatePlan.build.wp4b_runner_provenance_sha256
        Wp4bExpectedMachineContextSha256 = [string]$entryGatePlan.machine_context_sha256
    }
    foreach ($name in $entryGateBindings.Keys) { Set-Variable -Name $name -Value $entryGateBindings[$name] -Scope Script }
    $OwnerApprovedReceiveOnlyRun = $true
    $Wp4bObservedInner = $true
    $Wp4bRowId = [string]$entryGateRow.row_id
    $Wp4bRunId = $entryGateRunId
    $Wp4bPlanPath = $entryGatePlanPath
    $Wp4bAttemptPath = $entryGateAttemptPath
    $ConfirmedImeState = 'non-composition'
    $pwshPath = $pwsh
    $HarnessManifestPath = $syntheticManifestPath
    $Scenario = [string]$entryGateRow.scenario
    $Workload = [string]$entryGateRow.workload
    $PilotChordWidth = [int]$entryGateRow.width
    $SampleSeconds = [int]$entryGateRow.sample_seconds
    $oldCampaignToken = [Environment]::GetEnvironmentVariable('SKY_WP4B_CAMPAIGN_TOKEN', 'Process')
    [Environment]::SetEnvironmentVariable('SKY_WP4B_CAMPAIGN_TOKEN', $entryGateToken, 'Process')
    $persistedArrayRejected = $false
    try {
        Assert-Wp4bCaseEntry -PlanPath $entryGatePlanPath -ManifestPath $syntheticManifestPath `
            -OutputRoot $entryGateRoot -RowId ([string]$entryGateRow.row_id) -RunId $entryGateRunId `
            -AttemptPath $entryGateAttemptPath | Out-Null
    } catch { $persistedArrayRejected = $_.Exception.Message -match 'exactly one structured proof object' }
    finally { [Environment]::SetEnvironmentVariable('SKY_WP4B_CAMPAIGN_TOKEN', $oldCampaignToken, 'Process') }
    Assert-Test $persistedArrayRejected 'Persisted case-entry admission accepted an array-valued remote proof'
    Assert-Test (@(Get-ChildItem -LiteralPath $entryGateRoot -File -Recurse -Filter 'sink-ready.json').Count -eq 0 -and
        @(Get-ChildItem -LiteralPath $entryGateRoot -File -Recurse -Filter 'rt-native-acceptance.jsonl').Count -eq 0) `
        'Persisted array proof was rejected only after receiver or sender evidence appeared'

    $directOutputRoot = Join-Path $temporaryRoot 'direct-case-output'
    $directOutput = @(& $pwsh -NoProfile -File $runner -QualificationProfile PlaybackCoreLifecycleV4 `
        -Scenario canonical-single -Workload safety-smoke -TimingMarginUs 500 -GameFps 60 `
        -HarnessPath $sender -HarnessManifestPath $manifestFull -OutputRoot $directOutputRoot 2>&1)
    $directExit = $LASTEXITCODE
    $directText = ($directOutput | ForEach-Object { [string]$_ }) -join [Environment]::NewLine
    Assert-Test ($directExit -eq 2 -and $directText -match 'locked to the WP4B ordered campaign entry' -and
        (Test-Path -LiteralPath $directOutputRoot) -and
        @(Get-ChildItem -LiteralPath $directOutputRoot -File -Recurse -Filter 'sink-ready.json').Count -eq 0 -and
        @(Get-ChildItem -LiteralPath $directOutputRoot -File -Recurse -Filter 'rt-native-acceptance.jsonl').Count -eq 0) `
        ('WP4B direct runner negative entry test did not fail before receiver/sender start: ' + $directText)

    $rawReport = Join-Path $temporaryRoot 'raw-direct-report.jsonl'
    $rawStart = [Diagnostics.ProcessStartInfo]::new($sender)
    $rawStart.UseShellExecute = $false
    $rawStart.RedirectStandardOutput = $true
    $rawStart.RedirectStandardError = $true
    foreach ($name in @('SKY_WP4B_CAMPAIGN_TOKEN', 'SKY_WP4B_ROW_ID', 'SKY_WP4B_RUN_ID', 'SKY_WP4B_SCENARIO',
        'SKY_WP4B_PLAN_SHA256', 'SKY_WP4B_MANIFEST_SHA256', 'SKY_WP4B_SOURCE_REVISION', 'SKY_WP4B_SOURCE_TREE',
        'SKY_WP4B_WIDTH', 'SKY_WP4B_TARGET_HWND')) { [void]$rawStart.Environment.Remove($name) }
    foreach ($argument in @('run', '--allow-real-input', '--run-id', ('a' * 32),
        '--sink-ready', (Join-Path $temporaryRoot 'missing-ready.json'),
        '--sink-events', (Join-Path $temporaryRoot 'missing-events.jsonl'),
        '--target-hwnd', '1', '--scenario', 'canonical-single', '--timing-margin-us', '500', '--game-fps', '60',
        '--evidence', $rawReport)) { $rawStart.ArgumentList.Add([string]$argument) }
    $rawProcess = [Diagnostics.Process]::Start($rawStart)
    $rawStdout = $rawProcess.StandardOutput.ReadToEnd()
    $rawStderr = $rawProcess.StandardError.ReadToEnd()
    $rawProcess.WaitForExit()
    $rawExit = $rawProcess.ExitCode
    $rawText = $rawStdout + [Environment]::NewLine + $rawStderr
    $rawProcess.Dispose()
    Assert-Test ($rawExit -eq 2 -and $rawText -match 'SKY_WP4B_CAMPAIGN_TOKEN' -and
        -not (Test-Path -LiteralPath $rawReport)) `
        'WP4B raw V4 sender negative entry test did not reject before native execution'

    $attemptPath = Join-Path $temporaryRoot 'entry-attempt.json'
    [System.IO.File]::WriteAllText($attemptPath, '{}', [System.Text.UTF8Encoding]::new($false))
    $hostPath = [string]$plan.build.artifacts.winforms_host_executable_path
    $hostHash = [string]$plan.build.artifacts.winforms_host_executable_sha256
    $fixtureHash = [string]$plan.build.artifacts.fixture_sha256
    $sinkHash = [string]$plan.build.artifacts.winforms_sink_script_sha256
    $provenanceHash = [string]$plan.build.wp4b_runner_provenance_sha256
    $machineHash = [string]$plan.machine_context_sha256

    function Invoke-Wp4bEntryNegative([string]$Name, [string]$Mutation, [string]$ExpectedText) {
        $gateOutputRoot = Join-Path $temporaryRoot ('entry-' + $Name)
        if (Test-Path -LiteralPath $gateOutputRoot) { throw ('WP4B entry-negative root is not fresh: ' + $Name) }
        $gatePlan = $plan | ConvertTo-Json -Depth 40 | ConvertFrom-Json
        $gatePlan.execution_root = $gateOutputRoot
        $gatePlanPath = Join-Path $temporaryRoot ('entry-' + $Name + '-plan.json')
        $gateOutputRootArg = $gateOutputRoot
        $rowId = [string]$gatePlan.approved_row_order[0]
        $expectedPlanHash = $null
        $expectedSenderHash = [string]$manifest.binary_sha256
        $expectedHostHash = $hostHash
        switch ($Mutation) {
            'row' { $rowId = [string]$gatePlan.approved_row_order[1] }
            'host' { $expectedHostHash = Get-InvalidTestHash $hostHash }
            'artifact' { $expectedSenderHash = Get-InvalidTestHash ([string]$manifest.binary_sha256) }
            'preflight' { $gatePlan.preflights.results[0].case_output_log_sha256 = Get-InvalidTestHash ([string]$gatePlan.preflights.results[0].case_output_log_sha256) }
        }
        [System.IO.File]::WriteAllText($gatePlanPath, ($gatePlan | ConvertTo-Json -Depth 40) + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
        $gatePlanHash = Get-TestHash $gatePlanPath
        $expectedPlanHash = if ($Mutation -eq 'plan') { Get-InvalidTestHash $gatePlanHash } else { $gatePlanHash }
        $arguments = [System.Collections.Generic.List[string]]::new()
        foreach ($argument in @('-NoProfile', '-File', $runner,
            '-QualificationProfile', 'PlaybackCoreLifecycleV4', '-Scenario', 'canonical-single',
            '-Workload', 'safety-smoke', '-TimingMarginUs', '500', '-GameFps', '60',
            '-HarnessPath', $sender, '-HarnessManifestPath', $manifestFull, '-OutputRoot', $gateOutputRootArg,
            '-Wp4bObservedInner', '-Wp4bRowId', $rowId, '-Wp4bRunId', ('3' * 32),
            '-Wp4bPlanPath', $gatePlanPath, '-Wp4bAttemptPath', $attemptPath,
            '-Wp4bExpectedPlanSha256', $expectedPlanHash,
            '-Wp4bExpectedSourceRevision', [string]$gatePlan.source.revision,
            '-Wp4bExpectedSourceTree', [string]$gatePlan.source.tree,
            '-Wp4bExpectedCargoLockSha256', [string]$gatePlan.source.cargo_lock_sha256,
            '-Wp4bExpectedManifestSha256', [string]$gatePlan.build.manifest_sha256,
            '-Wp4bExpectedSenderSha256', $expectedSenderHash,
            '-Wp4bExpectedMinimalReceiverSha256', [string]$gatePlan.build.minimal_receiver_sha256,
            '-Wp4bExpectedWinFormsScriptSha256', $sinkHash,
            '-Wp4bExpectedWinFormsHostPath', $hostPath,
            '-Wp4bExpectedWinFormsHostSha256', $expectedHostHash,
            '-Wp4bExpectedFixtureSha256', $fixtureHash,
            '-Wp4bExpectedProvenanceSha256', $provenanceHash,
            '-Wp4bExpectedMachineContextSha256', $machineHash,
            '-ConfirmedImeState', 'non-composition')) { $arguments.Add([string]$argument) }
        if ($Mutation -ne 'approval') { $arguments.Add('-OwnerApprovedReceiveOnlyRun') }
        $negativeOutput = @(& $pwsh @arguments 2>&1)
        $negativeExit = $LASTEXITCODE
        $negativeText = ($negativeOutput | ForEach-Object { [string]$_ }) -join [Environment]::NewLine
        Assert-Test ($negativeExit -eq 2 -and $negativeText -match [regex]::Escape($ExpectedText) -and
            (Test-Path -LiteralPath (Join-Path $gateOutputRoot $rowId)) -and
            @(Get-ChildItem -LiteralPath $gateOutputRoot -File -Recurse -Filter 'sink-ready.json').Count -eq 0 -and
            @(Get-ChildItem -LiteralPath $gateOutputRoot -File -Recurse -Filter 'rt-native-acceptance.jsonl').Count -eq 0) `
            ('WP4B ' + $Mutation + ' entry-negative test failed to reject before receiver/sender launch: ' + $negativeText)
        $script:wp4bEntryNegativeCount++
    }

    $script:wp4bEntryNegativeCount = 0
    Invoke-Wp4bEntryNegative 'approval' 'approval' 'explicit owner approval'
    Invoke-Wp4bEntryNegative 'plan' 'plan' 'approved plan SHA-256 mismatch'
    Invoke-Wp4bEntryNegative 'row' 'row' 'command line scenario'
    Invoke-Wp4bEntryNegative 'host' 'host' 'plan contract'
    Invoke-Wp4bEntryNegative 'artifact' 'artifact' 'plan contract'
    Invoke-Wp4bEntryNegative 'preflight' 'preflight' 'preflight log hash mismatch'
    Assert-Test ($script:wp4bEntryNegativeCount -eq 6) 'WP4B entry-negative test count mismatch'

    Write-Output ('WP4B_CONTRACT_TESTS PASS node_exit=0 direct_runner_exit=' + $directExit + ' raw_sender_exit=' + $rawExit +
        ' owner_plan_row_host_artifact_preflight_negative=' + $script:wp4bEntryNegativeCount +
        ' remote_proof_git_askpass_tip_cases=' + $remoteProofCaseCount + ' malformed_proof_stages=4 persisted_case_array_rejected=true' +
        ' preflights=' + $plan.preflights.passed_rows + '/32 receiver_started=false harness_started=false SendInput=0')
} finally {
    if ($null -eq $previousResumeFixture) { Remove-Item Env:SKY_WP4B_RESUME_FIXTURE_PATH -ErrorAction SilentlyContinue }
    else { $env:SKY_WP4B_RESUME_FIXTURE_PATH = $previousResumeFixture }
    Remove-Item Env:SKY_WP4B_SYNTHETIC_MODE, Env:SKY_WP4B_SYNTHETIC_PLAN_PATH, Env:SKY_WP4B_SYNTHETIC_PLAN_SHA256, `
        Env:SKY_WP4B_SYNTHETIC_MANIFEST_PATH, Env:SKY_WP4B_SYNTHETIC_MANIFEST_SHA256, Env:SKY_WP4B_SYNTHETIC_ROOT, `
        Env:SKY_WP4B_PRODUCER_FIXTURE_PATH -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $temporaryRoot) {
        $resolvedTemporaryRoot = [System.IO.Path]::GetFullPath($temporaryRoot)
        if (-not $resolvedTemporaryRoot.StartsWith($expectedTemporaryParent, [System.StringComparison]::OrdinalIgnoreCase) -or
            [System.IO.Path]::GetFileName($resolvedTemporaryRoot) -notmatch '^sky-wp4b-contract-[0-9a-f]{32}$') {
            throw 'Refusing to remove a temporary test root outside the verified WP4B test directory'
        }
        $reparseEntries = @(Get-ChildItem -LiteralPath $resolvedTemporaryRoot -Force -Recurse | Where-Object {
            ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0
        })
        if ($reparseEntries.Count -gt 0) { throw 'Refusing to remove WP4B test root containing reparse points' }
        Remove-Item -LiteralPath $resolvedTemporaryRoot -Recurse -Force
    }
}
