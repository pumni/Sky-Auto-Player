import { lexer, type MarkedToken, type Token, type Tokens } from 'marked';
import { Fragment, type ReactNode } from 'react';

// Token rendering is intentionally read-only: never interpret remote HTML or URLs.
function sequence<T>(values: readonly T[], render: (value: T) => ReactNode): ReactNode {
  return values.map((value, index) => (
    // biome-ignore lint/suspicious/noArrayIndexKey: Immutable, stateless document positions.
    <Fragment key={index}>{render(value)}</Fragment>
  ));
}

function renderTokens(tokens: Token[], depth = 0): ReactNode {
  if (depth > 32) return tokens.map((token) => token.raw).join('');
  return sequence(tokens, (token) => renderToken(token as MarkedToken, depth));
}

function renderCell(cell: Tokens.TableCell, depth: number): ReactNode {
  const Tag = cell.header ? 'th' : 'td';
  return (
    <Tag
      className="border border-border px-2 py-1 align-top"
      style={{ textAlign: cell.align ?? 'left' }}
    >
      {renderTokens(cell.tokens, depth + 1)}
    </Tag>
  );
}

function renderToken(token: MarkedToken, depth: number): ReactNode {
  const children = (tokens: Token[]) => renderTokens(tokens, depth + 1);

  switch (token.type) {
    case 'heading': {
      // The surrounding update dialog already owns the primary heading and section label.
      const Heading = token.depth === 1 ? 'h4' : token.depth === 2 ? 'h5' : 'h6';
      return (
        <Heading
          className={
            token.depth === 1
              ? 'text-base font-semibold leading-snug text-foreground'
              : 'text-sm font-semibold leading-snug text-foreground'
          }
        >
          {children(token.tokens)}
        </Heading>
      );
    }
    case 'paragraph':
      return <p className="m-0">{children(token.tokens)}</p>;
    case 'strong':
      return <strong className="font-semibold text-foreground">{children(token.tokens)}</strong>;
    case 'em':
      return <em>{children(token.tokens)}</em>;
    case 'del':
      return <del>{children(token.tokens)}</del>;
    case 'list': {
      const List = token.ordered ? 'ol' : 'ul';
      return (
        <List
          className={
            token.ordered ? 'list-decimal space-y-1 pl-5' : 'list-disc space-y-1 pl-5'
          }
          start={typeof token.start === 'number' ? token.start : undefined}
        >
          {sequence(token.items, (item) => (
            <li className="min-w-0 space-y-1 pl-0.5">{children(item.tokens)}</li>
          ))}
        </List>
      );
    }
    case 'blockquote':
      return (
        <blockquote className="space-y-1 border-l-2 border-border pl-3">
          {children(token.tokens)}
        </blockquote>
      );
    case 'code':
      return (
        <pre className="min-w-0 rounded-control border border-border bg-background p-2 font-mono text-xs whitespace-pre-wrap [overflow-wrap:anywhere]">
          <code>{token.text}</code>
        </pre>
      );
    case 'codespan':
      return (
        <code className="rounded-sm bg-background px-1 font-mono text-xs text-foreground">
          {token.text}
        </code>
      );
    case 'table':
      return (
        <table className="w-full table-fixed border-collapse text-xs">
          <thead className="bg-background font-semibold text-foreground">
            <tr>{sequence(token.header, (cell) => renderCell(cell, depth))}</tr>
          </thead>
          <tbody>
            {sequence(token.rows, (row) => (
              <tr>{sequence(row, (cell) => renderCell(cell, depth))}</tr>
            ))}
          </tbody>
        </table>
      );
    case 'hr':
      return <hr className="border-border" />;
    case 'br':
      return <br />;
    case 'checkbox':
      return token.checked ? '☑ ' : '☐ ';
    case 'link':
      return children(token.tokens);
    case 'image':
      return <span>[Image: {children(token.tokens)}]</span>;
    case 'html':
      return token.block ? <p className="whitespace-pre-wrap">{token.raw}</p> : token.raw;
    case 'text':
      return token.tokens ? children(token.tokens) : token.text;
    case 'escape':
      return token.text;
    case 'space':
    case 'def':
      return null;
    default:
      return token.raw;
  }
}

function renderNotes(notes: string): ReactNode {
  try {
    return renderTokens(lexer(notes, { gfm: true, breaks: true }));
  } catch {
    // Malformed or unexpectedly complex notes must not prevent an update.
    return <p className="whitespace-pre-wrap">{notes}</p>;
  }
}

export function ReleaseNotes({ notes }: { notes: string }) {
  return (
    <div
      data-slot="update-release-notes"
      className="min-w-0 space-y-2.5 text-[13px] leading-relaxed break-words text-text-secondary [overflow-wrap:anywhere]"
    >
      {renderNotes(notes)}
    </div>
  );
}
