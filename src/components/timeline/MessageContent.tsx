import { Fragment } from "react";
import { api } from "../../lib/tauri";
import { useAppStore } from "../../stores/useAppStore";

interface MessageContentProps {
  text: string;
}

interface ParsedRef {
  rawTarget: string;
  line: number | null;
  column: number | null;
  basename: string;
}

export function MessageContent({ text }: MessageContentProps) {
  if (!text.trim()) return null;

  // Split out fenced code blocks ```...```
  const segments = text.split(/(```[\s\S]*?```)/g);

  return (
    <div className="flex flex-col gap-gutter-sm max-w-prose">
      {segments.map((segment, idx) => {
        if (segment.startsWith("```") && segment.endsWith("```")) {
          const inner = segment.slice(3, -3);
          const firstNewline = inner.indexOf("\n");
          const code = firstNewline >= 0 ? inner.slice(firstNewline + 1) : inner;
          const lang = firstNewline >= 0 ? inner.slice(0, firstNewline).trim() : "";

          return (
            <div
              key={idx}
              dir="ltr"
              className="rounded bg-light-surface-container-low border border-light-outline-variant overflow-x-auto"
            >
              {lang && (
                <div className="px-gutter-md py-1 border-b border-light-outline-variant font-mono text-mono-sm text-light-on-surface-variant">
                  {lang}
                </div>
              )}
              <pre className="p-gutter-md font-mono text-mono-md text-light-on-surface whitespace-pre-wrap break-words">
                <code>{code}</code>
              </pre>
            </div>
          );
        }

        const blocks = segment.split(/\n{2,}/).filter((b) => b.trim().length > 0);
        return (
          <Fragment key={idx}>
            {blocks.map((block, bIdx) => {
              const lines = block.split("\n").map((l) => l.trimEnd());
              const isBulletList = lines.every(
                (l) => l.trim().startsWith("- ") || l.trim().startsWith("* ") || l.trim() === ""
              );

              if (isBulletList) {
                return (
                  <ul
                    key={bIdx}
                    dir="auto"
                    className="flex flex-col gap-gutter-xs font-body text-body-md text-light-on-surface pr-gutter-lg pl-gutter-lg list-disc"
                  >
                    {lines
                      .filter((l) => l.trim().length > 0)
                      .map((line, lIdx) => (
                        <li key={lIdx}>{renderInline(line.trim().replace(/^[-*]\s+/, ""))}</li>
                      ))}
                  </ul>
                );
              }

              return (
                <p
                  key={bIdx}
                  dir="auto"
                  className="font-body text-body-md text-light-on-surface text-pretty whitespace-pre-wrap"
                >
                  {renderInline(block)}
                </p>
              );
            })}
          </Fragment>
        );
      })}
    </div>
  );
}

function parseFileReference(rawTarget: string): ParsedRef | null {
  const trimmed = rawTarget.trim();
  if (!trimmed || /^https?:\/\//i.test(trimmed) || /^mailto:/i.test(trimmed)) {
    return null;
  }

  let clean = trimmed.startsWith("file://") ? trimmed.slice("file://".length) : trimmed;
  let line: number | null = null;
  let column: number | null = null;

  const hashMatch = clean.match(/#L(\d+)(?:[C:](\d+))?(?:-L\d+)?$/i);
  if (hashMatch) {
    line = Number(hashMatch[1]);
    column = hashMatch[2] ? Number(hashMatch[2]) : null;
    clean = clean.slice(0, hashMatch.index);
  } else {
    const colonMatch = clean.match(/:(\d+)(?::(\d+))?$/);
    if (colonMatch) {
      line = Number(colonMatch[1]);
      column = colonMatch[2] ? Number(colonMatch[2]) : null;
      clean = clean.slice(0, colonMatch.index);
    }
  }

  // Must look like a file path (starts with /, ~/, or contains / with an extension, or file://)
  const looksLikePath =
    trimmed.startsWith("file://") ||
    clean.startsWith("/") ||
    clean.startsWith("~/") ||
    (clean.includes("/") && /\.[a-zA-Z0-9]{1,10}$/.test(clean)) ||
    (line !== null && /\.[a-zA-Z0-9]{1,10}$/.test(clean));

  if (!looksLikePath || /\s{2,}/.test(clean)) {
    return null;
  }

  const parts = clean.split("/");
  const basename = parts[parts.length - 1] || clean;
  return { rawTarget: trimmed, line, column, basename };
}

function FileReferenceChip({
  label,
  fileRef,
}: {
  label?: string;
  fileRef: ParsedRef;
}) {
  const workspaces = useAppStore((s) => s.workspaces);
  const activeWorkspaceId = useAppStore((s) => s.activeWorkspaceId);
  const preferredEditor = useAppStore((s) => s.preferredEditor);
  const setErrorBanner = useAppStore((s) => s.setErrorBanner);

  const activeWorkspace = workspaces.find((w) => w.id === activeWorkspaceId) ?? null;
  const displayLabel = label?.trim() || fileRef.basename;

  const handleOpen = async () => {
    try {
      await api.openInEditor({
        path: fileRef.rawTarget,
        line: fileRef.line,
        column: fileRef.column,
        workspaceRoot: activeWorkspace?.rootPath ?? null,
        preferredEditor,
      });
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <button
      type="button"
      dir="ltr"
      onClick={() => void handleOpen()}
      title={`باز کردن در ادیتور (${fileRef.rawTarget})`}
      className="inline-flex items-center gap-1 px-1.5 py-0.5 mx-0.5 rounded-sm bg-light-surface-variant border border-light-primary/25 text-light-primary hover:bg-light-primary/15 font-mono text-mono-sm align-baseline cursor-pointer transition-colors duration-state-change"
    >
      <span className="material-symbols-outlined text-[13px] opacity-80">code</span>
      <span>{displayLabel}</span>
      {fileRef.line !== null && !displayLabel.includes(`:${fileRef.line}`) && (
        <span className="text-[11px] opacity-80">:{fileRef.line}</span>
      )}
    </button>
  );
}

const INLINE_TOKEN_RE =
  /(\[[^\]]+\]\([^)]+\)|`[^`]+`|\*\*[^*]+\*\*|(?:file:\/\/|\/(?:Users|opt|var|tmp|Applications|Volumes|home)\/)[^\s،؛,)\]>]+)/g;

function renderInline(line: string) {
  const parts = line.split(INLINE_TOKEN_RE);
  return parts.map((part, idx) => {
    if (!part) return null;

    // 1. Markdown link: [label](target)
    if (part.startsWith("[") && part.endsWith(")")) {
      const mdMatch = part.match(/^\[([^\]]+)\]\(([^)]+)\)$/);
      if (mdMatch) {
        const [, linkLabel, target] = mdMatch;
        const fileRef = parseFileReference(target);
        if (fileRef) {
          return <FileReferenceChip key={idx} label={linkLabel} fileRef={fileRef} />;
        }
        if (/^https?:\/\//i.test(target)) {
          return (
            <a
              key={idx}
              href={target}
              target="_blank"
              rel="noreferrer"
              className="text-light-primary underline underline-offset-2 hover:opacity-80 mx-0.5"
            >
              {linkLabel}
            </a>
          );
        }
      }
    }

    // 2. Inline code: `...` (make clickable if it's a file path reference)
    if (part.startsWith("`") && part.endsWith("`") && part.length >= 2) {
      const inner = part.slice(1, -1);
      const fileRef = parseFileReference(inner);
      if (fileRef) {
        return <FileReferenceChip key={idx} label={inner} fileRef={fileRef} />;
      }
      return (
        <code
          key={idx}
          dir="ltr"
          className="font-mono text-mono-sm bg-light-surface-container px-1.5 py-0.5 rounded-sm mx-0.5"
        >
          {inner}
        </code>
      );
    }

    // 3. Bold: **...**
    if (part.startsWith("**") && part.endsWith("**") && part.length >= 4) {
      return (
        <strong key={idx} className="font-semibold text-light-on-surface">
          {part.slice(2, -2)}
        </strong>
      );
    }

    // 4. Bare absolute file path in prose
    const bareRef = parseFileReference(part);
    if (bareRef) {
      return <FileReferenceChip key={idx} fileRef={bareRef} />;
    }

    return <Fragment key={idx}>{part}</Fragment>;
  });
}
