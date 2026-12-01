param(
    [Parameter(Mandatory)] [string]$ApprovedPreflightPlanPath,
    [Parameter(Mandatory)] [string]$HarnessManifestPath,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedPlanSha256,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{40}$')] [string]$ExpectedApprovedSourceRevision,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{40}$')] [string]$ExpectedApprovedSourceTree,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedCargoLockSha256,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedManifestSha256,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedSenderSha256,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedMinimalReceiverSha256,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedWinFormsScriptSha256,
    [Parameter(Mandatory)] [string]$ExpectedApprovedWinFormsHostPath,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedWinFormsHostSha256,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedFixtureSha256,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedRunnerProvenanceSha256,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9a-f]{64}$')] [string]$ExpectedApprovedMachineContextSha256,
    [Parameter(Mandatory)] [ValidateSet('non-composition')] [string]$ConfirmedImeState,
    [Parameter(Mandatory)] [switch]$OwnerApprovedReceiveOnlyRun
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
Import-Module (Join-Path $PSScriptRoot 'dispatch_harness_manifest.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'dispatch_qualification_profiles.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'lib\lean_native_playback_wp4b.psm1') -Force

function Write-Wp4bAtomicJson {
    param([Parameter(Mandatory)] [string]$Path, [Parameter(Mandatory)] [object]$Value)
    $temporary = $Path + '.' + [guid]::NewGuid().ToString('N') + '.tmp'
    [System.IO.File]::WriteAllText($temporary, ($Value | ConvertTo-Json -Depth 40) + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
    if (Test-Path -LiteralPath $Path -PathType Leaf) { [System.IO.File]::Move($temporary, $Path, $true) }
    else { [System.IO.File]::Move($temporary, $Path) }
}

function Invoke-Wp4bCaseProcess {
    param(
        [Parameter(Mandatory)] [object]$Row,
        [Parameter(Mandatory)] [object]$Plan,
        [Parameter(Mandatory)] [string]$PlanPath,
        [Parameter(Mandatory)] [string]$ManifestPath,
        [Parameter(Mandatory)] [string]$ExecutionRoot,
        [Parameter(Mandatory)] [string]$CampaignToken,
        [Parameter(Mandatory)] [object]$RemoteProof,
        [Parameter(Mandatory)] [hashtable]$Approved,
        [Parameter(Mandatory)] [string]$HostPath
    )
    $directory = Join-Path $ExecutionRoot ([string]$Row.row_id)
    if (Test-Path -LiteralPath $directory) { throw ('WP4B duplicate row or retry rejected: ' + $Row.row_id) }
    [void][IO.Directory]::CreateDirectory($directory)
    $runId = [guid]::NewGuid().ToString('N')
    $attempt = $null
    $attemptPath = Join-Path $directory 'attempt.json'

    $caseScript = Join-Path $root 'scripts\run_native_acceptance_case.ps1'
    $arguments = [System.Collections.Generic.List[string]]::new()
    foreach ($argument in @(
        '-NoProfile', '-File', $caseScript,
        '-QualificationProfile', 'PlaybackCoreLifecycleV4',
        '-Scenario', [string]$Row.scenario,
        '-Workload', [string]$Row.workload,
        '-TimingMarginUs', '500', '-GameFps', '60',
        '-HarnessPath', [string]$Plan.build.sender_binary_path,
        '-HarnessManifestPath', $ManifestPath,
        '-OutputRoot', $ExecutionRoot,
        '-OwnerApprovedReceiveOnlyRun', '-Wp4bObservedInner',
        '-Wp4bRowId', [string]$Row.row_id, '-Wp4bRunId', $runId,
        '-Wp4bPlanPath', $PlanPath, '-Wp4bAttemptPath', $attemptPath,
        '-Wp4bExpectedPlanSha256', $Approved.plan,
        '-Wp4bExpectedSourceRevision', $Approved.source_revision,
        '-Wp4bExpectedSourceTree', $Approved.source_tree,
        '-Wp4bExpectedCargoLockSha256', $Approved.cargo_lock,
        '-Wp4bExpectedManifestSha256', $Approved.manifest,
        '-Wp4bExpectedSenderSha256', $Approved.sender,
        '-Wp4bExpectedMinimalReceiverSha256', $Approved.minimal,
        '-Wp4bExpectedWinFormsScriptSha256', $Approved.winforms_script,
        '-Wp4bExpectedWinFormsHostPath', $HostPath,
        '-Wp4bExpectedWinFormsHostSha256', $Approved.winforms_host,
        '-Wp4bExpectedFixtureSha256', $Approved.fixture,
        '-Wp4bExpectedProvenanceSha256', $Approved.provenance,
        '-Wp4bExpectedMachineContextSha256', $Approved.machine_context,
        '-ConfirmedImeState', 'non-composition'
    )) { $arguments.Add([string]$argument) }
    if ([string]$Row.row_kind -eq 'timing-characterization') {
        $arguments.Add('-PilotChordWidth'); $arguments.Add([string]$Row.width)
        $arguments.Add('-SampleSeconds'); $arguments.Add('15')
        $arguments.Add('-TimingObserverForQualification')
    }
    $start = [Diagnostics.ProcessStartInfo]::new($HostPath)
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $false
    $start.WorkingDirectory = $root
    $start.Environment['SKY_WP4B_CAMPAIGN_TOKEN'] = $CampaignToken
    $start.Environment['SKY_WP4B_ROW_ID'] = [string]$Row.row_id
    $start.Environment['SKY_WP4B_RUN_ID'] = $runId
    $start.Environment['SKY_WP4B_SCENARIO'] = [string]$Row.scenario
    $start.Environment['SKY_WP4B_PLAN_SHA256'] = $Approved.plan
    $start.Environment['SKY_WP4B_MANIFEST_SHA256'] = $Approved.manifest
    $start.Environment['SKY_WP4B_SOURCE_REVISION'] = $Approved.source_revision
    $start.Environment['SKY_WP4B_SOURCE_TREE'] = $Approved.source_tree
    $start.Environment['SKY_WP4B_WIDTH'] = [string]$Row.width
    foreach ($argument in $arguments) { $start.ArgumentList.Add($argument) }
    $observerStarted = [DateTimeOffset]::UtcNow.ToString('O')
    $process = [Diagnostics.Process]::Start($start)
    if (-not $process) { throw ('WP4B case process could not start: ' + $Row.row_id) }
    $startFiletime = $process.StartTime.ToUniversalTime().ToFileTimeUtc().ToString()
    $attempt = New-Wp4bAttemptRecord -Row $Row `
        -RowIndex ([Array]::IndexOf([string[]]@($Plan.approved_row_order | ForEach-Object { [string]$_ }), [string]$Row.row_id)) `
        -RunId $runId -PlanSha256 $Approved.plan -ManifestSha256 $Approved.manifest `
        -SourceRevision $Approved.source_revision -SourceTree $Approved.source_tree `
        -RemoteProof $RemoteProof -CampaignToken $CampaignToken -CaseProcessId $process.Id `
        -CaseProcessStartFiletime $startFiletime -ObserverStartedUtc $observerStarted
    Write-Wp4bAtomicJson -Path $attemptPath -Value $attempt

    $wrapperTimeout = -not $process.WaitForExit(900000)
    if ($wrapperTimeout) {
        Write-Warning 'WP4B wrapper wait ceiling elapsed; preserving the case cleanup path and waiting for actual process exit.'
        $process.WaitForExit()
    } else {
        $process.WaitForExit()
    }
    $process.Refresh()
    $exitCode = [int]$process.ExitCode
    $observedExit = [DateTimeOffset]::UtcNow.ToString('O')
    $receipt = New-Wp4bCompletionReceipt -Directory $directory -Attempt (Get-Content -LiteralPath $attemptPath -Raw | ConvertFrom-Json) `
        -CaseProcessId $process.Id -CaseProcessStartFiletime $startFiletime -ObserverStartedUtc $observerStarted `
        -ObservedExitUtc $observedExit -WrapperTimeout $wrapperTimeout -CaseExitCode $exitCode
    $process.Dispose()
    [pscustomobject]@{ row_id = [string]$Row.row_id; run_id = $runId; case_exit_code = $exitCode; wrapper_timeout = $wrapperTimeout; receipt = $receipt }
}

function Test-Wp4bCompletedRow {
    param([string]$ReportScript, [string]$PlanPath, [string]$PlanSha, [string]$ManifestPath, [string]$ManifestSha, [string]$ExecutionRoot, [string]$RowId)
    & node $ReportScript continuation $PlanPath $PlanSha $ManifestPath $ManifestSha $ExecutionRoot $RowId
    [int]$LASTEXITCODE
}

$campaignRoot = $null
$campaignReport = [ordered]@{
    schema = 1
    contract = 'wp4b-ordered-campaign-report-v1'
    status = 'NOT_STARTED'
    plan_sha256 = $null
    manifest_sha256 = $null
    source_revision = $null
    source_tree = $null
    execution_root = $null
    expected_rows = 32
    attempted_rows = [System.Collections.Generic.List[object]]::new()
    stop_reason = $null
    remote_proofs = [System.Collections.Generic.List[object]]::new()
    inventory = @()
    campaign_close_proof = $null
    started_utc = [DateTimeOffset]::UtcNow.ToString('O')
    completed_utc = $null
}
$executionExitCode = 2
$approvedPlan = $null
$approvedManifest = $null
$closeProofRequired = $false
$lastAdmittedRowId = $null

try {
    if (-not $OwnerApprovedReceiveOnlyRun) { throw 'explicit -OwnerApprovedReceiveOnlyRun is required after exact Leader review and owner approval' }
    if (-not [Environment]::UserInteractive) { throw 'WP4B campaign requires the exact interactive Windows desktop' }
    if ($ConfirmedImeState -cne 'non-composition') { throw 'WP4B requires independent operator confirmation of non-composition' }
    $planPath = Assert-Wp4bExternalPath -Path $ApprovedPreflightPlanPath -RepositoryRoot $root -Label 'WP4B approved plan' -MustExist
    $manifestPath = Assert-Wp4bExternalPath -Path $HarnessManifestPath -RepositoryRoot $root -Label 'WP4B immutable manifest' -MustExist
    if ((Get-Wp4bSha256 $planPath) -cne $ExpectedApprovedPlanSha256) { throw 'WP4B plan SHA-256 differs from the independently supplied owner value' }
    if ((Get-Wp4bSha256 $manifestPath) -cne $ExpectedApprovedManifestSha256) { throw 'WP4B manifest SHA-256 differs from the independently supplied owner value' }
    $approvedPlan = Get-Content -LiteralPath $planPath -Raw | ConvertFrom-Json
    $approvedManifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $campaignRoot = Assert-Wp4bExternalPath -Path ([string]$approvedPlan.execution_root) -RepositoryRoot $root -Label 'WP4B approved execution root'
    if (Test-Path -LiteralPath $campaignRoot) { throw 'WP4B execution root must be fresh; previous campaigns cannot be retried or resumed' }
    $campaignReport.plan_sha256 = $ExpectedApprovedPlanSha256
    $campaignReport.manifest_sha256 = $ExpectedApprovedManifestSha256
    $campaignReport.source_revision = $ExpectedApprovedSourceRevision
    $campaignReport.source_tree = $ExpectedApprovedSourceTree
    $campaignReport.execution_root = $campaignRoot

    $expectedValues = @(
        $ExpectedApprovedSourceRevision, $ExpectedApprovedSourceTree, $ExpectedApprovedCargoLockSha256,
        $ExpectedApprovedManifestSha256, $ExpectedApprovedSenderSha256, $ExpectedApprovedMinimalReceiverSha256,
        $ExpectedApprovedWinFormsScriptSha256, $ExpectedApprovedWinFormsHostSha256,
        $ExpectedApprovedFixtureSha256, $ExpectedApprovedRunnerProvenanceSha256,
        $ExpectedApprovedMachineContextSha256
    )
    if ($expectedValues[0] -notmatch '^[0-9a-f]{40}$' -or $expectedValues[1] -notmatch '^[0-9a-f]{40}$' -or
        @($expectedValues[2..10] | Where-Object { $_ -notmatch '^[0-9a-f]{64}$' }).Count -ne 0) {
        throw 'WP4B owner approval values are incomplete or malformed'
    }
    if ($approvedPlan.schema_version -ne 2 -or $approvedPlan.execution_contract -cne 'lean-native-playback-wp4b-execution-v1' -or
        $approvedPlan.status -cne 'PREPARED_NOT_AUTHORIZED' -or $approvedPlan.physical_execution -cne 'NOT_AUTHORIZED' -or
        $approvedPlan.mode -cne 'PreflightOnly' -or $approvedPlan.profile -cne 'PlaybackCoreLifecycleV4' -or
        $approvedPlan.source.revision -cne $ExpectedApprovedSourceRevision -or
        $approvedPlan.source.tree -cne $ExpectedApprovedSourceTree -or
        $approvedPlan.source.cargo_lock_sha256 -cne $ExpectedApprovedCargoLockSha256 -or
        $approvedPlan.build.manifest_sha256 -cne $ExpectedApprovedManifestSha256 -or
        $approvedPlan.build.sender_binary_sha256 -cne $ExpectedApprovedSenderSha256 -or
        $approvedPlan.build.minimal_receiver_sha256 -cne $ExpectedApprovedMinimalReceiverSha256 -or
        $approvedPlan.build.artifacts.winforms_sink_script_sha256 -cne $ExpectedApprovedWinFormsScriptSha256 -or
        $approvedPlan.build.artifacts.winforms_host_executable_path -ine $ExpectedApprovedWinFormsHostPath -or
        $approvedPlan.build.artifacts.winforms_host_executable_sha256 -cne $ExpectedApprovedWinFormsHostSha256 -or
        $approvedPlan.build.artifacts.fixture_sha256 -cne $ExpectedApprovedFixtureSha256 -or
        $approvedPlan.build.wp4b_runner_provenance_sha256 -cne $ExpectedApprovedRunnerProvenanceSha256 -or
        $approvedPlan.machine_context_sha256 -cne $ExpectedApprovedMachineContextSha256 -or
        $approvedPlan.approved_row_order.Count -ne 32 -or $approvedPlan.scheduled_rows.Count -ne 32 -or
        $approvedPlan.preflights.planned_rows -ne 32 -or $approvedPlan.preflights.passed_rows -ne 32 -or
        $approvedPlan.preflights.results.Count -ne 32 -or $approvedPlan.integration_checkpoint -cne 'safety-canonical-single' -or
        $approvedPlan.execution_root_must_be_fresh -ne $true) {
        throw 'WP4B owner-approved plan does not match all independently supplied exact bindings'
    }
    if ($ExpectedApprovedWinFormsHostPath -ine (Get-Command pwsh.exe -ErrorAction Stop).Source -or
        (Get-Wp4bSha256 $ExpectedApprovedWinFormsHostPath) -cne $ExpectedApprovedWinFormsHostSha256) {
        throw 'WP4B exact current PowerShell host executable path/hash mismatch'
    }
    $provenance = Get-Wp4bProvenanceBindings -RepositoryRoot $root
    if ($provenance.sha256 -cne $ExpectedApprovedRunnerProvenanceSha256) { throw 'WP4B exact runner/probe/analyzer/fixture provenance bundle mismatch' }
    $machine = Get-Wp4bMachineContext
    $machine.receiver_pid = 'NOT_RUN'; $machine.receiver_hwnd = 'NOT_RUN'; $machine.receiver_thread_hkl = 'NOT_RUN'; $machine.ime_composition_state = 'NOT_RUN'
    if ((Get-Wp4bMachineContextHash $machine) -cne $ExpectedApprovedMachineContextSha256) {
        throw 'WP4B exact current machine UUID/boot/session/desktop/QPC/AC/power-scheme binding mismatch'
    }
    $local = Get-PlaybackCoreLifecycleLocalRunnerIdentity -RunnerRoot $root -ProfileVersion 4 -ExpectedRemoteTip $ExpectedApprovedSourceRevision
    if ($local.tree -cne $ExpectedApprovedSourceTree -or -not $local.clean) { throw 'WP4B current checkout is not the exact clean source approved for this plan' }
    if ((Get-Wp4bSha256 (Join-Path $root 'Cargo.lock')) -cne $ExpectedApprovedCargoLockSha256) { throw 'WP4B current Cargo.lock digest mismatch' }
    Assert-PlaybackCoreLifecycleManifestIdentity -Manifest $approvedManifest -ExpectedRole Candidate -RepositoryRoot $root | Out-Null
    Assert-ImmutableHarnessManifestIntegrity -Manifest $approvedManifest -ManifestPath $manifestPath | Out-Null
    Assert-PlaybackCoreLifecycleRunnerProvenance -Manifest $approvedManifest -RunnerIdentity $local -RunnerRoot $root | Out-Null

    $rows = @($approvedPlan.scheduled_rows)
    $ids = @($rows | ForEach-Object { [string]$_.row_id })
    if ($ids.Count -ne 32 -or (@($ids | Select-Object -Unique)).Count -ne 32 -or
        ($ids -join '|') -cne (@($approvedPlan.approved_row_order) -join '|') -or
        $ids[0] -cne 'safety-canonical-single' -or
        ((@($rows | Where-Object row_kind -eq 'timing-characterization' | ForEach-Object width)) -join ',') -cne '1,5,15,5,15,1,15,1,5' -or
        @($rows | Where-Object { $_.row_kind -eq 'lifecycle-safety' }).Count -ne 23 -or
        @($rows | Where-Object { $_.receiver -eq 'lean-receive-only-v1' }).Count -ne 9) {
        throw 'WP4B exact 32-row schedule, canonical checkpoint, receiver allocation or counterbalanced width order is invalid'
    }
    for ($index = 0; $index -lt 32; $index++) {
        $preflight = $approvedPlan.preflights.results[$index]
        if ([string]$preflight.row_id -cne $ids[$index] -or $preflight.status -cne 'CASE_PREFLIGHT_ONLY PASS' -or
            [bool]$preflight.receiver_started -or [bool]$preflight.harness_started -or [bool]$preflight.output_created) {
            throw ('WP4B preflight inventory is not exact at row ' + $ids[$index])
        }
        $preflightLog = Assert-Wp4bExternalPath -Path ([string]$preflight.case_output_log) `
            -RepositoryRoot $root -Label ('WP4B preflight log ' + $ids[$index]) -MustExist
        if ((Get-Wp4bSha256 $preflightLog) -cne [string]$preflight.case_output_log_sha256) {
            throw ('WP4B preflight log hash mismatch: ' + $ids[$index])
        }
    }

    [void][IO.Directory]::CreateDirectory($campaignRoot)
    $closeProofRequired = $true
    $campaignReport.status = 'RUNNING'
    $campaignToken = [guid]::NewGuid().ToString('N')
    $approved = @{
        plan = $ExpectedApprovedPlanSha256; source_revision = $ExpectedApprovedSourceRevision
        source_tree = $ExpectedApprovedSourceTree; cargo_lock = $ExpectedApprovedCargoLockSha256
        manifest = $ExpectedApprovedManifestSha256; sender = $ExpectedApprovedSenderSha256
        minimal = $ExpectedApprovedMinimalReceiverSha256; winforms_script = $ExpectedApprovedWinFormsScriptSha256
        winforms_host = $ExpectedApprovedWinFormsHostSha256; fixture = $ExpectedApprovedFixtureSha256
        provenance = $ExpectedApprovedRunnerProvenanceSha256; machine_context = $ExpectedApprovedMachineContextSha256
    }
    $reportScript = Join-Path $PSScriptRoot 'report_lean_playback_wp4b.mjs'
    $caseRunner = Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'
    for ($index = 0; $index -lt $rows.Count; $index++) {
        $row = $rows[$index]
        $caseDirectory = Join-Path $campaignRoot ([string]$row.row_id)
        if (Test-Path -LiteralPath $caseDirectory) { throw ('WP4B duplicate or already-attempted row rejected: ' + $row.row_id) }
        for ($prior = 0; $prior -lt $index; $prior++) {
            $priorExit = Test-Wp4bCompletedRow -ReportScript $reportScript -PlanPath $planPath `
                -PlanSha $ExpectedApprovedPlanSha256 -ManifestPath $manifestPath `
                -ManifestSha $ExpectedApprovedManifestSha256 -ExecutionRoot $campaignRoot -RowId ([string]$rows[$prior].row_id)
            if ($priorExit -ne 0) { throw ('WP4B previous approved row is not strictly finalized: ' + $rows[$prior].row_id) }
        }
        $currentProofIdentity = Get-PlaybackCoreLifecycleLocalRunnerIdentity -RunnerRoot $root -ProfileVersion 4 -ExpectedRemoteTip $ExpectedApprovedSourceRevision
        if ($currentProofIdentity.tree -cne $ExpectedApprovedSourceTree -or -not $currentProofIdentity.clean) {
            throw ('WP4B local source drift before row ' + $row.row_id)
        }
        $remoteProof = $null
        try {
            $remoteProof = Get-PlaybackCoreLifecycleV4RemoteTipProof -RepositoryRoot $root `
                -Branch 'refactor/lean-native-playback-core' -ExpectedTip $ExpectedApprovedSourceRevision
            $remoteProof = Assert-PlaybackCoreLifecycleV4RemoteTipProof -Proof $remoteProof `
                -ExpectedTip $ExpectedApprovedSourceRevision -ExpectedBranch 'refactor/lean-native-playback-core' `
                -Stage 'campaign-admission'
        } catch {
            $remoteProofFailure = $_.Exception.Message
            $stopRoot = Join-Path $campaignRoot 'stop-evidence'
            [void][IO.Directory]::CreateDirectory($stopRoot)
            $rejection = [ordered]@{
                schema = 1
                contract = 'wp4b-remote-proof-rejection-v1'
                stage = 'campaign-admission'
                row_id = [string]$row.row_id
                expected_tip = $ExpectedApprovedSourceRevision
                expected_branch = 'refactor/lean-native-playback-core'
                raw_output = $remoteProof
                rejection = $remoteProofFailure
                observed_utc = [DateTimeOffset]::UtcNow.ToString('O')
            }
            $campaignReport.remote_proofs.Add([pscustomobject]@{
                row_id = [string]$row.row_id; proof = $remoteProof; rejection = $remoteProofFailure
            })
            Write-Wp4bAtomicJson -Path (Join-Path $stopRoot ($row.row_id + '.remote-proof.json')) -Value $rejection
            throw ('WP4B bounded pre-receiver remote proof rejected for ' + $row.row_id + '; no receiver or sender launched: ' + $remoteProofFailure)
        }
        $campaignReport.remote_proofs.Add([pscustomobject]@{ row_id = [string]$row.row_id; proof = $remoteProof })
        $lastAdmittedRowId = [string]$row.row_id
        $processResult = Invoke-Wp4bCaseProcess -Row $row -Plan $approvedPlan -PlanPath $planPath `
            -ManifestPath $manifestPath -ExecutionRoot $campaignRoot -CampaignToken $campaignToken `
            -RemoteProof $remoteProof -Approved $approved -HostPath $ExpectedApprovedWinFormsHostPath
        $continuationExit = Test-Wp4bCompletedRow -ReportScript $reportScript -PlanPath $planPath `
            -PlanSha $ExpectedApprovedPlanSha256 -ManifestPath $manifestPath `
            -ManifestSha $ExpectedApprovedManifestSha256 -ExecutionRoot $campaignRoot -RowId ([string]$row.row_id)
        $analysisPath = Join-Path $caseDirectory 'analysis.json'
        $analysis = if (Test-Path -LiteralPath $analysisPath -PathType Leaf) { Get-Content -LiteralPath $analysisPath -Raw | ConvertFrom-Json } else { $null }
        $analysisStatus = if ($analysis) { [string]$analysis.status } else { 'MISSING' }
        $verdict = Get-Wp4bCampaignVerdict -CaseExitCode ([int]$processResult.case_exit_code) `
            -WrapperTimeout ([bool]$processResult.wrapper_timeout) -ContinuationExitCode $continuationExit `
            -AnalysisStatus $analysisStatus -AnalysisValid ([bool]$(if ($analysis) { $analysis.valid } else { $false }))
        $rowStatus = [string]$verdict.status
        $rowFinalized = [bool]$verdict.finalized
        $qualifiedPass = [bool]$verdict.qualified_pass
        $receiptPath = Join-Path $caseDirectory 'completion-receipt.json'
        $campaignReport.attempted_rows.Add([pscustomobject]@{
            row_id = [string]$row.row_id
            row_index = $index
            row_kind = [string]$row.row_kind
            receiver = [string]$row.receiver
            scenario = [string]$row.scenario
            width = [int]$row.width
            expected_report_status = [string]$row.expected_report_status
            observed_status = $rowStatus
            analysis_status = $analysisStatus
            qualified_pass = $qualifiedPass
            finalized = $rowFinalized
            case_exit_code = [int]$processResult.case_exit_code
            wrapper_timeout = [bool]$processResult.wrapper_timeout
            continuation_exit_code = $continuationExit
            receipt_sha256 = if (Test-Path -LiteralPath $receiptPath -PathType Leaf) { Get-Wp4bSha256 $receiptPath } else { $null }
            analysis_sha256 = if (Test-Path -LiteralPath $analysisPath -PathType Leaf) { Get-Wp4bSha256 $analysisPath } else { $null }
        })
        if (-not $qualifiedPass) {
            throw ('WP4B fail-stop at row ' + $row.row_id + ' status=' + $rowStatus +
                ' analysis=' + $analysisStatus + ' exit=' + $processResult.case_exit_code +
                ' timeout=' + [bool]$processResult.wrapper_timeout + ' continuation=' + $continuationExit)
        }
        Write-Output ('WP4B_ROW_PASS ' + $row.row_id + ' receiver=' + $row.receiver + ' index=' + ($index + 1) + '/32')
    }
    if ($campaignReport.attempted_rows.Count -ne 32 -or
        @($campaignReport.attempted_rows | Where-Object { -not $_.qualified_pass -or -not $_.finalized -or $_.observed_status -cne 'PASS' }).Count -ne 0) {
        throw 'WP4B campaign cannot report PASS while any approved row is unfinalized or unqualified'
    }
    $executionExitCode = 0
    $campaignReport.status = 'PASS'
} catch {
    $campaignReport.status = 'INCOMPLETE'
    $campaignReport.stop_reason = $_.Exception.Message
    if ($campaignRoot -and (Test-Path -LiteralPath $campaignRoot -PathType Container)) {
        $stopDirectory = Join-Path $campaignRoot 'stop-evidence'
        [void][IO.Directory]::CreateDirectory($stopDirectory)
        Write-Wp4bAtomicJson -Path (Join-Path $stopDirectory 'stop.json') -Value ([ordered]@{
            schema = 1
            contract = 'wp4b-fail-stop-evidence-v1'
            status = 'INCOMPLETE'
            source_revision = $ExpectedApprovedSourceRevision
            source_tree = $ExpectedApprovedSourceTree
            plan_sha256 = $ExpectedApprovedPlanSha256
            manifest_sha256 = $ExpectedApprovedManifestSha256
            last_admitted_row_id = $lastAdmittedRowId
            finalized_row_ids = @($campaignReport.attempted_rows | Where-Object { $_.finalized -eq $true } | ForEach-Object { [string]$_.row_id })
            stop_reason = $campaignReport.stop_reason
            observed_utc = [DateTimeOffset]::UtcNow.ToString('O')
        })
    }
    Write-Error -ErrorRecord $_ -ErrorAction Continue
} finally {
    if ($closeProofRequired -and $approvedPlan) {
        $closeProofOutput = $null
        try {
            $closeProofOutput = Get-PlaybackCoreLifecycleV4RemoteTipProof -RepositoryRoot $root `
                -Branch 'refactor/lean-native-playback-core' -ExpectedTip $ExpectedApprovedSourceRevision
            $campaignReport.campaign_close_proof = Assert-PlaybackCoreLifecycleV4RemoteTipProof -Proof $closeProofOutput `
                -ExpectedTip $ExpectedApprovedSourceRevision -ExpectedBranch 'refactor/lean-native-playback-core' `
                -Stage 'campaign-close'
        } catch {
            $closeProofFailure = $_.Exception.Message
            $campaignReport.campaign_close_proof = $null
            $campaignReport.campaign_close_proof_rejection = [ordered]@{
                schema = 1
                contract = 'wp4b-remote-proof-rejection-v1'
                stage = 'campaign-close'
                expected_tip = $ExpectedApprovedSourceRevision
                expected_branch = 'refactor/lean-native-playback-core'
                raw_output = $closeProofOutput
                rejection = $closeProofFailure
                observed_utc = [DateTimeOffset]::UtcNow.ToString('O')
            }
            $stopDirectory = Join-Path $campaignRoot 'stop-evidence'
            [void][IO.Directory]::CreateDirectory($stopDirectory)
            Write-Wp4bAtomicJson -Path (Join-Path $stopDirectory 'campaign-close.remote-proof.json') `
                -Value $campaignReport.campaign_close_proof_rejection
            $campaignReport.status = 'INCOMPLETE'
            $campaignReport.stop_reason = if ($campaignReport.stop_reason) {
                $campaignReport.stop_reason + '; campaign-close remote proof rejected: ' + $closeProofFailure
            } else { 'campaign-close remote proof rejected: ' + $closeProofFailure }
            $executionExitCode = 2
        }
        $campaignReport.inventory = @($approvedPlan.approved_row_order | ForEach-Object {
            $id = [string]$_
            $directory = Join-Path $campaignRoot $id
            [ordered]@{
                row_id = $id
                directory_exists = Test-Path -LiteralPath $directory -PathType Container
                observed_status = if ($null -ne ($attempted = @($campaignReport.attempted_rows | Where-Object { [string]$_.row_id -ceq $id } | Select-Object -First 1))) { [string]$attempted.observed_status } else { 'NOT RUN' }
                analysis_status = if ($attempted) { [string]$attempted.analysis_status } else { $null }
                finalized = if ($attempted) { [bool]$attempted.finalized } else { $false }
                qualified_pass = if ($attempted) { [bool]$attempted.qualified_pass } else { $false }
                case_exit_code = if ($attempted) { [int]$attempted.case_exit_code } else { $null }
                wrapper_timeout = if ($attempted) { [bool]$attempted.wrapper_timeout } else { $null }
                continuation_exit_code = if ($attempted) { [int]$attempted.continuation_exit_code } else { $null }
                attempt_sha256 = if (Test-Path -LiteralPath (Join-Path $directory 'attempt.json')) { Get-Wp4bSha256 (Join-Path $directory 'attempt.json') } else { $null }
                analysis_sha256 = if (Test-Path -LiteralPath (Join-Path $directory 'analysis.json')) { Get-Wp4bSha256 (Join-Path $directory 'analysis.json') } else { $null }
                completion_receipt_sha256 = if (Test-Path -LiteralPath (Join-Path $directory 'completion-receipt.json')) { Get-Wp4bSha256 (Join-Path $directory 'completion-receipt.json') } else { $null }
            }
        })
        $campaignReport.completed_utc = [DateTimeOffset]::UtcNow.ToString('O')
        Write-Wp4bAtomicJson -Path (Join-Path $campaignRoot 'campaign-report.json') -Value $campaignReport
    }
}

if ($executionExitCode -ne 0) { exit 2 }
Write-Output ('WP4B_CAMPAIGN_PASS rows=' + $campaignReport.attempted_rows.Count + ' close_proof=' + $campaignReport.campaign_close_proof.status)
exit 0
