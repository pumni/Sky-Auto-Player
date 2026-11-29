import type { Page } from '@playwright/test';

export type ControlledMockSearchPhase = 'started' | 'resolved';

type ControlledMockSearchEvent = {
  phase: ControlledMockSearchPhase;
  requestId: number;
  query: string;
};

type ControlledMockSearchWindow = Window & {
  __skyDesktopMockSearchEvents?: ControlledMockSearchEvent[];
};

export async function installControlledMockSearch(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const controlledWindow = window as ControlledMockSearchWindow;
    controlledWindow.__skyDesktopMockSearchEvents = [];
    window.addEventListener('sky-desktop-mock-search', (event) => {
      controlledWindow.__skyDesktopMockSearchEvents?.push(
        (event as CustomEvent<ControlledMockSearchEvent>).detail,
      );
    });
  });
}

export async function waitForControlledMockSearch(
  page: Page,
  phase: ControlledMockSearchPhase,
  query: string,
  occurrence = 1,
): Promise<number> {
  const handle = await page.waitForFunction(
    ({ expectedPhase, expectedQuery, expectedOccurrence }) => {
      const controlledWindow = window as ControlledMockSearchWindow;
      const matches = controlledWindow.__skyDesktopMockSearchEvents?.filter(
        (event) => event.phase === expectedPhase && event.query === expectedQuery,
      );
      return matches && matches.length >= expectedOccurrence
        ? (matches[expectedOccurrence - 1]?.requestId ?? null)
        : null;
    },
    { expectedPhase: phase, expectedQuery: query, expectedOccurrence: occurrence },
    { timeout: 5_000 },
  );
  const requestId = await handle.jsonValue();
  if (typeof requestId !== 'number') {
    throw new Error(`mock search ${phase} event did not include a request id for ${query}`);
  }
  return requestId;
}

export async function resolveControlledMockSearch(page: Page, requestId: number): Promise<void> {
  await page.evaluate((id) => {
    window.dispatchEvent(
      new CustomEvent('sky-desktop-mock-search-release', { detail: { requestId: id } }),
    );
  }, requestId);
}
