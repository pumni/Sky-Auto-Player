$ErrorActionPreference = 'Stop'

# Bind only the runner's real parameter declaration and invoke the pure sample
# preflight module. The runner body is never executed, even if admission changes.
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

$parameterProbe = [scriptblock]::Create(
    $runnerAst.ParamBlock.Extent.Text + "`n'PARAMETER_BLOCK_ACCEPTED'"
)
$rejectedInvocations = @(
    [pscustomobject]@{
        name = 'unsupported profile'
        parameters = @{
            Scenario = 'canonical-single'
            TimingMarginUs = 0
            QualificationProfile = 'synthetic-unsupported-profile'
        }
        expectedError = "Cannot validate argument on parameter 'QualificationProfile'"
    },
    [pscustomobject]@{
        name = 'retired binary argument'
        parameters = @{
            Scenario = 'canonical-single'
            TimingMarginUs = 0
            QualificationProfile = 'DispatchCore'
            HarnessPath = 'inert.exe'
        }
        expectedError = "parameter name 'HarnessPath'"
    },
    [pscustomobject]@{
        name = 'retired manifest argument'
        parameters = @{
            Scenario = 'canonical-single'
            TimingMarginUs = 0
            QualificationProfile = 'DispatchCore'
            HarnessManifestPath = 'inert.json'
        }
        expectedError = "parameter name 'HarnessManifestPath'"
    }
)

foreach ($invocation in $rejectedInvocations) {
    $bindingError = $null
    $probeOutput = @()
    $parameters = $invocation.parameters
    try {
        $probeOutput = @(& $parameterProbe @parameters)
    } catch {
        $bindingError = $_.Exception.Message
    }
    if ([string]::IsNullOrEmpty($bindingError)) {
        throw ($invocation.name + ' was not rejected by the runner parameter binder')
    }
    if ($bindingError.IndexOf($invocation.expectedError, [System.StringComparison]::OrdinalIgnoreCase) -lt 0) {
        throw ($invocation.name + ' returned an unexpected parameter binding error: ' + $bindingError)
    }
    if ($probeOutput -contains 'PARAMETER_BLOCK_ACCEPTED') {
        throw ($invocation.name + ' was not rejected by the runner parameter binder')
    }
}

Import-Module -Name (Join-Path $PSScriptRoot 'native_case_preflight.psm1')
$timedSampleScenarios = @(
    'canonical-max-chord',
    'dense-alternating',
    'near-minimum-retrigger',
    'mixed-up-down',
    'long-idle',
    'hol-interleaved'
)
foreach ($scenario in $timedSampleScenarios) {
    Assert-NativeCasePreflight -Scenario $scenario -SampleSeconds 15
}
Assert-NativeCasePreflight -Scenario canonical-single -SampleSeconds 0

$sampleError = $null
try {
    Assert-NativeCasePreflight -Scenario canonical-single -SampleSeconds 15
} catch {
    $sampleError = $_.Exception.Message
}
if ($sampleError -ne '-SampleSeconds is valid only for canonical-max-chord, dense-alternating, near-minimum-retrigger, mixed-up-down, long-idle, and hol-interleaved') {
    throw 'unsupported timed sample was not rejected by the production preflight'
}

Write-Output 'PASS effect-free runner parameter binding and timed-sample preflight contracts'
