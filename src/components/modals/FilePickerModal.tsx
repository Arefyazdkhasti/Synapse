import { useMemo, useState } from "react";
import { useAppStore } from "../../stores/useAppStore";

export function FilePickerModal() {
  const show = useAppStore((s) => s.showFilePicker);
  const workspaceFiles = useAppStore((s) => s.workspaceFiles);
  const selectedFiles = useAppStore((s) => s.selectedFiles);
  const toggleSelectedFile = useAppStore((s) => s.toggleSelectedFile);
  const clearSelectedFiles = useAppStore((s) => s.clearSelectedFiles);
  const setShowFilePicker = useAppStore((s) => s.setShowFilePicker);

  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return workspaceFiles.slice(0, 120);
    return workspaceFiles.filter((f) => f.toLowerCase().includes(q)).slice(0, 120);
  }, [workspaceFiles, query]);

  if (!show) return null;

  return (
    <div className="fixed inset-0 z-50 bg-black/45 backdrop-blur-[2px] flex items-center justify-center p-gutter-lg">
      <div className="w-full max-w-xl rounded-md bg-light-surface-container-lowest border border-light-outline-variant shadow-lg emerald-panel-shadow flex flex-col max-h-[80vh]">
        <header className="px-gutter-xl py-gutter-lg border-b border-light-outline-variant flex items-center justify-between">
          <div className="flex flex-col gap-0.5">
            <h2 className="font-headline text-headline-md text-light-on-surface">
              Select Workspace Files for Context
            </h2>
            <p className="font-body text-body-sm text-light-on-surface-variant">
              Selected files will be included in the context snapshot for the next turn.
            </p>
          </div>
          <button
            type="button"
            onClick={() => setShowFilePicker(false)}
            className="w-8 h-8 inline-flex items-center justify-center rounded hover:bg-light-surface-container"
          >
            <span className="material-symbols-outlined text-[18px]">close</span>
          </button>
        </header>

        <div className="p-gutter-lg border-b border-light-outline-variant flex items-center gap-gutter-sm">
          <input
            type="text"
            dir="ltr"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter workspace files (e.g. router.dart, src/...)"
            className="flex-1 rounded bg-light-surface-container-low border border-light-outline-variant px-gutter-md py-gutter-xs font-mono text-mono-sm focus:border-light-primary focus:outline-none"
          />
          {selectedFiles.length > 0 && (
            <button
              type="button"
              onClick={() => clearSelectedFiles()}
              className="px-gutter-sm py-gutter-xs rounded bg-light-surface-container text-light-on-surface-variant font-label text-label-sm hover:bg-light-surface-container-high"
            >
              Clear ({selectedFiles.length})
            </button>
          )}
        </div>

        <div className="p-gutter-md overflow-y-auto flex-1 flex flex-col gap-1" dir="ltr">
          {filtered.length === 0 ? (
            <p className="font-body text-body-sm text-light-on-surface-variant text-center py-gutter-lg">
              No matching files in workspace.
            </p>
          ) : (
            filtered.map((file) => {
              const checked = selectedFiles.includes(file);
              return (
                <label
                  key={file}
                  className={`flex items-center gap-gutter-sm px-gutter-sm py-1.5 rounded cursor-pointer font-mono text-mono-sm ${
                    checked
                      ? "bg-light-surface-variant/40 text-light-on-surface"
                      : "hover:bg-light-surface-container-low text-light-on-surface-variant"
                  }`}
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => toggleSelectedFile(file)}
                    className="rounded border-light-outline text-light-primary focus:ring-light-primary"
                  />
                  <span className="truncate">{file}</span>
                </label>
              );
            })
          )}
        </div>

        <footer className="px-gutter-xl py-gutter-md border-t border-light-outline-variant flex justify-end">
          <button
            type="button"
            onClick={() => setShowFilePicker(false)}
            className="px-gutter-lg py-gutter-xs rounded bg-light-primary text-light-on-primary font-label text-label-md hover:bg-light-primary-container"
          >
            Confirm ({selectedFiles.length})
          </button>
        </footer>
      </div>
    </div>
  );
}
