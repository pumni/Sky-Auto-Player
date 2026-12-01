# Dot-sourced by the existing case authority and the nonphysical preparer.
$Wp1Profile = 'LeanNativePlaybackWp1V1'
$Wp1Branch = 'refactor/lean-native-playback-core'
$Wp1Baseline = '0efe856d28e624853a96b83b4f0fb2b9bbc60027'
$Wp1Lock = 'a30234510d815f56e1ca49c9168e14e3189166b9c401216c10e288a1f145e3ca'
$Wp1Target = 'x86_64-pc-windows-msvc'
$Wp1Files = @(
    'Cargo.lock', 'rust-toolchain.toml',
    'scripts/run_native_acceptance_case.ps1', 'scripts/native_acceptance_sink.ps1',
    'scripts/lean_playback_wp1.ps1', 'scripts/prepare_lean_playback_wp1_v1.ps1',
    'scripts/dispatch_harness_manifest.psm1', 'scripts/dispatch_qualification_profiles.psm1',
    'scripts/dispatch_qualification_report.psm1', 'scripts/analyze_chord_reception.mjs',
    'scripts/lean_receive_only_v1.mjs', 'scripts/report_lean_playback_wp1.mjs'
)

function Get-Wp1Git {
    $result = & git -C $root @args
    if ($LASTEXITCODE -ne 0) { throw 'WP1 Git identity query failed' }
    ($result -join "`n").Trim()
}

function Get-Wp1Source {
    $revision = Get-Wp1Git rev-parse HEAD
    $tree = Get-Wp1Git rev-parse 'HEAD^{tree}'
    if ((Get-Wp1Git branch --show-current) -cne $Wp1Branch -or
        (Get-Wp1Git remote get-url origin) -cnotmatch '^(https://github\.com/|git@github\.com:)pumni/Sky-Auto-Player(?:\.git)?$' -or
        (Get-Wp1Git status --porcelain --untracked-files=all)) {
        throw 'WP1 requires the clean local branch identity'
    }
    [void](Get-Wp1Git merge-base --is-ancestor $Wp1Baseline $revision)
    $cargo = (& cargo --version)
    if ($LASTEXITCODE -ne 0 -or $cargo -cnotmatch '^cargo 1\.99\.1 \([0-9a-f]+ \d{4}-\d{2}-\d{2}\)$' -or
        (Get-Wp1Hash (Join-Path $root 'Cargo.lock')) -cne $Wp1Lock) {
        throw 'WP1 toolchain or frozen lock mismatch'
    }
    $rustc = (& rustc --version)
    if ($LASTEXITCODE -ne 0 -or $rustc -cnotmatch '^rustc 1\.99\.1 \([0-9a-f]+ \d{4}-\d{2}-\d{2}\)$' -or
        @(Get-ChildItem Env: | Where-Object Name -Match '^(RUSTFLAGS|RUSTC.*|RUSTUP_TOOLCHAIN|CARGO_PROFILE_.*|CARGO_ENCODED_RUSTFLAGS|CARGO_BUILD_(RUSTFLAGS|RUSTC.*)|CARGO_TARGET_.*_(RUSTFLAGS|LINKER))$').Count) {
        throw 'WP1 requires the pinned Rust compiler with no environment build overrides'
    }
    [ordered]@{ revision = $revision; tree = $tree; cargo = $cargo; rustc = $rustc; lock = $Wp1Lock }
}

function Get-Wp1RemoteTipProof {
    param(
        [Parameter(Mandatory)][string]$ExpectedRevision,
        [string]$GitExecutable = (Get-Command git -CommandType Application).Source,
        [string[]]$GitPrefixArguments = @(),
        [ValidateRange(1, 30000)][int]$TimeoutMilliseconds = 30000
    )

    $startedUtc = [DateTimeOffset]::UtcNow.ToString('o')
    $process = $null
    $stdoutTask = $null
    $stderrTask = $null
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $observedRevision = $null
    $failure = $null
    try {
        $info = [Diagnostics.ProcessStartInfo]::new($GitExecutable)
        $info.UseShellExecute = $false
        $info.CreateNoWindow = $true
        $info.RedirectStandardOutput = $true
        $info.RedirectStandardError = $true
        $info.Environment['GIT_TERMINAL_PROMPT'] = '0'
        $info.Environment['GCM_INTERACTIVE'] = 'Never'
        $info.Environment['SSH_ASKPASS_REQUIRE'] = 'never'
        $info.Environment['GIT_SSH_COMMAND'] = 'ssh -o BatchMode=yes'
        $info.Environment.Remove('GIT_ASKPASS')
        $info.Environment.Remove('SSH_ASKPASS')
        foreach ($argument in $GitPrefixArguments) { $info.ArgumentList.Add($argument) }
        foreach ($argument in @('-C', $root, '-c', 'core.askpass=', '-c', 'credential.helper=',
            '-c', 'credential.interactive=never', '-c', 'core.sshCommand=ssh -o BatchMode=yes',
            'ls-remote', '--exit-code', 'origin', "refs/heads/$Wp1Branch")) {
            $info.ArgumentList.Add($argument)
        }
        $process = [Diagnostics.Process]::new()
        $process.StartInfo = $info
        if (-not $process.Start()) { throw 'git_start_failed' }
        # Drain both pipes asynchronously while the bounded wait is in progress.
        $stdoutTask = $process.StandardOutput.ReadToEndAsync()
        $stderrTask = $process.StandardError.ReadToEndAsync()
        $remaining = [Math]::Max(0, $TimeoutMilliseconds - [int]$timer.ElapsedMilliseconds)
        if (-not $process.WaitForExit($remaining)) {
            $failure = 'git_timeout'
            try { $process.Kill() } catch { $failure = 'git_kill_failed' }
            try { $process.StandardOutput.Close() } catch { }
            try { $process.StandardError.Close() } catch { }
        } else {
            $remaining = [Math]::Max(0, $TimeoutMilliseconds - [int]$timer.ElapsedMilliseconds)
            if ($remaining -le 0) {
                $failure = 'git_pipe_drain_timeout'
                try { $process.StandardOutput.Close() } catch { }
                try { $process.StandardError.Close() } catch { }
            } else {
                $drainTasks = [Threading.Tasks.Task[]]::new(2)
                $drainTasks[0] = $stdoutTask
                $drainTasks[1] = $stderrTask
                try {
                    $drained = [Threading.Tasks.Task]::WaitAll($drainTasks, $remaining)
                } catch {
                    $drained = $false
                    $failure = 'git_pipe_drain_failed'
                }
                if (-not $drained) {
                    if (-not $failure) { $failure = 'git_pipe_drain_timeout' }
                    try { $process.StandardOutput.Close() } catch { }
                    try { $process.StandardError.Close() } catch { }
                } else {
                    try {
                        $stdout = $stdoutTask.GetAwaiter().GetResult()
                        $stderr = $stderrTask.GetAwaiter().GetResult()
                    } catch {
                        $failure = 'git_pipe_drain_failed'
                    }
                    if (-not $failure -and $process.ExitCode -ne 0) {
                        $failure = 'git_exit_nonzero'
                    } elseif (-not $failure) {
                        $lines = @($stdout -split "`r?`n" | Where-Object { $_.Length -gt 0 })
                        if ($lines.Count -ne 1 -or $lines[0] -notmatch '^([0-9a-f]{40,64})\s+refs/heads/refactor/lean-native-playback-core$') {
                            $failure = 'git_response_invalid'
                        } else {
                            $observedRevision = $Matches[1]
                            if ($observedRevision -cne $ExpectedRevision) { $failure = 'remote_tip_mismatch' }
                        }
                    }
                }
            }
            [void]$stderr # Read deliberately, but never persist credential/helper diagnostics.
        }
    } catch {
        if (-not $failure) { $failure = 'git_start_or_read_failed' }
    } finally {
        if ($process) { $process.Dispose() }
    }

    [ordered]@{
        contract = 'wp1-upstream-tip-proof-v1'
        expected_tip = $ExpectedRevision
        observed_tip = $observedRevision
        started_utc = $startedUtc
        completed_utc = [DateTimeOffset]::UtcNow.ToString('o')
        timeout_ms = $TimeoutMilliseconds
        status = if ($failure) { 'INCOMPLETE' } else { 'VERIFIED' }
        failure = $failure
    }
}

function Assert-Wp1RemoteTipProof {
    param(
        [Parameter(Mandatory)]$Proof,
        [Parameter(Mandatory)][string]$ExpectedRevision
    )

    if ($Proof.status -cne 'VERIFIED' -or $Proof.contract -cne 'wp1-upstream-tip-proof-v1' -or
        $Proof.expected_tip -cne $ExpectedRevision -or $Proof.observed_tip -cne $ExpectedRevision -or
        $Proof.timeout_ms -ne 30000 -or -not $Proof.started_utc -or -not $Proof.completed_utc) {
        throw ('WP1 upstream admission proof failed: ' + ($Proof | ConvertTo-Json -Compress))
    }
}

function Invoke-Wp1ObservedProcess {
    param(
        [Parameter(Mandatory)][Diagnostics.ProcessStartInfo]$StartInfo,
        [Parameter(Mandatory)][string]$RunDirectory,
        [Parameter(Mandatory)][string]$RowId,
        [ValidateRange(1, 900000)][int]$WrapperTimeoutMilliseconds = 900000
    )

    $observerStarted = [DateTimeOffset]::UtcNow.ToString('o')
    $process = [Diagnostics.Process]::Start($StartInfo)
    if (-not $process) { throw 'WP1 case process could not be started' }
    $processStartFiletime = $process.StartTime.ToUniversalTime().ToFileTimeUtc()
    $wrapperTimeout = -not $process.WaitForExit($WrapperTimeoutMilliseconds)
    if ($wrapperTimeout) {
        # This is a timeout marker, not a hard process deadline. Preserve the
        # cleanup path and keep observing until the case process actually
        # terminates; completion receipt creation is deferred until then.
        Write-Warning 'WP1 wrapper wait ceiling elapsed; awaiting case exit without terminating its cleanup path.'
        $process.WaitForExit()
    } else {
        $process.WaitForExit()
    }
    $exitCode = $process.ExitCode
    $observedExitUtc = [DateTimeOffset]::UtcNow.ToString('o')
    $receiptPath = Join-Path $RunDirectory 'completion-receipt.json'
    $attemptPath = Join-Path $RunDirectory 'attempt.json'
    if (Test-Path -LiteralPath $attemptPath -PathType Leaf) {
        $attempt = Get-Content -Raw -LiteralPath $attemptPath | ConvertFrom-Json
        if ($attempt.id -cne $RowId -or [int]$attempt.case_process_id -ne $process.Id -or
            [string]$attempt.case_process_start_filetime -cne [string]$processStartFiletime -or
            $attempt.run_id -notmatch '^[a-f0-9]{32}$' -or $attempt.plan_sha256 -notmatch '^[a-f0-9]{64}$' -or
            $attempt.manifest_sha256 -notmatch '^[a-f0-9]{64}$') {
            throw ("WP1 observed process identity does not match the case attempt (row={0}/{1}, pid={2}/{3}, start={4}/{5}, run_id_valid={6}, plan_valid={7}, manifest_valid={8})" -f `
                $attempt.id, $RowId, $attempt.case_process_id, $process.Id,
                $attempt.case_process_start_filetime, $processStartFiletime,
                ($attempt.run_id -match '^[a-f0-9]{32}$'), ($attempt.plan_sha256 -match '^[a-f0-9]{64}$'),
                ($attempt.manifest_sha256 -match '^[a-f0-9]{64}$'))
        }
        $analysisPath = Join-Path $RunDirectory 'analysis.json'
        $rawHashes = [ordered]@{}
        foreach ($file in Get-ChildItem -LiteralPath $RunDirectory -File -Recurse | Sort-Object FullName) {
            $relative = [IO.Path]::GetRelativePath($RunDirectory, $file.FullName).Replace('\', '/')
            if ($relative -in @('analysis.json', 'completion-receipt.json')) { continue }
            $rawHashes[$relative] = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        }
        $analysisHash = if (Test-Path -LiteralPath $analysisPath -PathType Leaf) {
            (Get-FileHash -LiteralPath $analysisPath -Algorithm SHA256).Hash.ToLowerInvariant()
        } else { $null }
        $receipt = [ordered]@{
            schema = 1
            contract = 'wp1-observed-outer-case-exit-v1'
            row_id = $RowId
            run_id = $attempt.run_id
            plan_sha256 = $attempt.plan_sha256
            manifest_sha256 = $attempt.manifest_sha256
            case_process_id = $process.Id
            case_process_start_filetime = [string]$processStartFiletime
            observer_started_utc = $observerStarted
            observed_exit_utc = $observedExitUtc
            wrapper_timeout = [bool]$wrapperTimeout
            wrapper_timeout_ms = $WrapperTimeoutMilliseconds
            case_exit_code = [int]$exitCode
            analysis_sha256 = $analysisHash
            raw_sha256 = $rawHashes
        }
        $temporary = $receiptPath + '.' + [guid]::NewGuid().ToString('N') + '.tmp'
        [IO.File]::WriteAllText($temporary, ($receipt | ConvertTo-Json -Depth 8) + [Environment]::NewLine, [Text.UTF8Encoding]::new($false))
        [IO.File]::Move($temporary, $receiptPath)
    }
    $process.Dispose()
    [pscustomobject]@{ exit_code = $exitCode; wrapper_timeout = $wrapperTimeout; receipt_path = $receiptPath }
}

function Invoke-Wp1ObservedCase($Manifest) {
    $rows = @(Get-Wp1Rows)
    $row = @($rows | Where-Object id -CEQ $Wp1Row)
    if ($row.Count -ne 1 -or $row[0].width -ne $PilotChordWidth) { throw 'WP1 unknown row or mismatched width' }
    $manifestPath = Get-Wp1External $HarnessManifestPath
    $outputPath = Get-Wp1External $OutputRoot
    $runDirectory = Get-Wp1External (Join-Path $outputPath $row[0].id)
    $info = [Diagnostics.ProcessStartInfo]::new($Manifest.winforms_host.path)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $false
    $info.Environment['SKY_WP1_OBSERVED_INNER'] = '1'
    $arguments = @(
        '-NoProfile', '-File', (Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'),
        '-QualificationProfile', 'LeanNativePlaybackWp1V1',
        '-Scenario', $Scenario, '-Workload', $Workload, '-GameFps', [string]$GameFps,
        '-PilotChordWidth', [string]$PilotChordWidth, '-TimingMarginUs', [string]$TimingMarginUs,
        '-TimingObserverForQualification', '-SampleSeconds', [string]$SampleSeconds,
        '-AdmissionVariant', $AdmissionVariant, '-OwnerApprovedReceiveOnlyRun',
        '-Wp1Row', $row[0].id, '-HarnessManifestPath', $manifestPath, '-OutputRoot', $outputPath,
        '-ApprovedPreflightPlanPath', $ApprovedPreflightPlanPath,
        '-ExpectedApprovedSourceRevision', $ExpectedApprovedSourceRevision,
        '-ExpectedApprovedSourceTree', $ExpectedApprovedSourceTree,
        '-ExpectedApprovedManifestSha256', $ExpectedApprovedManifestSha256,
        '-ExpectedApprovedBinarySha256', $ExpectedApprovedBinarySha256,
        '-ExpectedApprovedMinimalReceiverSha256', $ExpectedApprovedMinimalReceiverSha256,
        '-ExpectedApprovedWinFormsScriptSha256', $ExpectedApprovedWinFormsScriptSha256,
        '-ExpectedApprovedWinFormsHostSha256', $ExpectedApprovedWinFormsHostSha256,
        '-ExpectedApprovedPreflightPlanSha256', $ExpectedApprovedPreflightPlanSha256,
        '-ConfirmedImeState', $ConfirmedImeState
    )
    foreach ($argument in $arguments) { $info.ArgumentList.Add([string]$argument) }
    $observed = Invoke-Wp1ObservedProcess -StartInfo $info -RunDirectory $runDirectory -RowId $row[0].id
    if ($observed.exit_code -ne 0 -or $observed.wrapper_timeout) {
        throw "WP1 observed case failed (exit=$($observed.exit_code), wrapper_timeout=$($observed.wrapper_timeout)); see $($observed.receipt_path)"
    }
}

function Get-Wp1Hash([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-Wp1External([string]$Path) {
    if (-not [IO.Path]::IsPathFullyQualified($Path) -or $Path -notmatch '^[a-z]:[\\/][^:]*$') {
        throw 'WP1 requires an absolute local external path'
    }
    $full = [IO.Path]::GetFullPath($Path)
    $relative = [IO.Path]::GetRelativePath($root, $full)
    if ($relative -eq '.' -or (-not [IO.Path]::IsPathRooted($relative) -and -not $relative.StartsWith('..\'))) {
        throw 'WP1 path must be outside the repository'
    }
    for ($p = $full; $p; $p = Split-Path -Parent $p) {
        if ((Test-Path -LiteralPath $p) -and ((Get-Item -LiteralPath $p -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "WP1 reparse path rejected: $p"
        }
    }
    $full
}

function Get-Wp1Machine {
    if (-not ('Wp1HostContext' -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class Wp1HostContext {
    [StructLayout(LayoutKind.Sequential)]
    private struct PowerStatus {
        public byte AC, Flags, Percent, SystemStatus;
        public uint Remaining, FullLifetime;
    }
    [DllImport("kernel32.dll")]
    private static extern bool GetSystemPowerStatus(out PowerStatus status);
    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")]
    private static extern IntPtr GetThreadDesktop(uint threadId);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool GetUserObjectInformation(IntPtr handle, int index, StringBuilder buffer, int length, out int needed);
    public static string Power() {
        PowerStatus status;
        if (!GetSystemPowerStatus(out status)) return "";
        return status.AC == 1 ? "AC" : status.AC == 0 ? "battery" : "";
    }
    public static string Desktop() {
        var desktop = GetThreadDesktop(GetCurrentThreadId());
        var name = new StringBuilder(128);
        int needed;
        return GetUserObjectInformation(desktop, 2, name, name.Capacity * sizeof(char), out needed) ? name.ToString() : "";
    }
}
"@
    }
    $os = Get-CimInstance Win32_OperatingSystem
    $power = [Wp1HostContext]::Power()
    $desktop = [Wp1HostContext]::Desktop()
    if (-not $power -or -not $desktop) { throw 'WP1 could not bind desktop and AC state' }
    [ordered]@{
        name = [Environment]::MachineName
        uuid = (Get-CimInstance Win32_ComputerSystemProduct).UUID
        build = $os.BuildNumber
        boot = $os.LastBootUpTime.ToUniversalTime().ToString('o')
        session = [Diagnostics.Process]::GetCurrentProcess().SessionId
        desktop = $desktop
        power = $power
        qpc = [Diagnostics.Stopwatch]::Frequency
    }
}

function Get-Wp1Rows {
    Push-Location $root
    try {
        $json = & node --input-type=module -e "import {pairedSessionOrder} from './scripts/lean_receive_only_v1.mjs'; console.log(JSON.stringify(pairedSessionOrder()));"
        if ($LASTEXITCODE -ne 0) { throw 'WP1 canonical schedule unavailable' }
        $json | ConvertFrom-Json
    } finally { Pop-Location }
}

function Test-Wp1Snapshot($expected, $actual) {
    ($expected | ConvertTo-Json -Depth 12 -Compress) -ceq ($actual | ConvertTo-Json -Depth 12 -Compress)
}

function Assert-Wp1Inputs {
    $source = Get-Wp1Source
    if (-not (Test-Wp1Snapshot $manifest.source $source) -or
        -not (Test-Wp1Snapshot $manifest.machine (Get-Wp1Machine)) -or
        $manifest.schema -ne 1 -or $manifest.profile -cne $Wp1Profile -or
        $manifest.build_provenance -cne 'fresh_pinned_dist_build' -or
        $manifest.sender_features -cne 'real-input-acceptance' -or
        $manifest.receiver_features -cne 'test-support' -or $manifest.cargo_profile -cne 'dist' -or $manifest.target -cne $Wp1Target -or
        $manifest.winforms_host.path -ine (Join-Path $PSHOME 'pwsh.exe')) {
        throw 'WP1 manifest source, machine, build or profile mismatch'
    }
    foreach ($file in $Wp1Files) {
        if ((Get-Wp1Hash (Join-Path $root $file)) -cne $manifest.files.$file) {
            throw "WP1 source artifact changed: $file"
        }
    }
    foreach ($artifact in @($manifest.sender, $manifest.minimal, $manifest.winforms_host)) {
        $validPath = Get-Wp1External $artifact.path
        if ($validPath -ine $artifact.path -or $artifact.sha256 -cnotmatch '^[a-f0-9]{64}$' -or
            (Get-Wp1Hash $validPath) -cne $artifact.sha256) { throw 'WP1 executable path/hash mismatch' }
    }
    if ($manifest.sender.path -ine (Join-Path $manifest.artifact_root "target\$Wp1Target\dist\rt-native-acceptance.exe") -or
        $manifest.minimal.path -ine (Join-Path $manifest.artifact_root "target\$Wp1Target\dist\examples\lean-receive-only.exe") -or
        $manifestPath -ine (Join-Path $manifest.artifact_root 'manifest.json') -or
        $outputPath -ine $manifest.output_root -or (Get-Wp1Hash $manifestPath) -cne $manifestHash) {
        throw 'WP1 manifest, evidence or executable path substitution'
    }
}

# Pure classification shared by the live gate and nonphysical tests.
function Get-Wp1ReceiverGateFailures($Observation, [long]$ExpectedHwnd, [uint32]$ExpectedPid, [bool]$Minimal, [bool]$Exited) {
    if ($Exited) { 'receiver_exited' }
    if ($ExpectedHwnd -le 0 -or $ExpectedPid -eq 0 -or $Observation.ThreadId -eq 0 -or $Observation.OwnerPid -ne $ExpectedPid) {
        'receiver_window_owner_mismatch'
    }
    if ($Minimal -and $Observation.WindowClass -cne 'Sky Auto Player Minimal ReceiveOnly V1') {
        'receiver_window_class_mismatch'
    }
    if ($Observation.ForegroundHwnd -ne $ExpectedHwnd -or $Observation.ForegroundHwnd -eq 0) {
        'receiver_not_foreground'
    }
    if ($Observation.Layout -cne '04090409') { 'receiver_hkl_not_eng_us' }
}

function Get-Wp1ReceiverAdmission($Process, [long]$Hwnd, [bool]$Minimal, [string]$Phase) {
    $Process.Refresh()
    $exited = $Process.HasExited
    $observation = [NativeAcceptanceForegroundPermission]::ObserveWp1Window([IntPtr]$Hwnd, [uint32]$Process.Id)
    $failures = @(Get-Wp1ReceiverGateFailures $observation $Hwnd ([uint32]$Process.Id) $Minimal $exited)
    [ordered]@{
        phase = $Phase; expected_hwnd = $Hwnd; expected_pid = $Process.Id
        foreground_hwnd = $observation.ForegroundHwnd; owner_pid = $observation.OwnerPid
        thread_id = $observation.ThreadId; window_class = $observation.WindowClass
        hkl = $observation.Layout; expected_hkl = '04090409'
        process_exited = $exited; failures = $failures
    }
}

function Start-Wp1Receiver([string]$Image, [string[]]$ArgumentList) {
    $info = [Diagnostics.ProcessStartInfo]::new($Image)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    foreach ($argument in $ArgumentList) { $info.ArgumentList.Add($argument) }
    [Diagnostics.Process]::Start($info)
}

function Invoke-Wp1Case {
    if ($HistoricalSourceAllowed -or $QpcReadCountingEvidenceOnly -or $HarnessPath -or
        -not $Wp1Row -or -not $HarnessManifestPath -or -not $OutputRoot) { throw 'WP1 unexpected options or missing row/paths' }
    if (-not $PreflightOnly -and (-not $OwnerApprovedReceiveOnlyRun -or $ConfirmedImeState -cne 'non-composition')) {
        throw 'WP1 requires scoped owner approval and operator confirmation of non-composition'
    }
    $manifestPath = Get-Wp1External $HarnessManifestPath
    $outputPath = Get-Wp1External $OutputRoot
    $manifestHash = Get-Wp1Hash $manifestPath
    $manifest = Get-Content -Raw -LiteralPath $manifestPath | ConvertFrom-Json -DateKind String
    $rows = @(Get-Wp1Rows)
    $row = @($rows | Where-Object id -CEQ $Wp1Row)
    if ($row.Count -ne 1 -or $row[0].width -ne $PilotChordWidth) { throw 'WP1 unknown row or mismatched width' }
    $row = $row[0]
    Assert-Wp1Inputs
    $approval = [ordered]@{
        source = $ExpectedApprovedSourceRevision; tree = $ExpectedApprovedSourceTree
        manifest = $ExpectedApprovedManifestSha256; sender = $ExpectedApprovedBinarySha256
        minimal = $ExpectedApprovedMinimalReceiverSha256; winforms_script = $ExpectedApprovedWinFormsScriptSha256
        winforms_host = $ExpectedApprovedWinFormsHostSha256; plan = $ExpectedApprovedPreflightPlanSha256
    }
    if ($PreflightOnly) {
        if ($ApprovedPreflightPlanPath -or $ConfirmedImeState -or
            @($approval.Values | Where-Object { $_ }).Count -or (Test-Path -LiteralPath $outputPath)) {
            throw 'WP1 preflight requires a fresh output root and no execution approval parameters'
        }
        return [pscustomobject]@{ id = $row.id; status = 'CASE_PREFLIGHT_ONLY PASS'; output_created = $false; receiver_started = $false; harness_started = $false }
    }
    if (-not [Environment]::UserInteractive) { throw 'WP1 requires an interactive receiver desktop' }
    $planPath = Get-Wp1External $ApprovedPreflightPlanPath
    $expected = [ordered]@{
        source = $manifest.source.revision; tree = $manifest.source.tree; manifest = $manifestHash
        sender = $manifest.sender.sha256; minimal = $manifest.minimal.sha256
        winforms_script = $manifest.files.'scripts/native_acceptance_sink.ps1'
        winforms_host = $manifest.winforms_host.sha256; plan = Get-Wp1Hash $planPath
    }
    if (-not (Test-Wp1Snapshot $expected $approval) -or $planPath -ine (Join-Path $manifest.artifact_root 'plan.json')) {
        throw 'WP1 independently supplied approval or plan path mismatch'
    }
    $plan = Get-Content -Raw -LiteralPath $planPath | ConvertFrom-Json -DateKind String
    if ($plan.schema -ne 1 -or $plan.profile -cne $Wp1Profile -or $plan.mode -cne 'PlanOnly' -or
        $plan.manifest_sha256 -cne $manifestHash -or $plan.native_status -cne 'NOT RUN' -or
        $plan.execution_authorized -cne $false -or
        -not (Test-Wp1Snapshot $plan.machine $manifest.machine) -or
        -not (Test-Wp1Snapshot $plan.workload ([ordered]@{ fps = 60; hold_us = 17167; margin_us = 500; onsets = 150; cadence_us = 100000; quiet = $true })) -or
        -not (Test-Wp1Snapshot $plan.rows $rows) -or $plan.preflights.Count -ne 36) {
        throw 'WP1 approved plan geometry or provenance mismatch'
    }
    for ($i = 0; $i -lt $rows.Count; $i++) {
        $proof = $plan.preflights[$i]
        if ($proof.id -cne $rows[$i].id -or $proof.status -cne 'CASE_PREFLIGHT_ONLY PASS' -or
            $proof.output_created -cne $false -or $proof.receiver_started -cne $false -or $proof.harness_started -cne $false) {
            throw 'WP1 plan lacks positive row preflight proof'
        }
    }
    $runDir = Get-Wp1External (Join-Path $outputPath $row.id)
    if (Test-Path -LiteralPath $runDir) { throw 'WP1 row already attempted' }
    foreach ($previous in $rows) {
        if ($previous.id -eq $row.id) { break }
        & node (Join-Path $root 'scripts/report_lean_playback_wp1.mjs') continuation `
            $planPath $approval.plan $manifestPath $manifestHash $outputPath $previous.id | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw "WP1 prior row $($previous.id) lacks strict completed-row evidence; no retries are allowed"
        }
    }
    Assert-Wp1Inputs
    if ((Get-Wp1Hash $planPath) -cne $approval.plan) { throw 'WP1 plan changed before receiver launch' }
    if ($env:SKY_WP1_OBSERVED_INNER -cne '1') {
        Invoke-Wp1ObservedCase $manifest
        return
    }
    # Persist an attempted row before the one live proof so an admission failure
    # retains its expected/observed tip and timestamps without launching input.
    $runId = [guid]::NewGuid().ToString('N')
    [void][IO.Directory]::CreateDirectory($outputPath)
    [void](New-Item -ItemType Directory -Path $runDir -ErrorAction Stop)
    $process = $null
    $minimalArm = $row.receiver -ceq 'Minimal'
    $captureDir = Join-Path $runDir 'minimal'
    $readyPath = if ($minimalArm) { Join-Path $captureDir 'ready.json' } else { Join-Path $runDir 'sink-ready.json' }
    $eventsPath = if ($minimalArm) { Join-Path $captureDir 'capture.json' } else { Join-Path $runDir 'sink-events.jsonl' }
    $summaryPath = Join-Path $runDir 'sink-observer-summary.json'
    $pwshExecutablePath = $manifest.winforms_host.path
    $observerMode = 'SchedulerQueuedV3Compat3'
    $observerVersion = 'scheduler-receiveonly-queue-v3-compat3'
    $receiverHash = $expected.winforms_script
    $caseProcess = [Diagnostics.Process]::GetCurrentProcess()
    $caseProcessStartFiletime = $caseProcess.StartTime.ToUniversalTime().ToFileTimeUtc()
    $remoteProof = $null
    try {
        # This bounded live check precedes every receiver and sender process.
        # All subsequent source/artifact checks are local and exact.
        $remoteProof = Get-Wp1RemoteTipProof -ExpectedRevision $manifest.source.revision
        [IO.File]::WriteAllText((Join-Path $runDir 'attempt.json'), ([ordered]@{
            id = $row.id; run_id = $runId; plan_sha256 = $approval.plan
            manifest_sha256 = $manifestHash; remote_proof = $remoteProof
            case_process_id = $caseProcess.Id; case_process_start_filetime = [string]$caseProcessStartFiletime
        } | ConvertTo-Json -Depth 6))
        Assert-Wp1RemoteTipProof -Proof $remoteProof -ExpectedRevision $manifest.source.revision
        if ($minimalArm) {
            $receiverHash = $expected.minimal
            $observerMode = 'lean-receive-only-v1'
            $observerVersion = $observerMode
            $process = Start-Wp1Receiver $manifest.minimal.path @($captureDir, $runId, $expected.sender, $expected.minimal, [string](300 * $row.width))
        } else {
            $process = Start-Wp1Receiver $pwshExecutablePath @('-NoProfile', '-File', (Join-Path $root 'scripts/native_acceptance_sink.ps1'),
                '-Mode', 'ReceiveOnly', '-RunId', $runId, '-ReadyFile', $readyPath, '-EventLog', $eventsPath,
                '-ObserverMode', $observerMode, '-ObserverSummaryFile', $summaryPath)
        }
        $ready = Wait-ReadyRecord $readyPath $process
        $hwnd = [long]$ready.hwnd
        $process.Refresh()
        if ($process.HasExited -or $process.Id -ne $ready.pid -or $process.SessionId -ne $manifest.machine.session) {
            throw 'WP1 launched receiver identity mismatch'
        }
        $live = $null
        if ($minimalArm) {
            $filetime = $process.StartTime.ToUniversalTime().ToFileTimeUtc().ToString()
            if ($ready.kind -cne $observerMode -or $ready.schema -ne 1 -or $ready.run_id -cne $runId -or
                $ready.process_start_filetime -cne $filetime -or $ready.qpc_frequency -cne [string]$manifest.machine.qpc -or
                $ready.sender_sha256 -cne $expected.sender -or $ready.receiver_sha256 -cne $expected.minimal -or
                $ready.expected_count -ne (300 * $row.width) -or
                $process.Path -ine $manifest.minimal.path -or (Get-Wp1Hash $process.Path) -cne $receiverHash) {
                throw 'WP1 minimal receiver live identity mismatch'
            }
            $live = @{ pid = $process.Id; hwnd = [string]$hwnd; process_start_filetime = $filetime; receiver_sha256 = $receiverHash }
        } else {
            Assert-SinkIdentity $ready $manifest.machine.session $observerVersion
        }

        Write-Host "Focus the project-owned $($row.receiver) ReceiveOnly receiver with ENG US (US keyboard), non-composition. Leave it focused; do not type into it."
        $admissionPath = Join-Path $runDir 'receiver-admission.json'
        $wait = [Diagnostics.Stopwatch]::StartNew()
        $lastFailures = $null
        do {
            $admission = Get-Wp1ReceiverAdmission $process $hwnd $minimalArm 'operator_wait'
            $failureText = $admission.failures -join ', '
            if ($failureText -and $failureText -cne $lastFailures) {
                Write-Host "WP1 waiting: $failureText (HKL=$($admission.hkl); foreground=$($admission.foreground_hwnd); target=$hwnd)"
            }
            $lastFailures = $failureText
            if (-not $admission.failures.Count -or
                @($admission.failures | Where-Object { $_ -in @('receiver_exited', 'receiver_window_owner_mismatch', 'receiver_window_class_mismatch') }).Count -or
                $wait.ElapsedMilliseconds -ge 12000) { break }
            Start-Sleep -Milliseconds 100
        } while ($true)
        $admission | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $admissionPath -Encoding utf8
        if ($admission.failures.Count) {
            throw "WP1 receiver admission failed: $($admission.failures -join ', ') (see receiver-admission.json)"
        }

        Assert-Wp1Inputs
        if ((Get-Wp1Hash $planPath) -cne $approval.plan) {
            throw 'WP1 plan changed before sender launch'
        }
        # Re-sample all predicates after potentially slow machine/hash queries.
        $finalAdmission = Get-Wp1ReceiverAdmission $process $hwnd $minimalArm 'before_sender_launch'
        [ordered]@{ operator_wait = $admission; before_sender_launch = $finalAdmission } |
            ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $admissionPath -Encoding utf8
        if ($finalAdmission.failures.Count) {
            throw "WP1 final receiver admission failed: $($finalAdmission.failures -join ', ') (see receiver-admission.json)"
        }
        $layout = $finalAdmission.hkl
        $reportPath = Join-Path $runDir 'rt-native-acceptance.jsonl'
        $senderArgs = @('run', '--allow-real-input', '--run-id', $runId, '--sink-ready', $readyPath,
            '--sink-events', $eventsPath, '--target-hwnd', [string]$hwnd, '--scenario', 'chord-width-pilot-v1',
            '--pilot-chord-width', [string]$row.width, '--timing-observer-for-qualification',
            '--timing-margin-us', '500', '--game-fps', '60', '--sample-seconds', '15', '--evidence', $reportPath)
        if ($minimalArm) { $senderArgs += @('--minimal-receiver-image', $manifest.minimal.path) }
        # Preserve the last foreground check adjacent to actual launch.
        $launchForeground = [NativeAcceptanceForegroundPermission]::GetForegroundWindow().ToInt64()
        if ($launchForeground -ne $hwnd) {
            [ordered]@{ operator_wait = $admission; before_sender_launch = $finalAdmission; launch_foreground_hwnd = $launchForeground } |
                ConvertTo-Json -Depth 6 | Set-Content -LiteralPath $admissionPath -Encoding utf8
            throw 'WP1 receiver_not_foreground immediately before sender launch'
        }
        & $manifest.sender.path @senderArgs *> (Join-Path $runDir 'harness-output.log')
        $exit = $LASTEXITCODE
        if ($exit -ne 0) { throw "WP1 harness failed with exit $exit" }
        if (-not $minimalArm) { [void]$process.CloseMainWindow() }
        if (-not $process.WaitForExit(5000) -or $process.ExitCode -ne 0) { throw 'WP1 receiver failed to exit cleanly' }
        if ($minimalArm) { $live.exit_code = $process.ExitCode } else {
            $summary = Get-Content -LiteralPath $summaryPath -Raw | ConvertFrom-Json
            $records = @(Get-Content -LiteralPath $eventsPath | ForEach-Object { $_ | ConvertFrom-Json })
            Assert-SchedulerObserverEvidence -Ready $ready -Summary $summary -Records $records -ExpectedObserverVersion $observerVersion
        }
        $invoke = [ordered]@{
            run_id = $runId; row_id = $row.id; receiver = $row.receiver; receiver_sha256 = $receiverHash
            plan_sha256 = $approval.plan; manifest_sha256 = $manifestHash; qualification_profile = $Wp1Profile
            source_revision = $manifest.source.revision; source_tree_sha = $manifest.source.tree; source_tree_clean = $true
            harness_source_revision = $manifest.source.revision; harness_source_tree_sha = $manifest.source.tree
            harness_source_role = 'Candidate'; harness_binary_sha256 = $manifest.sender.sha256
            workload = $Scenario; workload_version = $Scenario; scenario = $Scenario
            cpu_contention = $false; timing_margin_us = 500; sample_seconds = 15; game_fps = 60; configured_H_us = 17167
            owner_approved_receive_only_run = $true; report_window_match = $true; status = 'PASS'; exit_code = 0
            receiveonly_observer_mode = $observerMode; receiveonly_observer_version = $observerVersion
            hkl = $layout; ime_state = $ConfirmedImeState; minimal_live = $live
            event_log_id = $ready.event_log_id
            target_identity = if ($minimalArm) { $null } else { @{
                role = $ready.role; game_target = $ready.game_target; pid = $ready.pid; hwnd = $ready.hwnd
                event_log_id = $ready.event_log_id; process_start_time_filetime = [string]$ready.process_start_time_filetime
            } }
        }
        $invoke | ConvertTo-Json -Depth 12 | Set-Content -LiteralPath (Join-Path $runDir 'invocation.json') -Encoding utf8
        Assert-Wp1Inputs
        & node (Join-Path $root 'scripts/report_lean_playback_wp1.mjs') case $planPath $approval.plan $manifestPath $manifestHash $outputPath $row.id
        if ($LASTEXITCODE -ne 0) { throw 'WP1 offline analyzer rejected case' }
    } catch {
        @{ status = 'FAIL'; reason = $_.Exception.Message; row_id = $row.id; plan_sha256 = $approval.plan; remote_proof = $remoteProof } |
            ConvertTo-Json | Set-Content -LiteralPath (Join-Path $runDir 'failure.json') -Encoding utf8
        throw
    } finally {
        if ($process -and -not $process.HasExited) {
            [void]$process.CloseMainWindow()
            if (-not $process.WaitForExit(3000)) { $process.Kill(); [void]$process.WaitForExit(3000) }
        }
        if ($process) { $process.Dispose() }
        $caseProcess.Dispose()
    }
}
