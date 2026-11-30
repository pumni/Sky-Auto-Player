Set-StrictMode -Version Latest
Import-Module (Join-Path $PSScriptRoot '..\dispatch_qualification_profiles.psm1')

function Get-Wp4bSha256 {
    param([Parameter(Mandatory)] [string]$Path)
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-Wp4bMachineContext {
    if (-not ('Wp4bHostContext' -as [type])) {
        Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Wp4bHostContext {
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
    [ordered]@{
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
        desktop = [Wp4bHostContext]::Desktop()
        power_state = [Wp4bHostContext]::Power()
        active_power_scheme = $powerScheme
        qpc_frequency_hz = [Diagnostics.Stopwatch]::Frequency
        interactive = [Environment]::UserInteractive
    }
}

function Get-Wp4bMachineContextHash {
    param([Parameter(Mandatory)] [object]$Value)
    $names = @(
        'machine_name', 'machine_uuid', 'os_caption', 'os_version', 'os_build', 'boot_time_utc',
        'processor_name', 'processor_cores', 'processor_logical_processors', 'physical_memory_bytes',
        'session_id', 'desktop', 'power_state', 'active_power_scheme', 'qpc_frequency_hz', 'interactive'
    )
    $lines = foreach ($name in $names) {
        if ($Value -is [System.Collections.IDictionary]) {
            if (-not $Value.Contains($name)) { throw ('WP4B machine context omitted ' + $name) }
            $item = $Value[$name]
        } else {
            $property = $Value.PSObject.Properties[$name]
            if ($null -eq $property) { throw ('WP4B machine context omitted ' + $name) }
            $item = $property.Value
        }
        if ($name -eq 'boot_time_utc') {
            $item = ([DateTimeOffset]::Parse([string]$item, [Globalization.CultureInfo]::InvariantCulture)).ToUniversalTime().ToString('O')
        } elseif ($item -is [bool]) {
            $item = $item.ToString().ToLowerInvariant()
        } else {
            $item = [Convert]::ToString($item, [Globalization.CultureInfo]::InvariantCulture)
        }
        $name + '=' + [string]$item
    }
    $bytes = [System.Text.UTF8Encoding]::new($false).GetBytes(($lines -join "`n") + "`n")
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { [Convert]::ToHexString($sha.ComputeHash($bytes)).ToLowerInvariant() }
    finally { $sha.Dispose() }
}

function Get-Wp4bProvenanceBindings {
    param([Parameter(Mandatory)] [string]$RepositoryRoot)
    $paths = @(
        'scripts/dispatch_harness_manifest.psm1',
        'scripts/dispatch_qualification_profiles.psm1',
        'scripts/run_native_acceptance_case.ps1',
        'scripts/native_acceptance_sink.ps1',
        'scripts/analyze_chord_reception.mjs',
        'scripts/lean_receive_only_v1.mjs',
        'scripts/lib/lean_native_playback_wp4b.psm1',
        'scripts/prepare_lean_playback_wp4b_v1.ps1',
        'scripts/run_lean_playback_wp4b_campaign.ps1',
        'scripts/lean_playback_wp4b.ps1',
        'scripts/report_lean_playback_wp4b.mjs',
        'scripts/fixtures/lean-native-playback-wp4b-v1.json',
        'scripts/test_lean_playback_wp4b_contracts.ps1',
        'scripts/lean_playback_wp4b.test.mjs',
        'crates/sky_player/Cargo.toml',
        'crates/sky_player/src/bin/acceptance/arguments.rs',
        'crates/sky_player/src/bin/acceptance/entrypoint.rs',
        'crates/sky_player/src/bin/acceptance/lifecycle_wait.rs',
        'crates/sky_player/src/bin/rt_native_acceptance.rs',
        'docs/playback-verification.md',
        'docs/evidence/lean-native-playback/wp4b.md'
    )
    [Array]::Sort($paths, [System.StringComparer]::Ordinal)
    $entries = foreach ($relative in $paths) {
        $full = Join-Path $RepositoryRoot ($relative.Replace('/', '\'))
        if (-not (Test-Path -LiteralPath $full -PathType Leaf)) {
            throw ('WP4B runner provenance file is missing: ' + $relative)
        }
        [ordered]@{ path = $relative; sha256 = Get-Wp4bSha256 $full }
    }
    $lines = @($entries | ForEach-Object { [string]$_.path + '=' + [string]$_.sha256 })
    $canonical = [System.Text.UTF8Encoding]::new($false).GetBytes(($lines -join "`n") + "`n")
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { $bundleHash = [Convert]::ToHexString($sha.ComputeHash($canonical)).ToLowerInvariant() }
    finally { $sha.Dispose() }
    [pscustomobject]@{ entries = @($entries); sha256 = $bundleHash }
}

function Assert-Wp4bExternalPath {
    param(
        [Parameter(Mandatory)] [string]$Path,
        [Parameter(Mandatory)] [string]$RepositoryRoot,
        [string]$Label = 'WP4B path',
        [switch]$MustExist
    )
    if (-not [System.IO.Path]::IsPathFullyQualified($Path)) { throw ($Label + ' must be an absolute path') }
    $full = [System.IO.Path]::GetFullPath($Path)
    if (-not (Test-DispatchM3PathOutside -Path $full -RepositoryRoot $RepositoryRoot)) {
        throw ($Label + ' must be outside the repository checkout')
    }
    for ($current = $full; $current; $current = Split-Path -Path $current -Parent) {
        if (Test-Path -LiteralPath $current) {
            if (((Get-Item -LiteralPath $current -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw ($Label + ' contains a reparse point: ' + $current)
            }
        }
        $parent = Split-Path -Path $current -Parent
        if (-not $parent -or $parent -eq $current) { break }
    }
    if ($MustExist -and -not (Test-Path -LiteralPath $full -PathType Leaf)) { throw ($Label + ' does not exist') }
    $full
}

function Get-Wp4bRawEvidenceHashes {
    param([Parameter(Mandatory)] [string]$Directory)
    $root = Get-Item -LiteralPath $Directory -Force
    if (($root.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0 -or -not $root.PSIsContainer) {
        throw 'WP4B evidence root must be a regular directory without reparse-point indirection'
    }
    $hashes = [ordered]@{}
    $pending = [System.Collections.Generic.Stack[string]]::new()
    $pending.Push([IO.Path]::GetFullPath($Directory))
    while ($pending.Count -gt 0) {
        $current = $pending.Pop()
        foreach ($entry in Get-ChildItem -LiteralPath $current -Force) {
            if (($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw ('WP4B evidence contains a reparse point: ' + $entry.FullName)
            }
            if ($entry.PSIsContainer) {
                $pending.Push($entry.FullName)
                continue
            }
            $relative = [IO.Path]::GetRelativePath($Directory, $entry.FullName).Replace('\', '/')
            if ($relative -in @('analysis.json', 'completion-receipt.json')) { continue }
            $hashes[$relative] = Get-Wp4bSha256 $entry.FullName
        }
    }
    $hashes
}

function Write-Wp4bModuleAtomicJson {
    param([Parameter(Mandatory)] [string]$Path, [Parameter(Mandatory)] [object]$Value)
    $temporary = $Path + '.' + [guid]::NewGuid().ToString('N') + '.tmp'
    [System.IO.File]::WriteAllText($temporary, ($Value | ConvertTo-Json -Depth 40) + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
    if (Test-Path -LiteralPath $Path -PathType Leaf) { [System.IO.File]::Move($temporary, $Path, $true) }
    else { [System.IO.File]::Move($temporary, $Path) }
}

function New-Wp4bAttemptRecord {
    param(
        [Parameter(Mandatory)] [object]$Row,
        [Parameter(Mandatory)] [int]$RowIndex,
        [Parameter(Mandatory)] [string]$RunId,
        [Parameter(Mandatory)] [string]$PlanSha256,
        [Parameter(Mandatory)] [string]$ManifestSha256,
        [Parameter(Mandatory)] [string]$SourceRevision,
        [Parameter(Mandatory)] [string]$SourceTree,
        [Parameter(Mandatory)] [object]$RemoteProof,
        [Parameter(Mandatory)] [string]$CampaignToken,
        [Parameter(Mandatory)] [int]$CaseProcessId,
        [Parameter(Mandatory)] [string]$CaseProcessStartFiletime,
        [Parameter(Mandatory)] [string]$ObserverStartedUtc
    )
    $RemoteProof = Assert-PlaybackCoreLifecycleV4RemoteTipProof -Proof $RemoteProof `
        -ExpectedTip $SourceRevision -ExpectedBranch 'refactor/lean-native-playback-core' -Stage 'attempt-builder'
    $tokenBytes = [System.Text.UTF8Encoding]::new($false).GetBytes($CampaignToken)
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try { $tokenHash = [Convert]::ToHexString($sha.ComputeHash($tokenBytes)).ToLowerInvariant() }
    finally { $sha.Dispose() }
    [ordered]@{
        schema = 1
        contract = 'wp4b-observed-attempt-v1'
        row_id = [string]$Row.row_id
        row_index = $RowIndex
        run_id = $RunId
        plan_sha256 = $PlanSha256
        manifest_sha256 = $ManifestSha256
        source_revision = $SourceRevision
        source_tree = $SourceTree
        remote_proof = $RemoteProof
        campaign_token_sha256 = $tokenHash
        case_process_id = $CaseProcessId
        case_process_start_filetime = $CaseProcessStartFiletime
        observer_started_utc = $ObserverStartedUtc
    }
}

function Get-Wp4bCampaignVerdict {
    param(
        [Parameter(Mandatory)] [int]$CaseExitCode,
        [Parameter(Mandatory)] [bool]$WrapperTimeout,
        [Parameter(Mandatory)] [int]$ContinuationExitCode,
        [Parameter(Mandatory)] [string]$AnalysisStatus,
        [Parameter(Mandatory)] [bool]$AnalysisValid
    )
    $finalized = $ContinuationExitCode -eq 0
    $qualifiedPass = $CaseExitCode -eq 0 -and -not $WrapperTimeout -and $finalized -and
        $AnalysisStatus -ceq 'PASS' -and $AnalysisValid
    if ($WrapperTimeout -or ($ContinuationExitCode -ne 0 -and $CaseExitCode -eq 0)) {
        $status = 'INCOMPLETE'
    } elseif ($CaseExitCode -ne 0) {
        $status = if ($AnalysisStatus -ceq 'INCONCLUSIVE') { 'INCONCLUSIVE' } else { 'FAIL' }
    } elseif ($qualifiedPass) {
        $status = 'PASS'
    } elseif ($AnalysisStatus -ceq 'PASS') {
        $status = 'FAIL'
    } elseif ($AnalysisStatus -in @('INCONCLUSIVE', 'FAIL')) {
        $status = $AnalysisStatus
    } else {
        $status = 'INCOMPLETE'
    }
    [pscustomobject]@{ status = $status; finalized = $finalized; qualified_pass = $qualifiedPass }
}

function New-Wp4bCompletionReceipt {
    param(
        [Parameter(Mandatory)] [string]$Directory,
        [Parameter(Mandatory)] [object]$Attempt,
        [Parameter(Mandatory)] [int]$CaseProcessId,
        [Parameter(Mandatory)] [string]$CaseProcessStartFiletime,
        [Parameter(Mandatory)] [string]$ObserverStartedUtc,
        [Parameter(Mandatory)] [string]$ObservedExitUtc,
        [Parameter(Mandatory)] [bool]$WrapperTimeout,
        [Parameter(Mandatory)] [int]$CaseExitCode
    )
    if ([int]$Attempt.case_process_id -ne $CaseProcessId -or
        [string]$Attempt.case_process_start_filetime -cne $CaseProcessStartFiletime) {
        throw 'WP4B observed child process identity differs from its attempt record'
    }
    $analysisPath = Join-Path $Directory 'analysis.json'
    $receipt = [ordered]@{
        schema = 1
        contract = 'wp4b-observed-case-exit-v1'
        row_id = [string]$Attempt.row_id
        run_id = [string]$Attempt.run_id
        plan_sha256 = [string]$Attempt.plan_sha256
        manifest_sha256 = [string]$Attempt.manifest_sha256
        case_process_id = $CaseProcessId
        case_process_start_filetime = $CaseProcessStartFiletime
        observer_started_utc = $ObserverStartedUtc
        observed_exit_utc = $ObservedExitUtc
        wrapper_timeout = $WrapperTimeout
        wrapper_timeout_ms = 900000
        case_exit_code = $CaseExitCode
        analysis_sha256 = if (Test-Path -LiteralPath $analysisPath -PathType Leaf) { Get-Wp4bSha256 $analysisPath } else { $null }
        raw_sha256 = Get-Wp4bRawEvidenceHashes $Directory
    }
    Write-Wp4bModuleAtomicJson -Path (Join-Path $Directory 'completion-receipt.json') -Value $receipt
    $receipt
}

Export-ModuleMember -Function Get-Wp4bSha256, Get-Wp4bMachineContext, Get-Wp4bMachineContextHash, Get-Wp4bProvenanceBindings, Assert-Wp4bExternalPath, Get-Wp4bRawEvidenceHashes, New-Wp4bAttemptRecord, Get-Wp4bCampaignVerdict, New-Wp4bCompletionReceipt
