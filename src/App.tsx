import { useEffect } from "react";
import { isPermissionGranted, requestPermission } from "@tauri-apps/plugin-notification";
import {
  applyThemeAndFont,
  loadSavedPersianFont,
  loadSavedTheme,
} from "./lib/preferences";
import { subscribeWorkspaceEvents } from "./lib/tauri";
import { useAppStore } from "./stores/useAppStore";
import { WindowHeader } from "./components/layout/WindowHeader";
import { WorkspaceSidebar } from "./components/layout/WorkspaceSidebar";
import { InspectorPanel } from "./components/layout/InspectorPanel";
import { ConversationTimeline } from "./components/timeline/ConversationTimeline";
import { MessageComposer } from "./components/composer/MessageComposer";
import { AgentSettingsModal } from "./components/modals/AgentSettingsModal";
import { ContextSnapshotModal } from "./components/modals/ContextSnapshotModal";
import { FilePickerModal } from "./components/modals/FilePickerModal";
import { MiniOverlay } from "./components/mini/MiniOverlay";

export function App() {
  const isMini = new URLSearchParams(window.location.search).get("view") === "mini";

  if (isMini) {
    return <MiniOverlay />;
  }

  return <MainWorkspace />;
}

function MainWorkspace() {
  const init = useAppStore((s) => s.init);
  const handleCanonicalEvent = useAppStore((s) => s.handleCanonicalEvent);
  const handleStreamDelta = useAppStore((s) => s.handleStreamDelta);
  const handleToolActivity = useAppStore((s) => s.handleToolActivity);
  const handleExecutionState = useAppStore((s) => s.handleExecutionState);
  const handleCommandApproval = useAppStore((s) => s.handleCommandApproval);
  const handleRoutingDecision = useAppStore((s) => s.handleRoutingDecision);
  const handleSnapshot = useAppStore((s) => s.handleSnapshot);
  const setDecisionBanner = useAppStore((s) => s.setDecisionBanner);
  const setMiniVisible = useAppStore((s) => s.setMiniVisible);
  const showSidebar = useAppStore((s) => s.showSidebar);
  const showInspector = useAppStore((s) => s.showInspector);

  useEffect(() => {
    applyThemeAndFont(loadSavedTheme(), loadSavedPersianFont());
    init();

    // Ensure macOS desktop notifications are authorized for agent decision alerts
    isPermissionGranted()
      .then((granted) => {
        if (!granted) {
          void requestPermission();
        }
      })
      .catch(() => {});

    let unlisten: (() => void) | undefined;

    subscribeWorkspaceEvents({
      onEvent: handleCanonicalEvent,
      onStreamDelta: handleStreamDelta,
      onToolActivity: handleToolActivity,
      onExecutionState: handleExecutionState,
      onCommandApproval: handleCommandApproval,
      onRoutingDecision: handleRoutingDecision,
      onSnapshot: handleSnapshot,
      onDecisionNeeded: (decision) => {
        setDecisionBanner(decision);
      },
      onMiniVisibility: (visible) => {
        setMiniVisible(visible);
      },
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      if (unlisten) unlisten();
    };
  }, [
    init,
    handleCanonicalEvent,
    handleStreamDelta,
    handleToolActivity,
    handleExecutionState,
    handleCommandApproval,
    handleRoutingDecision,
    handleSnapshot,
    setDecisionBanner,
    setMiniVisible,
  ]);

  return (
    <div className="h-screen w-screen overflow-hidden flex flex-col bg-light-surface text-light-on-surface">
      <WindowHeader />

      {/* Three-Pane Desktop Workspace */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {showSidebar && <WorkspaceSidebar />}

        <main className="flex-1 bg-light-surface flex flex-col justify-between min-w-0 min-h-0">
          <ConversationTimeline />
          <MessageComposer />
        </main>

        <div
          aria-hidden={!showInspector}
          className={`shrink-0 overflow-hidden transition-[width,opacity] duration-200 ease-out ${
            showInspector
              ? "w-[272px] xl:w-[296px] opacity-100"
              : "w-0 opacity-0 pointer-events-none"
          }`}
        >
          <InspectorPanel />
        </div>
      </div>

      <AgentSettingsModal />
      <ContextSnapshotModal />
      <FilePickerModal />
    </div>
  );
}

export default App;
