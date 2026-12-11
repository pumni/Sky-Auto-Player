// @vitest-environment node

import { expect, test } from 'vitest';
import { channels, contrast } from '../../tests/colorContrast';

test('contrast accepts opaque Chromium sRGB serialization without rounding', () => {
  const dark = channels('color(srgb 0.476863 0.483529 0.498431)');
  const light = channels('color(srgb 0.500863 0.535686 0.573412 / 1)');
  const expectedChannels = [121.600065, 123.299895, 127.099905, 127.720065, 136.59993, 146.22006];
  const actualChannels = [...dark, ...light];
  for (let index = 0; index < expectedChannels.length; index += 1) {
    expect(actualChannels[index]!).toBeCloseTo(expectedChannels[index]!, 8);
  }
  expect(contrast('color(srgb 0.2 0.4 0.6)', 'rgb(51, 102, 153)')).toBeCloseTo(1, 10);
  expect(contrast('color(srgb 0 0 0)', 'rgb(255, 255, 255)')).toBe(21);
  expect(contrast('rgb(20, 30, 40)', 'rgb(20, 30, 40)')).toBe(1);
});

test('contrast rejects unsupported or malformed sRGB serialization', () => {
  for (const value of [
    'color(display-p3 0 0 0)',
    'color(srgb 0 0)',
    'color(srgb 0 0 1.1)',
    'color(srgb 0 0 -0.1)',
    'color(srgb 0 0 0x1)',
    'color(srgb 0 0 1e999)',
    'color(srgb 0 0 NaN)',
    'color(srgb 0 0 0 / 0.5)',
    'color(srgb 0 0 0) trailing',
  ]) {
    expect(() => channels(value)).toThrow('Unsupported computed color');
  }
});
