$ErrorActionPreference = 'Stop'

$runnerPath = Join-Path $PSScriptRoot 'run_native_acceptance_case.ps1'
$tokens = $null
$parseErrors = $null
$runnerAst = [System.Management.Automation.Language.Parser]::ParseFile(
    $runnerPath,
    [ref]$tokens,
    [ref]$parseErrors
)
if ($parseErrors.Count -gt 0) {
    throw ('run_native_acceptance_case.ps1 parser errors: ' + (($parseErrors | ForEach-Object ToString) -join '; '))
}

$runnerSource = Get-Content -LiteralPath $runnerPath -Raw
foreach ($requiredContract in @(
        "Join-Path `$root 'target\release\rt-native-acceptance.exe'",
        "'-Mode', 'ReceiveOnly'",
        "'run', '--allow-real-input'",
        'Failing closed to ensure 0 physical sends',
        'Assert-SchedulerObserverEvidence',
        '$Record.schema_version -ne 3 -or $Record.event_schema_version -ne 3'
    )) {
    if (-not $runnerSource.Contains($requiredContract)) {
        throw ('direct case safety or observer contract is missing: ' + $requiredContract)
    }
}
if ($runnerSource.IndexOf("if (`$SampleSeconds -and `$Scenario -notin", [System.StringComparison]::Ordinal) -gt
    $runnerSource.IndexOf("`$sinkProcess = Start-Process", [System.StringComparison]::Ordinal)) {
    throw 'timed sample validation must remain before the ReceiveOnly sink launch'
}

$pwshPath = (Get-Command pwsh.exe).Source
$tempParent = Join-Path ([System.IO.Path]::GetTempPath()) ('sky-native-case-contract-' + [guid]::NewGuid().ToString('N'))
$outsideOutput = Join-Path $tempParent 'evidence'
$rejectedCalls = @(
    @('-Scenario', 'canonical-single', '-TimingMarginUs', '0', '-QualificationProfile', 'synthetic-unsupported-profile', '-OutputRoot', $outsideOutput),
    @('-Scenario', 'canonical-single', '-TimingMarginUs', '0', '-QualificationProfile', 'DispatchCore', '-OutputRoot', $outsideOutput, '-HarnessPath', (Join-Path $tempParent 'missing.exe'), '-HarnessManifestPath', (Join-Path $tempParent 'missing.json'))
)

try {
    foreach ($arguments in $rejectedCalls) {
        $rejectionOutput = @(& $pwshPath -NoProfile -NonInteractive -File $runnerPath @arguments 2>&1)
        $exitCode = $LASTEXITCODE
        if ($exitCode -eq 0) {
            throw 'unsupported direct case invocation unexpectedly completed'
        }
        if (($rejectionOutput -join [Environment]::NewLine) -match '(?m)^(PASS|EVIDENCE|RUNNER FAILURE|QUALIFICATION)') {
            throw 'unsupported direct case invocation reached the script body'
        }
        if (Test-Path -LiteralPath $tempParent) {
            throw 'unsupported direct case invocation created evidence output before rejection'
        }
    }

    $sampleOutput = @(& $pwshPath -NoProfile -NonInteractive -File $runnerPath `
        -Scenario canonical-single -TimingMarginUs 0 -SampleSeconds 15 -OutputRoot $outsideOutput 2>&1)
    $sampleExitCode = $LASTEXITCODE
    if ($sampleExitCode -eq 0 -or ($sampleOutput -join [Environment]::NewLine) -notmatch 'RUNNER FAILURE: -SampleSeconds is valid only') {
        throw 'unsupported timed sample was not rejected by the direct-case preflight'
    }
    $sampleRunDirs = @(Get-ChildItem -LiteralPath $outsideOutput -Directory)
    if ($sampleRunDirs.Count -ne 1 -or
        (Test-Path -LiteralPath (Join-Path $sampleRunDirs[0].FullName 'sink-ready.json')) -or
        (Test-Path -LiteralPath (Join-Path $sampleRunDirs[0].FullName 'rt-native-acceptance.jsonl'))) {
        throw 'unsupported timed sample started a receiver or acceptance harness'
    }
    $failure = Get-Content -LiteralPath (Join-Path $sampleRunDirs[0].FullName 'runner-failure.json') -Raw | ConvertFrom-Json
    if (-not ([string]$failure.error).StartsWith('-SampleSeconds is valid only', [System.StringComparison]::Ordinal)) {
        throw 'timed sample rejection did not record the expected failure reason'
    }
} finally {
    $tempRoot = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath()).TrimEnd('\') + '\'
    $tempParentFull = [System.IO.Path]::GetFullPath($tempParent)
    if ($tempParentFull.StartsWith($tempRoot, [System.StringComparison]::OrdinalIgnoreCase) -and
        (Test-Path -LiteralPath $tempParentFull)) {
        Remove-Item -LiteralPath $tempParentFull -Recurse -Force
    }
}

Write-Output 'PASS direct native case parameter and profile rejection with retained safety contracts'
