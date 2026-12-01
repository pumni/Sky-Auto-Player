param([string]$ArtifactRoot)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$case = Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'
$pwsh = Join-Path $PSHOME 'pwsh.exe'
$temporary = Join-Path ([IO.Path]::GetTempPath()) ('wp1-negative-' + [guid]::NewGuid().ToString('N'))
$output = $temporary
$manifestPath = Join-Path $temporary 'manifest.json'
if ($ArtifactRoot) {
    $manifestPath = Join-Path $ArtifactRoot 'manifest.json'
    $manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
    $output = $manifest.output_root
    if (Test-Path -LiteralPath $output) { throw 'WP1 gate tests require an unused plan output root' }
}
$fixed = @('-QualificationProfile', 'LeanNativePlaybackWp1V1', '-Scenario', 'chord-width-pilot-v1',
    '-Workload', 'chord-width-pilot-v1', '-GameFps', '60', '-PilotChordWidth', '1',
    '-TimingMarginUs', '500', '-TimingObserverForQualification', '-SampleSeconds', '15',
    '-HarnessManifestPath', $manifestPath, '-OutputRoot', $output)

function Assert-Rejected([string[]]$Options, [string]$Message) {
    $result = & $pwsh -NoProfile -File $case @Options 2>&1
    if ($LASTEXITCODE -eq 0 -or ($result -join ' ') -notmatch [regex]::Escape($Message) -or
        (Test-Path -LiteralPath $output)) {
        throw "WP1 expected rejection without outputs: $Message. Actual: $result"
    }
}
$row = @('-Wp1Row', 'w1-p1-WinForms')
Assert-Rejected ($fixed + $row) 'requires scoped owner approval'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-OwnerApprovedReceiveOnlyRun')) 'cannot be combined'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-HistoricalSourceAllowed')) 'unexpected options'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-QpcReadCountingEvidenceOnly')) 'unexpected options'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-HarnessPath', 'arbitrary.exe')) 'unexpected options'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-CpuContention')) 'quiet-only'
Assert-Rejected ($fixed + $row + @('-PreflightOnly', '-HolStallUs', '10')) 'no HOL overrides'
Assert-Rejected ($fixed + $row + @('-ConfirmedImeState', 'composition', '-OwnerApprovedReceiveOnlyRun')) 'non-composition'
if ($ArtifactRoot) {
    $planPath = Join-Path $ArtifactRoot 'plan.json'
    $approved = @('-ConfirmedImeState', 'non-composition', '-OwnerApprovedReceiveOnlyRun',
        '-ApprovedPreflightPlanPath', $planPath, '-ExpectedApprovedSourceRevision', $manifest.source.revision,
        '-ExpectedApprovedSourceTree', $manifest.source.tree,
        '-ExpectedApprovedManifestSha256', (Get-FileHash $manifestPath).Hash.ToLowerInvariant(),
        '-ExpectedApprovedBinarySha256', $manifest.sender.sha256,
        '-ExpectedApprovedMinimalReceiverSha256', $manifest.minimal.sha256,
        '-ExpectedApprovedWinFormsScriptSha256', $manifest.files.'scripts/native_acceptance_sink.ps1',
        '-ExpectedApprovedWinFormsHostSha256', $manifest.winforms_host.sha256,
        '-ExpectedApprovedPreflightPlanSha256', (Get-FileHash $planPath).Hash.ToLowerInvariant())
    Assert-Rejected ($fixed + @('-PreflightOnly', '-Wp1Row', 'w5-p1-Minimal')) 'mismatched width'
    Assert-Rejected ($fixed + @('-PreflightOnly', '-Wp1Row', 'arbitrary')) 'unknown row'
    for ($i = 6; $i -lt $approved.Count; $i += 2) {
        $modified = [string[]]$approved.Clone()
        $modified[$i] = '0' * $modified[$i].Length
        Assert-Rejected ($fixed + $row + $modified) 'independently supplied approval'
    }
    # Complete approved inputs for a later row still cannot spawn anything before row 1.
    Assert-Rejected ($fixed + @('-Wp1Row', 'w1-p1-Minimal') + $approved) 'prior row missing'
}
# Test the same classification used by both live admission samples.
. (Join-Path $PSScriptRoot 'lean_playback_wp1.ps1')
function Assert-ReceiverFailures([hashtable]$Observation, [bool]$Minimal, [bool]$Exited, [string[]]$Expected) {
    $actual = @(Get-Wp1ReceiverGateFailures $Observation 123 456 $Minimal $Exited)
    if (($actual -join ',') -cne ($Expected -join ',')) {
        throw "WP1 receiver gate expected [$($Expected -join ',')] but got [$($actual -join ',')]"
    }
}
$good = @{ ForegroundHwnd = 123; OwnerPid = 456; ThreadId = 789; WindowClass = 'WindowsForms10.Window'; Layout = '04090409' }
Assert-ReceiverFailures $good $false $false @()
$sample = $good.Clone(); $sample.ForegroundHwnd = 0
Assert-ReceiverFailures $sample $false $false @('receiver_not_foreground')
$sample = $good.Clone(); $sample.Layout = '042a042a'
Assert-ReceiverFailures $sample $false $false @('receiver_hkl_not_eng_us')
$sample = $good.Clone(); $sample.Layout = '00000409'
Assert-ReceiverFailures $sample $false $false @('receiver_hkl_not_eng_us')
$sample = $good.Clone(); $sample.Layout = ''
Assert-ReceiverFailures $sample $false $false @('receiver_hkl_not_eng_us')
$sample = $good.Clone(); $sample.OwnerPid = 999
Assert-ReceiverFailures $sample $false $false @('receiver_window_owner_mismatch')
$sample = $good.Clone(); $sample.ThreadId = 0; $sample.Layout = ''; $sample.ForegroundHwnd = 999
Assert-ReceiverFailures $sample $false $false @('receiver_window_owner_mismatch', 'receiver_not_foreground', 'receiver_hkl_not_eng_us')
Assert-ReceiverFailures $good $false $true @('receiver_exited')
Assert-ReceiverFailures $good $true $false @('receiver_window_class_mismatch')
$minimal = $good.Clone(); $minimal.WindowClass = 'Sky Auto Player Minimal ReceiveOnly V1'
Assert-ReceiverFailures $minimal $true $false @()
$minimal.Layout = '0409040c'
Assert-ReceiverFailures $minimal $true $false @('receiver_hkl_not_eng_us')

# Exercise the same bounded child-process helper used for live upstream proofs.
# The fake executable is a disposable local process; no network or receiver runs.
$remoteTestRoot = Join-Path ([IO.Path]::GetTempPath()) ('wp1-remote-proof-' + [guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($remoteTestRoot)
$fakeGit = Join-Path $remoteTestRoot 'fake-git.ps1'
@'
if ($env:GIT_TERMINAL_PROMPT -ne '0' -or $env:GCM_INTERACTIVE -ne 'Never' -or $env:SSH_ASKPASS_REQUIRE -ne 'never') {
    [Console]::Error.WriteLine('interactive prompt policy missing')
    exit 91
}
if ($env:WP1_FAKE_GIT_MODE -eq 'timeout') { Start-Sleep -Seconds 10; exit 0 }
if ($env:WP1_FAKE_GIT_MODE -eq 'failure') { [Console]::Error.WriteLine('synthetic remote failure'); exit 17 }
if ($env:WP1_FAKE_GIT_MODE -eq 'inherited_pipe') {
    $childInfo = [Diagnostics.ProcessStartInfo]::new($PSHOME + '\pwsh.exe')
    $childInfo.UseShellExecute = $false
    $childInfo.CreateNoWindow = $true
    foreach ($argument in @('-NoProfile', '-Command', 'Start-Sleep -Milliseconds 5000')) {
        $childInfo.ArgumentList.Add($argument)
    }
    $null = [Diagnostics.Process]::Start($childInfo)
}
[Console]::Out.WriteLine($env:WP1_FAKE_GIT_TIP + "`trefs/heads/refactor/lean-native-playback-core")
'@ | Set-Content -LiteralPath $fakeGit -Encoding utf8
$env:WP1_FAKE_GIT_TIP = 'a' * 40
$env:WP1_FAKE_GIT_MODE = 'success'
try {
    $proof = Get-Wp1RemoteTipProof -ExpectedRevision $env:WP1_FAKE_GIT_TIP `
        -GitExecutable $pwsh -GitPrefixArguments @('-NoProfile', '-File', $fakeGit) -TimeoutMilliseconds 3000
    if ($proof.status -cne 'VERIFIED' -or $proof.observed_tip -cne $env:WP1_FAKE_GIT_TIP -or
        $proof.contract -cne 'wp1-upstream-tip-proof-v1' -or -not $proof.started_utc -or -not $proof.completed_utc) {
        throw "WP1 bounded live-proof success mismatch: $($proof | ConvertTo-Json -Compress)"
    }
    $launchMarker = Join-Path $remoteTestRoot 'receiver-launched.txt'
    $fakeReceiverLaunch = { [IO.File]::WriteAllText($launchMarker, 'launched') }
    $badProof = [ordered]@{
        contract = 'wp1-upstream-tip-proof-v1'; status = 'INCOMPLETE'
        expected_tip = 'a' * 40; observed_tip = $null; timeout_ms = 30000
        started_utc = [DateTimeOffset]::UtcNow.ToString('o')
        completed_utc = [DateTimeOffset]::UtcNow.ToString('o'); failure = 'git_timeout'
    }
    $admissionRejected = $false
    try {
        Assert-Wp1RemoteTipProof -Proof $badProof -ExpectedRevision ('a' * 40)
        & $fakeReceiverLaunch
    } catch {
        $admissionRejected = $_.Exception.Message -match 'WP1 upstream admission proof failed'
    }
    if (-not $admissionRejected -or (Test-Path -LiteralPath $launchMarker)) {
        throw 'WP1 rejected upstream proof did not prevent receiver launch'
    }
    $caseSource = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'lean_playback_wp1.ps1') -Raw
    $priorRowGatePosition = $caseSource.IndexOf('scripts/report_lean_playback_wp1.mjs'') continuation', [StringComparison]::Ordinal)
    $proofQueryPosition = $caseSource.IndexOf('$remoteProof = Get-Wp1RemoteTipProof', [StringComparison]::Ordinal)
    $proofGatePosition = $caseSource.IndexOf('Assert-Wp1RemoteTipProof -Proof $remoteProof', [StringComparison]::Ordinal)
    $receiverLaunchPosition = $caseSource.IndexOf('$process = Start-Wp1Receiver', [StringComparison]::Ordinal)
    if ($priorRowGatePosition -lt 0 -or $priorRowGatePosition -ge $proofQueryPosition -or
        $proofQueryPosition -lt 0 -or $proofGatePosition -le $proofQueryPosition -or
        $receiverLaunchPosition -le $proofGatePosition -or
        ([regex]::Matches($caseSource, '\$remoteProof = Get-Wp1RemoteTipProof')).Count -ne 1) {
        throw 'WP1 case runner must validate exactly one live upstream proof before the first receiver launch'
    }
    $env:WP1_FAKE_GIT_TIP = 'b' * 40
    $mismatch = Get-Wp1RemoteTipProof -ExpectedRevision ('a' * 40) `
        -GitExecutable $pwsh -GitPrefixArguments @('-NoProfile', '-File', $fakeGit) -TimeoutMilliseconds 3000
    if ($mismatch.status -cne 'INCOMPLETE' -or $mismatch.failure -cne 'remote_tip_mismatch') {
        throw "WP1 mismatched remote tip was not rejected: $($mismatch | ConvertTo-Json -Compress)"
    }
    $env:WP1_FAKE_GIT_MODE = 'failure'
    $failure = Get-Wp1RemoteTipProof -ExpectedRevision ('a' * 40) `
        -GitExecutable $pwsh -GitPrefixArguments @('-NoProfile', '-File', $fakeGit) -TimeoutMilliseconds 3000
    if ($failure.status -cne 'INCOMPLETE' -or $failure.failure -cne 'git_exit_nonzero') {
        throw "WP1 remote subprocess failure was not explicit: $($failure | ConvertTo-Json -Compress)"
    }
    $env:WP1_FAKE_GIT_MODE = 'timeout'
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $timeout = Get-Wp1RemoteTipProof -ExpectedRevision ('a' * 40) `
        -GitExecutable $pwsh -GitPrefixArguments @('-NoProfile', '-File', $fakeGit) -TimeoutMilliseconds 200
    if ($timeout.status -cne 'INCOMPLETE' -or $timeout.failure -cne 'git_timeout' -or $timer.ElapsedMilliseconds -gt 4000) {
        throw "WP1 Git timeout was not bounded: elapsed=$($timer.ElapsedMilliseconds) proof=$($timeout | ConvertTo-Json -Compress)"
    }
    $env:WP1_FAKE_GIT_MODE = 'inherited_pipe'
    $timer.Restart()
    $pipeTimeout = Get-Wp1RemoteTipProof -ExpectedRevision ('a' * 40) `
        -GitExecutable $pwsh -GitPrefixArguments @('-NoProfile', '-File', $fakeGit) -TimeoutMilliseconds 1000
    if ($pipeTimeout.status -cne 'INCOMPLETE' -or $pipeTimeout.failure -cne 'git_pipe_drain_timeout' -or
        $timer.ElapsedMilliseconds -gt 2000) {
        throw "WP1 inherited-pipe drain was not bounded: elapsed=$($timer.ElapsedMilliseconds) proof=$($pipeTimeout | ConvertTo-Json -Compress)"
    }
} finally {
    Remove-Item Env:WP1_FAKE_GIT_TIP -ErrorAction SilentlyContinue
    Remove-Item Env:WP1_FAKE_GIT_MODE -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $remoteTestRoot -Recurse -Force
}

# The observing wrapper must record the synthetic child exit and any wrapper
# timeout separately, without terminating the child's cleanup path.
$observerTestRoot = Join-Path ([IO.Path]::GetTempPath()) ('wp1-case-observer-' + [guid]::NewGuid().ToString('N'))
$observerRunDirectory = Join-Path $observerTestRoot 'row'
[void][IO.Directory]::CreateDirectory($observerRunDirectory)
$caseScript = @'
$runDirectory = [IO.Path]::GetFullPath([string]$args[0])
$process = [Diagnostics.Process]::GetCurrentProcess()
$startFiletime = [string]$process.StartTime.ToUniversalTime().ToFileTimeUtc()
$attempt = [ordered]@{
    id = 'w1-p1-Minimal'; run_id = ('a' * 32) -join ''
    plan_sha256 = ('a' * 64) -join ''; manifest_sha256 = ('b' * 64) -join ''
    case_process_id = $PID; case_process_start_filetime = $startFiletime
}
[IO.File]::WriteAllText((Join-Path $runDirectory 'attempt.json'), ($attempt | ConvertTo-Json -Compress))
[IO.File]::WriteAllText((Join-Path $runDirectory 'analysis.json'), '{"valid":true}')
[IO.File]::WriteAllText((Join-Path $runDirectory 'evidence.dat'), 'synthetic raw evidence')
Start-Sleep -Milliseconds 300
[IO.File]::WriteAllText((Join-Path $runDirectory 'cleanup-finished.txt'), 'case cleanup completed')
'@
$caseInfo = [Diagnostics.ProcessStartInfo]::new($pwsh)
$caseInfo.UseShellExecute = $false
$caseInfo.CreateNoWindow = $true
foreach ($argument in @('-NoProfile', '-CommandWithArgs', $caseScript, $observerRunDirectory)) { $caseInfo.ArgumentList.Add($argument) }
try {
    $observed = Invoke-Wp1ObservedProcess -StartInfo $caseInfo -RunDirectory $observerRunDirectory `
        -RowId 'w1-p1-Minimal' -WrapperTimeoutMilliseconds 5000
    if ($observed.exit_code -ne 0 -or $observed.wrapper_timeout) { throw 'WP1 normal observed case result mismatch' }
    $receiptPath = Join-Path $observerRunDirectory 'completion-receipt.json'
    if (-not (Test-Path -LiteralPath $receiptPath -PathType Leaf)) { throw 'WP1 observed completion receipt missing' }
    $receipt = Get-Content -LiteralPath $receiptPath -Raw | ConvertFrom-Json
    if ($receipt.contract -cne 'wp1-observed-outer-case-exit-v1' -or $receipt.case_exit_code -ne 0 -or
        $receipt.wrapper_timeout -ne $false -or $receipt.wrapper_timeout_ms -ne 5000 -or
        $receipt.row_id -cne 'w1-p1-Minimal' -or $receipt.run_id -cne 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' -or
        $receipt.analysis_sha256 -notmatch '^[a-f0-9]{64}$' -or
        $receipt.raw_sha256.'attempt.json' -notmatch '^[a-f0-9]{64}$' -or
        $receipt.raw_sha256.'evidence.dat' -notmatch '^[a-f0-9]{64}$' -or
        $receipt.raw_sha256.'cleanup-finished.txt' -notmatch '^[a-f0-9]{64}$') {
        throw "WP1 observed completion receipt fields were invalid: $($receipt | ConvertTo-Json -Compress)"
    }

    $timeoutRunDirectory = Join-Path $observerTestRoot 'timeout-row'
    [void][IO.Directory]::CreateDirectory($timeoutRunDirectory)
    $timeoutInfo = [Diagnostics.ProcessStartInfo]::new($pwsh)
    $timeoutInfo.UseShellExecute = $false
    $timeoutInfo.CreateNoWindow = $true
    foreach ($argument in @('-NoProfile', '-CommandWithArgs', $caseScript, $timeoutRunDirectory)) { $timeoutInfo.ArgumentList.Add($argument) }
    $timed = Invoke-Wp1ObservedProcess -StartInfo $timeoutInfo -RunDirectory $timeoutRunDirectory `
        -RowId 'w1-p1-Minimal' -WrapperTimeoutMilliseconds 1
    $timedReceipt = Get-Content -LiteralPath (Join-Path $timeoutRunDirectory 'completion-receipt.json') -Raw | ConvertFrom-Json
    if ($timed.exit_code -ne 0 -or -not $timed.wrapper_timeout -or $timedReceipt.wrapper_timeout -ne $true -or
        $timedReceipt.case_exit_code -ne 0 -or -not (Test-Path -LiteralPath (Join-Path $timeoutRunDirectory 'cleanup-finished.txt'))) {
        throw 'WP1 wrapper timeout did not remain separate from the observed cleanup and exit'
    }
} finally {
    Remove-Item -LiteralPath $observerTestRoot -Recurse -Force
}
Write-Output 'LeanNativePlaybackWp1V1 negative case gates and receiver admission PASS'
