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

try {
    $node = (Get-Command node.exe -ErrorAction Stop).Source
    & $node --test (Join-Path $PSScriptRoot 'lean_playback_wp4b.test.mjs')
    $nodeExit = $LASTEXITCODE
    Assert-Test ($nodeExit -eq 0) ('WP4B Node serializer/analyzer contract tests failed: exit=' + $nodeExit)

    $pwsh = (Get-Command pwsh.exe -ErrorAction Stop).Source
    $runner = Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'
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
        ' preflights=' + $plan.preflights.passed_rows + '/32 receiver_started=false harness_started=false SendInput=0')
} finally {
    if ($null -eq $previousResumeFixture) { Remove-Item Env:SKY_WP4B_RESUME_FIXTURE_PATH -ErrorAction SilentlyContinue }
    else { $env:SKY_WP4B_RESUME_FIXTURE_PATH = $previousResumeFixture }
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
