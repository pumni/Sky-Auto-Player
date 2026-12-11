[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'lib/evidence_publication_contract.ps1')
Import-Module (Join-Path $PSScriptRoot 'dispatch_pair_screen.psm1') -Force

function Assert-Contract([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw "Evidence contract self-test failed: $Message" }
}
$publicationCases = @(
    @{ Kind = 'baseline'; ExternalId = 'P0'; Stage = 'baseline'; Branch = 'rt-r3/p0-baseline' },
    @{ Kind = 'lifecycle_release_barrier'; ExternalId = 'P1'; Stage = 'release-barrier'; Branch = 'rt-r3/p1-lifecycle-release-barrier' },
    @{ Kind = 'lease_age_comparison'; ExternalId = 'P2'; Stage = 'lease-age'; Branch = 'rt-r3/p2-final-lease-age' },
    @{ Kind = 'timing_diagnostics'; ExternalId = 'P4'; Stage = 'diagnostics'; Branch = 'rt-r3/p4-diagnostics' },
    @{ Kind = 'final_qualification'; ExternalId = 'P5'; Stage = 'final'; Branch = 'rt-r3/p5-final-qualification' }
)
foreach ($case in $publicationCases) {
    $profile = Get-EvidencePublicationProfile -EvidenceKind $case.Kind
    Assert-Contract ($profile.ExternalEvidenceId -ceq $case.ExternalId) "$($case.Kind) external evidence identifier changed"
    Assert-Contract ($profile.RunnerStage -ceq $case.Stage) "$($case.Kind) runner route changed"
    Assert-Contract ($profile.ImplementationBranch -ceq $case.Branch) "$($case.Kind) implementation branch contract changed"
}

$unsupportedProfile = Get-EvidencePublicationProfile -EvidenceKind 'supplemental_characterization'
Assert-Contract ($unsupportedProfile.ExternalEvidenceId -ceq 'P3' -and $null -eq $unsupportedProfile.RunnerStage) 'P3 must remain rejected by the publisher route'
$legacyKinds = @('P0', 'P4', ('phase' + '4'), ('r' + '3-final'))
foreach ($legacyKind in $legacyKinds) {
    $rejected = $false
    try { [void](Get-EvidencePublicationProfile -EvidenceKind $legacyKind) }
    catch { $rejected = $true }
    Assert-Contract $rejected "legacy or unknown publication kind '$legacyKind' was accepted"
}

$invalidRunnerOutputRoot = Join-Path ([IO.Path]::GetTempPath()) ('sky-invalid-evidence-mode-' + [guid]::NewGuid().ToString('N'))
$publisherOutput = @(& pwsh -NoProfile -NonInteractive -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'publish_rt_dispatch_evidence.ps1') -EvidenceKind 'P0' -HeadSha ('0' * 40) -EvidenceRoot $invalidRunnerOutputRoot 2>&1)
$publisherExitCode = $LASTEXITCODE
Assert-Contract ($publisherExitCode -ne 0) 'the evidence publisher accepted an external phase identifier as an evidence kind'
Assert-Contract (($publisherOutput -join "`n").Contains('ValidateSet')) 'legacy publisher rejection did not come from the parameter contract'

$disjointTailPairs = Get-DispatchPairLeaderReviewPrompt -AttemptedPairs 6 -AvailablePairs 6 -P95RegressionPairs 2 -P99RegressionPairs 2
Assert-Contract ($disjointTailPairs -eq $false) 'two p95 and two separate p99 regression pairs must not combine into a 4/6 prompt'
$p95TailPairs = Get-DispatchPairLeaderReviewPrompt -AttemptedPairs 6 -AvailablePairs 6 -P95RegressionPairs 4 -P99RegressionPairs 0
Assert-Contract ($p95TailPairs -eq $true) 'four p95 regression pairs must prompt leader review'
$p99TailPairs = Get-DispatchPairLeaderReviewPrompt -AttemptedPairs 6 -AvailablePairs 6 -P95RegressionPairs 0 -P99RegressionPairs 4
Assert-Contract ($p99TailPairs -eq $true) 'four p99 regression pairs must prompt leader review'
$incompletePairs = Get-DispatchPairLeaderReviewPrompt -AttemptedPairs 6 -AvailablePairs 5 -P95RegressionPairs 4 -P99RegressionPairs 4
Assert-Contract ($null -eq $incompletePairs) 'incomplete paired data must remain inconclusive'

Write-Output 'Historical publication and pair-screen contracts: PASS'
