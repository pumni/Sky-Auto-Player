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

Export-ModuleMember -Function Get-Wp4bSha256, Get-Wp4bMachineContext, Get-Wp4bMachineContextHash, Get-Wp4bProvenanceBindings, Assert-Wp4bExternalPath
