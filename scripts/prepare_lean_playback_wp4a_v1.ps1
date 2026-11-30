param(
    [Parameter(Mandatory)]
    [string]$OutputRoot
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$root = [System.IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$branch = 'refactor/lean-native-playback-core'
$profileName = 'PlaybackCoreLifecycleV4'
$fixtureRelative = 'scripts/fixtures/lean-native-playback-wp4a-v1.json'
$fixturePath = Join-Path $root $fixtureRelative
$fullOutputRoot = [System.IO.Path]::GetFullPath($OutputRoot)

function Get-Sha256([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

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
    throw 'WP4A OutputRoot must be an absolute local external path'
}
$null = Assert-ExternalPath $fullOutputRoot 'WP4A output root'
if (Test-Path -LiteralPath $fullOutputRoot) {
    throw 'WP4A OutputRoot must be fresh and nonexistent; preserve prior evidence and select a new path'
}
if (-not (Test-Path -LiteralPath $fixturePath -PathType Leaf)) { throw 'WP4A versioned fixture is missing' }
$fixture = Get-Content -LiteralPath $fixturePath -Raw | ConvertFrom-Json
if ($fixture.schema_version -ne 1 -or $fixture.profile -cne $profileName -or
    $fixture.workload_version -cne 'lean-native-playback-wp4-explicit-resume-v1' -or
    $fixture.execution.physical_execution -cne 'NOT_AUTHORIZED' -or
    $fixture.execution.wp4b_required -ne $true -or
    $fixture.timing_workload.rows.Count -ne 9 -or
    $fixture.native_lifecycle_scenarios.Count -ne 23) {
    throw 'WP4A fixture schema, authorization boundary or finite scenario counts are invalid'
}

Import-Module (Join-Path $PSScriptRoot 'dispatch_harness_manifest.psm1') -Force
Import-Module (Join-Path $PSScriptRoot 'dispatch_qualification_profiles.psm1') -Force
$profile = Get-PlaybackCoreLifecycleProfile -Version 4
$fixtureSafetyIds = @($fixture.native_lifecycle_scenarios | ForEach-Object { [string]$_.scenario })
if ((@($fixtureSafetyIds | Select-Object -Unique)).Count -ne $fixtureSafetyIds.Count -or
    ($profile.SafetyScenarios -join "`n") -cne ($fixtureSafetyIds -join "`n") -or
    (@(Compare-Object -ReferenceObject @(1, 5, 15) -DifferenceObject @($profile.CharacterizationWidths) -SyncWindow 0)).Count -ne 0) {
    throw 'WP4A fixture scenario/width matrix differs from the immutable V4 profile'
}

$initialIdentity = Get-PlaybackCoreLifecycleRunnerIdentity -RunnerRoot $root -ProfileVersion 4
if ($initialIdentity.branch -cne $branch -or -not $initialIdentity.clean -or
    $initialIdentity.revision -notmatch '^[0-9a-f]{40}$' -or
    $initialIdentity.tree -notmatch '^[0-9a-f]{40}$') {
    throw 'WP4A preparation requires a clean exact pushed branch tip'
}
$baseline = Get-PlaybackCoreLifecycleProfile -Version 4
& git -C $root merge-base --is-ancestor $baseline.BaselineRevision $initialIdentity.revision
if ($LASTEXITCODE -ne 0) { throw 'WP4A source does not descend from the accepted WP3 baseline' }

[void][System.IO.Directory]::CreateDirectory($fullOutputRoot)
Assert-NoReparsePointInPath $fullOutputRoot 'WP4A output root'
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
Write-Output ('WP4A_BUILD command=pwsh -NoProfile -File scripts/build_dispatch_core_harness.ps1 -QualificationProfile ' + $profileName + ' -SourceRole Candidate -SourceRoot <this-checkout> -OutputRoot "' + $buildRoot + '"')
$buildOutput = @(& $pwsh @builderArgs 2>&1)
$buildExit = $LASTEXITCODE
$buildOutput | ForEach-Object { [string]$_ } | Set-Content -LiteralPath $buildLogPath -Encoding UTF8
if ($buildExit -ne 0) { throw ('WP4A immutable dist build failed with exit ' + $buildExit + '; see ' + $buildLogPath) }

$manifestPath = Join-Path $buildRoot 'manifest.json'
$senderPath = Join-Path $buildRoot 'rt-native-acceptance.exe'
$minimalPath = Join-Path $buildRoot 'lean-receive-only.exe'
foreach ($required in @($manifestPath, $senderPath, $minimalPath)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) { throw ('WP4A builder omitted required artifact: ' + $required) }
}
$manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
Assert-PlaybackCoreLifecycleManifestIdentity -Manifest $manifest -ExpectedRole Candidate -RepositoryRoot $root | Out-Null
$manifestHash = Get-Sha256 $manifestPath
$senderHash = Get-Sha256 $senderPath
$minimalHash = Get-Sha256 $minimalPath
if ($senderHash -ne $manifest.binary_sha256 -or $minimalHash -ne $manifest.minimal_receiver_sha256 -or
    $manifest.source_revision -ne $initialIdentity.revision -or $manifest.source_tree_sha -ne $initialIdentity.tree -or
    $manifest.minimal_receiver_build_exit_code -ne 0 -or $manifest.qualification_plan.physical_execution_status -ne 'LOCKED_WP4B_AUTHORIZATION_REQUIRED') {
    throw 'WP4A built artifact identities do not match their exact source-bound manifest'
}

$preflightResults = [System.Collections.Generic.List[object]]::new()
$allRows = [System.Collections.Generic.List[object]]::new()
foreach ($row in $fixture.timing_workload.rows) {
    $allRows.Add([pscustomobject]@{
        row_id = [string]$row.row_id
        scenario = [string]$fixture.timing_workload.scenario
        workload = [string]$fixture.timing_workload.workload
        width = [int]$row.width
        row_kind = 'timing-characterization'
        sample_seconds = 15
        timing_observer = $true
    })
}
foreach ($row in $fixture.native_lifecycle_scenarios) {
    $allRows.Add([pscustomobject]@{
        row_id = [string]$row.row_id
        scenario = [string]$row.scenario
        workload = 'safety-smoke'
        width = 0
        row_kind = 'lifecycle-safety'
        sample_seconds = 0
        timing_observer = $false
    })
}
if ($allRows.Count -ne 32 -or
    (@($allRows | ForEach-Object row_id | Select-Object -Unique)).Count -ne $allRows.Count) {
    throw 'WP4A finite preflight schedule must contain 9 timing and 23 lifecycle rows with unique IDs'
}

$caseIndex = 0
foreach ($row in $allRows) {
    $caseIndex++
    $caseOutputRoot = Join-Path $caseRoot $row.row_id
    $caseLogPath = Join-Path $caseLogRoot ($row.row_id + '.log')
    if (Test-Path -LiteralPath $caseOutputRoot) { throw ('WP4A case preflight output path already exists: ' + $caseOutputRoot) }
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
    Write-Output ('WP4A_PREFLIGHT row=' + $row.row_id + ' scenario=' + $row.scenario + ' kind=' + $row.row_kind + ' width=' + $row.width)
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
        throw ('WP4A case preflight failed or created output (exit=' + $caseExit + ', row=' + $row.row_id + '); see ' + $caseLogPath)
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
        case_output_log_sha256 = Get-Sha256 $caseLogPath
        case_output_root_absent = $true
    })
}

if (-not ('Wp4aHostContext' -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Wp4aHostContext {
    [StructLayout(LayoutKind.Sequential)]
    private struct PowerStatus { public byte AC, Flags, Percent, SystemStatus; public uint Remaining, FullLifetime; }
    [DllImport("kernel32.dll")] private static extern bool GetSystemPowerStatus(out PowerStatus status);
    [DllImport("kernel32.dll")] private static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] private static extern IntPtr GetThreadDesktop(uint threadId);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] private static extern bool GetUserObjectInformation(IntPtr handle, int index, StringBuilder buffer, int length, out int needed);
    public static string Power() { PowerStatus status; if (!GetSystemPowerStatus(out status)) return "UNKNOWN"; return status.AC == 1 ? "AC" : status.AC == 0 ? "BATTERY" : "UNKNOWN"; }
    public static string Desktop() { var desktop = GetThreadDesktop(GetCurrentThreadId()); if (desktop == IntPtr.Zero) return "UNKNOWN"; var name = new StringBuilder(128); int needed; return GetUserObjectInformation(desktop, 2, name, name.Capacity * sizeof(char), out needed) ? name.ToString() : "UNKNOWN"; }
}
"@
}
$os = Get-CimInstance Win32_OperatingSystem
$processor = Get-CimInstance Win32_Processor | Select-Object -First 1
$computerSystem = Get-CimInstance Win32_ComputerSystem
$powerScheme = ((& powercfg /getactivescheme 2>&1) -join ' ').Trim()
if ($LASTEXITCODE -ne 0) { $powerScheme = 'UNKNOWN' }
$machine = [ordered]@{
    machine_name = [Environment]::MachineName
    machine_uuid = (Get-CimInstance Win32_ComputerSystemProduct).UUID
    os_caption = $os.Caption
    os_version = $os.Version
    os_build = $os.BuildNumber
    boot_time_utc = $os.LastBootUpTime.ToUniversalTime().ToString('O')
    processor_name = $processor.Name
    processor_cores = [int]$processor.NumberOfCores
    processor_logical_processors = [int]$processor.NumberOfLogicalProcessors
    physical_memory_bytes = [long]$computerSystem.TotalPhysicalMemory
    session_id = [Diagnostics.Process]::GetCurrentProcess().SessionId
    desktop = [Wp4aHostContext]::Desktop()
    power_state = [Wp4aHostContext]::Power()
    active_power_scheme = $powerScheme
    qpc_frequency_hz = [Diagnostics.Stopwatch]::Frequency
    interactive = [Environment]::UserInteractive
    receiver_pid = 'NOT_RUN'
    receiver_hwnd = 'NOT_RUN'
    receiver_thread_hkl = 'NOT_RUN'
    ime_composition_state = 'NOT_RUN'
}

$finalIdentity = Get-PlaybackCoreLifecycleRunnerIdentity -RunnerRoot $root -ProfileVersion 4
if ($finalIdentity.revision -ne $initialIdentity.revision -or $finalIdentity.tree -ne $initialIdentity.tree -or
    -not $finalIdentity.clean -or $finalIdentity.candidate_lineage_tip_revision -ne $initialIdentity.candidate_lineage_tip_revision -or
    (Get-Sha256 $manifestPath) -ne $manifestHash -or (Get-Sha256 $senderPath) -ne $senderHash -or (Get-Sha256 $minimalPath) -ne $minimalHash -or
    (Get-Sha256 $fixturePath) -ne $manifest.runner_script_provenance.Where({ $_.source_path -eq $fixtureRelative.Replace('\', '/') }).sha256) {
    throw 'WP4A source, remote tip, fixture or built artifact identity changed during preparation'
}

$manifestProvenance = @($manifest.runner_script_provenance | ForEach-Object {
    [ordered]@{ path = [string]$_.source_path; sha256 = [string]$_.sha256 }
})
$artifactHashes = [ordered]@{
    cargo_lock_sha256 = [string]$manifest.cargo_lock_sha256
    fixture_sha256 = Get-Sha256 $fixturePath
    sender_manifest_sha256 = $manifestHash
    sender_binary_sha256 = $senderHash
    minimal_receiver_sha256 = $minimalHash
    minimal_receiver_build_exit_code = [int]$manifest.minimal_receiver_build_exit_code
    winforms_sink_script_sha256 = [string](@($manifest.runner_script_provenance | Where-Object source_path -eq 'scripts/native_acceptance_sink.ps1')[0].sha256)
    winforms_host_executable_path = $pwsh
    winforms_host_executable_sha256 = Get-Sha256 $pwsh
    preparation_script_sha256 = Get-Sha256 $PSCommandPath
    case_runner_script_sha256 = Get-Sha256 $caseRunner
    harness_builder_script_sha256 = Get-Sha256 $builder
}
$plan = [ordered]@{
    schema_version = 1
    profile = $profileName
    workload_version = $fixture.workload_version
    mode = 'PreflightOnly'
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
    }
    machine_context = $machine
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
        artifacts = $artifactHashes
    }
    finite_matrix = $fixture
    preflights = [ordered]@{
        planned_rows = $allRows.Count
        passed_rows = $preflightResults.Count
        results = $preflightResults.ToArray()
    }
    independent_approval_hashes = [ordered]@{
        status = 'NOT_PROVIDED; artifact hashes below are preparation outputs, not independent owner approval'
        independently_supply = @(
            'source.revision', 'source.tree', 'build.cargo_lock_sha256',
            'build.manifest_sha256', 'build.sender_binary_sha256', 'build.minimal_receiver_sha256',
            'build.artifacts.winforms_sink_script_sha256', 'build.artifacts.winforms_host_executable_sha256',
            'build.runner_provenance[].sha256 for every enumerated path',
            'fixture_sha256', 'plan.json SHA-256'
        )
        plan_sha256_location = 'plan.sha256 sidecar, produced after serializing plan.json'
    }
    owner_authorization = [ordered]@{
        status = 'NOT_AUTHORIZED_IN_WP4A'
        future_leader_decision_required = $true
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
if (Test-Path -LiteralPath $planPath) { throw 'WP4A plan path already exists' }
$json = $plan | ConvertTo-Json -Depth 20
[System.IO.File]::WriteAllText($planPath, $json + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
$planHash = Get-Sha256 $planPath
$planHashPath = Join-Path $fullOutputRoot 'plan.sha256'
[System.IO.File]::WriteAllText($planHashPath, $planHash + '  plan.json' + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))

Write-Output ('WP4A_PLAN ' + $planPath + ' sha256=' + $planHash)
Write-Output ('WP4A_MANIFEST ' + $manifestPath + ' sha256=' + $manifestHash)
Write-Output ('WP4A_SENDER ' + $senderPath + ' sha256=' + $senderHash)
Write-Output ('WP4A_MINIMAL_RECEIVER ' + $minimalPath + ' sha256=' + $minimalHash)
Write-Output ('WP4A_PREFLIGHTS ' + $preflightResults.Count + '/' + $allRows.Count + ' passed; receiver_started=false harness_started=false SendInput=0')
Write-Output ('WP4A_MACHINE ' + ($machine | ConvertTo-Json -Compress -Depth 6))
Write-Output 'WP4A_NATIVE_NOT_RUN physical_execution=NOT_AUTHORIZED_IN_WP4A'
