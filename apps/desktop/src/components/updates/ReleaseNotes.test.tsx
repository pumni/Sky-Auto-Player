import { cleanup, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { ReleaseNotes } from './ReleaseNotes';

describe('ReleaseNotes', () => {
  afterEach(() => cleanup());

  it('renders release headings, paragraphs, line breaks and semantic lists', () => {
    const { container } = render(
      <ReleaseNotes
        notes={[
          '# Sky Auto Player',
          '',
          '## What is new',
          '',
          'First line',
          'Second line',
          '',
          '- **Playback:** faster',
          '- *Library:* more songs',
          '',
          '3. First step',
          '4. Second step',
        ].join('\n')}
      />,
    );

    expect(screen.getByRole('heading', { name: 'Sky Auto Player', level: 4 })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'What is new', level: 5 })).toBeInTheDocument();
    expect(container.querySelector('p br')).toBeInTheDocument();
    const [bulletList, orderedList] = screen.getAllByRole('list');
    expect(bulletList?.tagName).toBe('UL');
    expect(orderedList).toHaveAttribute('start', '3');
    expect(screen.getByText('Playback:').tagName).toBe('STRONG');
    expect(screen.getByText('Library:').tagName).toBe('EM');
    expect(screen.getAllByRole('listitem')).toHaveLength(4);
  });

  it('renders quotes, code, tables and strikethrough as read-only content', () => {
    const { container } = render(
      <ReleaseNotes
        notes={[
          '> A helpful note',
          '',
          'Use `Ctrl+P` instead of ~~the old shortcut~~.',
          '',
          '```text',
          '<script>literal code</script>',
          '```',
          '',
          '| Feature | Status |',
          '| --- | --- |',
          '| Playback | Ready |',
        ].join('\n')}
      />,
    );

    expect(container.querySelector('blockquote')).toHaveTextContent('A helpful note');
    expect(screen.getByText('Ctrl+P').tagName).toBe('CODE');
    expect(screen.getByText('the old shortcut').tagName).toBe('DEL');
    expect(container.querySelector('pre code')).toHaveTextContent('<script>literal code</script>');
    expect(within(screen.getByRole('table')).getByRole('cell', { name: 'Ready' })).toBeVisible();
  });

  it('never creates active HTML, links, remote images or controls from untrusted Markdown', () => {
    const { container } = render(
      <ReleaseNotes
        notes={[
          '<img src=x onerror=alert(1)>',
          '',
          '<script>unsafe()</script>',
          '',
          '[Unsafe link](javascript:alert%281%29)',
          '',
          '[Remote link](https://example.com)',
          '',
          '![Remote image](https://example.com/tracker.png)',
          '',
          '- [x] Done',
        ].join('\n')}
      />,
    );

    expect(screen.getByText('<img src=x onerror=alert(1)>')).toBeVisible();
    expect(screen.getByText('<script>unsafe()</script>')).toBeVisible();
    expect(screen.getByText('Unsafe link')).toBeVisible();
    expect(screen.getByText('Remote link')).toBeVisible();
    expect(screen.getByText('[Image: Remote image]')).toBeVisible();
    expect(container.querySelector('img, script, a, iframe, input, button')).toBeNull();
    expect(container.querySelector('[href], [src], [onerror]')).toBeNull();
  });
});
