export function channels(color: string): [number, number, number] {
  const rgbMatch = color.match(/^rgba?\((\d+),\s*(\d+),\s*(\d+)/);
  if (rgbMatch) return [Number(rgbMatch[1]), Number(rgbMatch[2]), Number(rgbMatch[3])];

  // CSS Color 4 sRGB components are already encoded, on a 0–1 scale.
  const srgbMatch = color.match(
    /^color\(srgb\s+([^\s()/]+)\s+([^\s()/]+)\s+([^\s()/]+)(?:\s*\/\s*([^\s()/]+))?\s*\)$/,
  );
  if (srgbMatch) {
    const red = srgbMatch[1]!;
    const green = srgbMatch[2]!;
    const blue = srgbMatch[3]!;
    const alpha = srgbMatch[4] ?? '1';
    const components = [red, green, blue, alpha];
    const cssNumber = /^[+-]?(?:[0-9]*\.[0-9]+|[0-9]+)(?:e[+-]?[0-9]+)?$/i;
    const [r, g, b, opacity] = components.map(Number) as [number, number, number, number];
    if (
      components.every((component) => cssNumber.test(component)) &&
      [r, g, b].every((channel) => Number.isFinite(channel) && channel >= 0 && channel <= 1) &&
      opacity === 1
    ) {
      return [r * 255, g * 255, b * 255];
    }
  }

  const oklabMatch = color.match(
    /^oklab\(\s*([+-]?(?:\d+\.?\d*|\.\d+))\s+([+-]?(?:\d+\.?\d*|\.\d+))\s+([+-]?(?:\d+\.?\d*|\.\d+))/,
  );
  if (oklabMatch) {
    const lightness = Number(oklabMatch[1]);
    const a = Number(oklabMatch[2]);
    const b = Number(oklabMatch[3]);
    const light = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3;
    const medium = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3;
    const short = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3;
    const toSrgb = (value: number) => {
      const linear = Math.max(0, Math.min(1, value));
      const encoded = linear <= 0.0031308 ? 12.92 * linear : 1.055 * linear ** (1 / 2.4) - 0.055;
      return Math.round(encoded * 255);
    };
    return [
      toSrgb(4.0767416621 * light - 3.3077115913 * medium + 0.2309699292 * short),
      toSrgb(-1.2684380046 * light + 2.6097574011 * medium - 0.3413193965 * short),
      toSrgb(-0.0041960863 * light - 0.7034186147 * medium + 1.707614701 * short),
    ];
  }

  throw new Error(`Unsupported computed color: ${color}`);
}

function luminance(color: string): number {
  return channels(color)
    .map((channel) => channel / 255)
    .map((value) => (value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4))
    .reduce((total, value, index) => total + value * ([0.2126, 0.7152, 0.0722][index] ?? 0), 0);
}

export function contrast(first: string, second: string): number {
  const left = luminance(first);
  const right = luminance(second);
  return (Math.max(left, right) + 0.05) / (Math.min(left, right) + 0.05);
}
