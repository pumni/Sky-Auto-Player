// @vitest-environment node

import { describe, expect, it } from 'vitest';
import { formatPlayerDuration } from './playerFormatting';

describe('formatPlayerDuration', () => {
  it('formats sub-hour durations as m:ss and clamps negative values to 0:00', () => {
    expect(formatPlayerDuration(-5_000_000)).toBe('0:00');
    expect(formatPlayerDuration(0)).toBe('0:00');
    expect(formatPlayerDuration(59_000_000)).toBe('0:59');
    expect(formatPlayerDuration(60_000_000)).toBe('1:00');
    expect(formatPlayerDuration(3_599_000_000)).toBe('59:59');
  });

  it('formats hour-boundary and multi-hour durations as h:mm:ss', () => {
    expect(formatPlayerDuration(3_600_000_000)).toBe('1:00:00');
    expect(formatPlayerDuration(3_909_000_000)).toBe('1:05:09');
    expect(formatPlayerDuration(45_296_000_000)).toBe('12:34:56');
  });
});
