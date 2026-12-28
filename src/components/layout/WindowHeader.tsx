import { useAppStore } from "../../stores/useAppStore";

export function WindowHeader() {
  const workspaces = useAppStore((s) => s.workspaces);
  const activeWorkspaceId = useAppStore((s) => s.activeWorkspaceId);
  const agents = useAppStore((s) => s.agents);
  const setShowAgentSettings = useAppStore((s) => s.setShowAgentSettings);
  const toggleMini = useAppStore((s) => s.toggleMini);
  const miniVisible = useAppStore((s) => s.miniVisible);
  const theme = useAppStore((s) => s.theme);
  const setTheme = useAppStore((s) => s.setTheme);
  const showSidebar = useAppStore((s) => s.showSidebar);
  const showInspector = useAppStore((s) => s.showInspector);
  const toggleSidebar = useAppStore((s) => s.toggleSidebar);
  const toggleInspector = useAppStore((s) => s.toggleInspector);

  const activeWorkspace = workspaces.find((w) => w.id === activeWorkspaceId) ?? null;
  const connectedCount = agents.filter(
    (a) => a.enabled && (a.status === "available" || a.status === "running")
  ).length;

  return (
    <header
      data-tauri-drag-region
      className="h-12 shrink-0 px-gutter-lg bg-light-surface-container-low border-b border-light-outline-variant flex items-center justify-between gap-gutter-lg select-none"
    >
      {/* Left side in LTR: leave 72px clearance on the left edge for native macOS Overlay traffic lights */}
      <div className="flex items-center gap-gutter-md min-w-0 pl-[72px]" data-tauri-drag-region>
        <button
          type="button"
          onClick={() => toggleSidebar()}
          title={showSidebar ? "Hide sidebar" : "Show sidebar"}
          className={`w-7 h-7 inline-flex items-center justify-center rounded border transition-colors duration-state-change ${
            showSidebar
              ? "bg-light-surface-container-lowest border-light-outline-variant text-light-on-surface"
              : "bg-transparent border-transparent text-light-on-surface-variant hover:bg-light-surface-container"
          }`}
        >
          <span className="material-symbols-outlined text-[16px]">dock_to_right</span>
        </button>

        <div className="flex items-center gap-gutter-sm shrink-0">
          <span className="font-headline text-headline-sm text-light-on-surface">
            Synapse
          </span>
          <span className="px-gutter-sm py-0.5 rounded-sm bg-light-surface-container text-light-on-surface-variant font-mono text-mono-sm">
            macOS · v0.2
          </span>
        </div>
        <span className="text-light-outline-variant" aria-hidden="true">
          |
        </span>
        <div className="flex items-center gap-gutter-xs text-light-on-surface-variant min-w-0">
          <span className="material-symbols-outlined text-[16px] shrink-0" aria-hidden="true">
            folder_open
          </span>
          <span className="font-mono text-mono-sm truncate max-w-[340px]">
            {activeWorkspace ? activeWorkspace.rootPath : "No workspace selected"}
          </span>
        </div>
      </div>

      <div className="flex items-center gap-gutter-sm shrink-0">
        <button
          type="button"
          onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
          title={theme === "dark" ? "Switch to light mode" : "Switch to dark mode"}
          className="w-7 h-7 inline-flex items-center justify-center rounded bg-light-surface-container-lowest border border-light-outline-variant text-light-on-surface hover:bg-light-surface-container transition-colors duration-state-change ease-state-change"
        >
          <span className="material-symbols-outlined text-[16px]">
            {theme === "dark" ? "light_mode" : "dark_mode"}
          </span>
        </button>

        <button
          type="button"
          onClick={() => toggleMini()}
          title="Show or hide floating Synapse Mini window"
          className={`flex items-center gap-1 px-gutter-sm py-gutter-xs rounded border font-label text-label-sm transition-colors duration-state-change ease-state-change ${
            miniVisible
              ? "bg-light-primary text-light-on-primary border-light-primary"
              : "bg-light-surface-container-lowest border-light-outline-variant text-light-on-surface hover:bg-light-surface-container"
          }`}
        >
          <span className="material-symbols-outlined text-[15px]">picture_in_picture_alt</span>
          <span>Mini</span>
        </button>

        <button
          type="button"
          onClick={() => setShowAgentSettings(true)}
          className="flex items-center gap-gutter-xs px-gutter-sm py-gutter-xs rounded bg-light-surface-container-lowest border border-light-outline-variant hover:bg-light-surface-container transition-colors duration-state-change ease-state-change"
          title="Manage CLIs and connection status"
        >
          <span
            role="status"
            aria-label="SQLite Local Active"
            className={`inline-block w-2 h-2 rounded-full ${
              connectedCount > 0 ? "bg-success emerald-signal-glow" : "bg-warning"
            }`}
          />
          <span className="font-label text-label-sm text-light-on-surface">
            SQLite Local · {connectedCount} {connectedCount === 1 ? "CLI" : "CLIs"} connected
          </span>
        </button>

        <button
          type="button"
          onClick={() => toggleInspector()}
          title={showInspector ? "Hide Inspector panel" : "Show Inspector panel"}
          className={`h-7 inline-flex items-center gap-1 px-gutter-sm rounded border font-label text-label-sm transition-colors duration-state-change ${
            showInspector
              ? "bg-light-surface-container-lowest border-light-outline-variant text-light-on-surface"
              : "bg-transparent border-light-outline-variant/60 text-light-on-surface-variant hover:bg-light-surface-container"
          }`}
        >
          <span className="material-symbols-outlined text-[15px]">dock_to_left</span>
          <span>Inspector</span>
        </button>
      </div>
    </header>
  );
}
