/**
 * Minimal class-name joiner.
 *
 * The shadcn registry ships `cn` built on `clsx` + `tailwind-merge`; this is a
 * dependency-free equivalent for the single component that needs it. Callers
 * pass complete class strings, so no conflicting-utility resolution is needed.
 *
 * Base UI lets `className` be either a string or a function of component state.
 * A function is resolved by the component itself, so it is returned unchanged
 * instead of being flattened.
 */
export function cn<State>(
  ...values: Array<string | ((state: State) => string | undefined) | false | null | undefined>
): string | ((state: State) => string | undefined) {
  const factory = values.find(
    (value): value is (state: State) => string | undefined => typeof value === 'function',
  );
  if (factory) return factory;
  return values
    .filter((value): value is string => typeof value === 'string' && value !== '')
    .join(' ');
}
