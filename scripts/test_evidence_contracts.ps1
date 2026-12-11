[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'lib/evidence_publication_contract.ps1')
. (Join-Path $PSScriptRoot 'lib/dispatch_lifecycle_report_contract.ps1')
Import-Module (Join-Path $PSScriptRoot 'dispatch_pair_screen.psm1') -Force

function Assert-Contract([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw "Evidence contract self-test failed: $Message" }
}

function New-LiveAccountingStage {
    param([string]$Phase, [long]$Scheduled, [long]$Activated, [long]$Released, [long]$Cancelled, [long]$Active)
    return [ordered]@{
        phase = $Phase
        generation_accounting_owner = 'live_scheduler'
        total = 2
        scheduled = $Scheduled
        activated = $Activated
        released = $Released
        cancelled = $Cancelled
        active = $Active
    }
}

function New-DispatchPacket {
    param([long]$UpMask, [long]$DownMask, [long]$Started, [long]$Completed)
    $mask = $UpMask -bor $DownMask
    return [ordered]@{
        up_mask = $UpMask
        down_mask = $DownMask
        requested_mask = $mask
        confirmed_mask = $mask
        first_inserted = 1
        attempts = 1
        started_qpc_ticks = $Started
        completed_qpc_ticks = $Completed
        worker_outcome = 'dispatched'
    }
}

function New-DispatchCleanupCapture {
    return [ordered]@{
        attempts = 1
        up_attempts = 1
        down_attempts = 0
        up_events = 1
        down_events = 0
        packets = @([ordered]@{ scan_codes = @(21); key_up = $true })
    }
}

$liveV4 = [ordered]@{
    schema_version = 4
    report_kind = 'dispatch_lifecycle'
    result = 'PASS'
    provenance = [ordered]@{
        source_sha = 'a' * 40
        source_tree_sha = 'b' * 40
        execution = 'offline_test_support'
        transport_kind = 'deterministic_mock'
        native_sendinput_calls = 0
    }
    timing = [ordered]@{
        fps = 60
        frame_us = 16667
        hold_frames = 1
        timing_margin_us = 500
        min_hold_us = 17167
        qpc_frequency_hz = 10000003
    }
    live_scheduler = [ordered]@{
        generation_accounting_owner = 'live_scheduler'
        no_pause_control = [ordered]@{
            pause_requested = $false
            sender_attempts = 4
            musical_sender_attempts = 4
            cleanup_sender_attempts = 0
            total_mock_send_attempts = 4
            final_release_obligation_mask = 0
            passed = $true
            generation_accounting_owner = 'live_scheduler'
            accounting_stages = @(
                (New-LiveAccountingStage 'before_first_down' 2 0 0 0 0),
                (New-LiveAccountingStage 'after_first_down' 1 1 0 0 1),
                (New-LiveAccountingStage 'after_first_up' 1 1 1 0 0),
                (New-LiveAccountingStage 'after_second_down' 0 2 1 0 1),
                (New-LiveAccountingStage 'after_final_up' 0 2 2 0 0)
            )
            packets = @(
                (New-DispatchPacket 0 1 100000 110000),
                (New-DispatchPacket 1 0 281671 290000),
                (New-DispatchPacket 0 1 461671 470000),
                (New-DispatchPacket 1 0 641671 650000)
            )
        }
        pause_cleanup_resume = [ordered]@{
            pause_requested = $true
            sender_attempts = 2
            musical_sender_attempts = 2
            cleanup_sender_attempts = 2
            total_mock_send_attempts = 4
            final_release_obligation_mask = 0
            passed = $true
            generation_accounting_owner = 'live_scheduler'
            accounting_stages = @(
                (New-LiveAccountingStage 'before_first_down' 2 0 0 0 0),
                (New-LiveAccountingStage 'after_initial_down' 1 1 0 0 1),
                (New-LiveAccountingStage 'after_pause_cleanup' 1 1 0 1 0),
                (New-LiveAccountingStage 'after_resumed_down' 0 2 0 1 1),
                (New-LiveAccountingStage 'after_final_cleanup' 0 2 0 2 0)
            )
            packets = @(
                (New-DispatchPacket 0 1 100 150),
                (New-DispatchPacket 0 1 171871 171881)
            )
            cleanup_captures = [ordered]@{
                pause = New-DispatchCleanupCapture
                final = New-DispatchCleanupCapture
                total_attempts = 2
            }
            verified_cleanup_before_resume = $true
            send_attempts_while_paused = 0
            resume_control_committed = $true
            resume_commit_qpc_ticks = 171870
            resumed_epoch_qpc_ticks = 171870
            resumed_authored_target_qpc_ticks = 171800
            candidate_packet_not_before_qpc_ticks = 171800
            resumed_sender_start_qpc_ticks = 171871
        }
    }
}
$liveV4Result = Test-DispatchLifecycleReport -Report $liveV4
Assert-Contract ($liveV4Result.SchemaVersion -eq 4 -and $liveV4Result.EvidenceClass -ceq 'verified_cleanup_resume_live_scheduler') 'schema v4 must prove verified cleanup and immediate post-Resume admission without a timing floor'

foreach ($unsupportedVersion in @(1, 2, 3, 5)) {
    $unsupportedReport = [ordered]@{ schema_version = $unsupportedVersion }
    $unsupportedRejected = $false
    try { [void](Test-DispatchLifecycleReport -Report $unsupportedReport) } catch { $unsupportedRejected = $true }
    Assert-Contract $unsupportedRejected "non-current lifecycle schema $unsupportedVersion was accepted"
}

$retiredDelayV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$retiredDelayV4.timing['resume_cleanup_delay_us'] = 17167
$retiredDelayRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $retiredDelayV4) } catch { $retiredDelayRejected = $true }
Assert-Contract $retiredDelayRejected 'schema v4 accepted a retired resume cleanup delay field'

$sendWhilePausedV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$sendWhilePausedV4.live_scheduler.pause_cleanup_resume.send_attempts_while_paused = 1
$sendWhilePausedRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $sendWhilePausedV4) } catch { $sendWhilePausedRejected = $true }
Assert-Contract $sendWhilePausedRejected 'schema v4 accepted a musical sender attempt while paused'

$futureResumeTargetV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$futureResumeTargetV4.live_scheduler.pause_cleanup_resume.resumed_authored_target_qpc_ticks = 171871
$futureResumeTargetV4.live_scheduler.pause_cleanup_resume.candidate_packet_not_before_qpc_ticks = 171871
$futureResumeTargetRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $futureResumeTargetV4) } catch { $futureResumeTargetRejected = $true }
Assert-Contract $futureResumeTargetRejected 'schema v4 accepted a future authored target as immediate Resume admission'

$badAccountingV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$badFinalStage = $badAccountingV4.live_scheduler.pause_cleanup_resume.accounting_stages[4]
$badFinalStage.cancelled = 0
$badFinalStage.active = 2
$badAccountingRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $badAccountingV4) } catch { $badAccountingRejected = $true }
Assert-Contract $badAccountingRejected 'schema v4 accepted an active generation after final cleanup'

$duplicatePhaseV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$duplicatePhaseV4.live_scheduler.pause_cleanup_resume.accounting_stages[3].phase = 'after_pause_cleanup'
$duplicatePhaseRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $duplicatePhaseV4) } catch { $duplicatePhaseRejected = $true }
Assert-Contract $duplicatePhaseRejected 'schema v4 accepted a duplicate accounting phase'

$badTotalV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$badTotalV4.live_scheduler.no_pause_control.accounting_stages[4].total = 1
$badTotalRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $badTotalV4) } catch { $badTotalRejected = $true }
Assert-Contract $badTotalRejected 'schema v4 accepted accounting with total != scheduled + activated'

$fractionalHoldV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$fractionalHoldV4.timing.hold_frames = 1.25
$fractionalHoldRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $fractionalHoldV4) } catch { $fractionalHoldRejected = $true }
Assert-Contract $fractionalHoldRejected 'schema v4 accepted hold_frames=1.25 with the one-frame H value'

$missingV4 = $liveV4 | ConvertTo-Json -Depth 12 | ConvertFrom-Json -AsHashtable
$missingV4.Remove('timing')
$missingRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $missingV4) } catch { $missingRejected = $true }
Assert-Contract $missingRejected 'schema v4 accepted a report missing timing evidence'

$mixedOwnerV4 = $liveV4 | ConvertTo-Json -Depth 12 | ConvertFrom-Json -AsHashtable
$mixedOwnerV4.live_scheduler.pause_cleanup_resume.accounting_stages[1].generation_accounting_owner = 'legacy_fixture'
$mixedOwnerRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $mixedOwnerV4) } catch { $mixedOwnerRejected = $true }
Assert-Contract $mixedOwnerRejected 'schema v4 accepted mixed accounting owners'

$earlyResumedSendV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$earlyResumedSendV4.live_scheduler.pause_cleanup_resume.packets[1].started_qpc_ticks = 171869
$earlyResumedSendV4.live_scheduler.pause_cleanup_resume.packets[1].completed_qpc_ticks = 171869
$earlyResumedSendV4.live_scheduler.pause_cleanup_resume.resumed_sender_start_qpc_ticks = 171869
$earlyResumedSendRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $earlyResumedSendV4) } catch { $earlyResumedSendRejected = $true }
Assert-Contract $earlyResumedSendRejected 'schema v4 accepted a resumed Down before Resume committed'

$captureAliasMismatchV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$captureAliasMismatchV4.live_scheduler.pause_cleanup_resume.packets[1].started_qpc_ticks = 171870
$captureAliasMismatchV4.live_scheduler.pause_cleanup_resume.packets[1].completed_qpc_ticks = 171870
$captureAliasMismatchRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $captureAliasMismatchV4) } catch { $captureAliasMismatchRejected = $true }
Assert-Contract $captureAliasMismatchRejected 'schema v4 accepted a packet capture that disagrees with the summary sender-start alias'

$holdOneTickEarlyV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$holdOneTickEarlyV4.live_scheduler.no_pause_control.packets[1].started_qpc_ticks = 281670
$holdOneTickEarlyV4.live_scheduler.no_pause_control.packets[1].completed_qpc_ticks = 281670
$holdOneTickEarlyRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $holdOneTickEarlyV4) } catch { $holdOneTickEarlyRejected = $true }
Assert-Contract $holdOneTickEarlyRejected 'schema v4 accepted Up one QPC tick before Down completion + H'

$gapOneTickEarlyV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$gapOneTickEarlyV4.live_scheduler.no_pause_control.packets[2].started_qpc_ticks = 289999
$gapOneTickEarlyV4.live_scheduler.no_pause_control.packets[2].completed_qpc_ticks = 289999
$gapOneTickEarlyRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $gapOneTickEarlyV4) } catch { $gapOneTickEarlyRejected = $true }
Assert-Contract $gapOneTickEarlyRejected 'schema v4 accepted Down one QPC tick before the prior Up transport commit'

$cleanupDownV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$cleanupDownV4.live_scheduler.pause_cleanup_resume.cleanup_captures.pause.packets[0].key_up = $false
$cleanupDownRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $cleanupDownV4) } catch { $cleanupDownRejected = $true }
Assert-Contract $cleanupDownRejected 'schema v4 accepted a Down in the cleanup capture'

$extraCleanupUpV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$extraCleanupUpV4.live_scheduler.pause_cleanup_resume.cleanup_captures.pause.up_events = 2
$extraCleanupUpRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $extraCleanupUpV4) } catch { $extraCleanupUpRejected = $true }
Assert-Contract $extraCleanupUpRejected 'schema v4 accepted an extra cleanup Up outside the one-key lifecycle fixture'

$wrongCleanupKeyV4 = $liveV4 | ConvertTo-Json -Depth 20 | ConvertFrom-Json -AsHashtable
$wrongCleanupKeyV4.live_scheduler.pause_cleanup_resume.cleanup_captures.pause.packets[0].scan_codes[0] = 0x39
$wrongCleanupKeyRejected = $false
try { [void](Test-DispatchLifecycleReport -Report $wrongCleanupKeyV4) } catch { $wrongCleanupKeyRejected = $true }
Assert-Contract $wrongCleanupKeyRejected 'schema v4 accepted a cleanup Up for a scan code outside the fixture slot'

Assert-DispatchReportSourceIdentity -Report $liveV4 -SourceSha ('a' * 40) -SourceTreeSha ('b' * 40)
$sourceMismatchRejected = $false
try { Assert-DispatchReportSourceIdentity -Report $liveV4 -SourceSha ('c' * 40) -SourceTreeSha ('b' * 40) }
catch { $sourceMismatchRejected = $true }
Assert-Contract $sourceMismatchRejected 'runner source identity validator accepted a report from a different HEAD'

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

Write-Output 'Lifecycle report and historical publication contracts: PASS'
