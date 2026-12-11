function Assert-NativeCasePreflight {
    param(
        [Parameter(Mandatory)] [string]$Scenario,
        [int]$SampleSeconds = 0
    )

    $timedSampleScenarios = @(
        'canonical-max-chord',
        'dense-alternating',
        'near-minimum-retrigger',
        'mixed-up-down',
        'long-idle',
        'hol-interleaved'
    )
    if ($SampleSeconds -gt 0 -and $Scenario -notin $timedSampleScenarios) {
        throw '-SampleSeconds is valid only for canonical-max-chord, dense-alternating, near-minimum-retrigger, mixed-up-down, long-idle, and hol-interleaved'
    }
}

Export-ModuleMember -Function Assert-NativeCasePreflight
