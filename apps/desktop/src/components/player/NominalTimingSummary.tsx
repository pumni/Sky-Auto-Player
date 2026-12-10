import type { NominalTimingSummaryDto } from '../../bridge/generated';

interface NominalTimingSummaryProps {
  summary: NominalTimingSummaryDto | null | undefined;
}

const statusLabel: Record<NominalTimingSummaryDto['status'], string> = {
  unavailable: 'Generation count unavailable',
  analyzed: 'Nominal timing summary',
};

export function NominalTimingSummary({ summary }: NominalTimingSummaryProps) {
  if (!summary) {
    return (
      <div
        data-slot="nominal-timing-summary"
        className="grid min-w-0 gap-1 rounded-control border border-border bg-surface p-2 text-xs text-text-secondary"
        data-status="unavailable"
      >
        <strong className="text-foreground">Prepared timing summary is unavailable.</strong>
      </div>
    );
  }

  return (
    <div
      className="grid min-w-0 gap-1 rounded-control border border-border bg-surface p-2 text-xs text-text-secondary"
      data-slot="nominal-timing-summary"
      data-status={summary.status}
      aria-label="Prepared playback nominal timing summary"
    >
      <strong className="font-semibold text-foreground">{statusLabel[summary.status]}</strong>
      <span>
        {summary.generation_count !== null
          ? `Canonical generations: ${summary.generation_count}`
          : 'Canonical generation count is unavailable.'}
      </span>
      <span>
        Same-key repeats: {summary.same_key_repeat_count}
        {summary.min_same_key_slack_us !== null
          ? ` · min nominal slack (I - H): ${summary.min_same_key_slack_us} µs`
          : ' · min nominal slack (I - H): n/a'}
        {` · zero-slack repeats: ${summary.zero_slack_repeat_count}`}
        {` · minimum hold H: ${summary.hold_us} µs`}
      </span>
      {summary.dry_run_is_hypothetical && (
        <span>This is a prepared dry-run schedule; no input is sent.</span>
      )}
    </div>
  );
}
