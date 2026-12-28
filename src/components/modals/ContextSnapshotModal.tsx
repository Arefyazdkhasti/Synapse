import { useAppStore } from "../../stores/useAppStore";
import { agentDisplayName } from "../shared/agentMeta";

export function ContextSnapshotModal() {
  const snapshot = useAppStore((s) => s.inspectedSnapshot);
  const setInspectedSnapshot = useAppStore((s) => s.setInspectedSnapshot);

  if (!snapshot) return null;

  return (
    <div className="fixed inset-0 z-50 bg-black/45 backdrop-blur-[2px] flex items-center justify-center p-gutter-lg">
      <div className="w-full max-w-3xl rounded-md bg-light-surface-container-lowest border border-light-outline-variant shadow-lg emerald-panel-shadow flex flex-col max-h-[85vh]">
        <header className="px-gutter-xl py-gutter-lg border-b border-light-outline-variant flex items-center justify-between">
          <div className="flex items-center gap-gutter-sm">
            <h2 className="font-headline text-headline-md text-light-on-surface">
              بازبینی Context Snapshot
            </h2>
            <span
              className="px-gutter-sm py-0.5 rounded-sm bg-light-surface-container font-mono text-mono-sm text-light-on-surface-variant"
              dir="ltr"
            >
              {snapshot.id} · {agentDisplayName(snapshot.targetAgent)} ·{" "}
              {(snapshot.byteSize / 1024).toFixed(1)} KB
            </span>
          </div>
          <button
            type="button"
            onClick={() => setInspectedSnapshot(null)}
            className="w-8 h-8 inline-flex items-center justify-center rounded hover:bg-light-surface-container"
            aria-label="بستن"
          >
            <span className="material-symbols-outlined text-[18px]">close</span>
          </button>
        </header>

        <div className="p-gutter-xl overflow-y-auto flex flex-col gap-gutter-md">
          <div className="flex flex-wrap gap-gutter-xs" dir="ltr">
            {snapshot.summaryItems.map((item, idx) => (
              <span
                key={idx}
                className="px-gutter-sm py-0.5 rounded-sm bg-light-surface-container font-mono text-mono-sm text-light-on-surface"
              >
                {item}
              </span>
            ))}
          </div>

          <pre
            dir="ltr"
            className="rounded bg-light-surface-container-low border border-light-outline-variant p-gutter-md font-mono text-mono-sm text-light-on-surface whitespace-pre-wrap break-words overflow-x-auto"
          >
            {snapshot.compiledPrompt}
          </pre>
        </div>
      </div>
    </div>
  );
}
