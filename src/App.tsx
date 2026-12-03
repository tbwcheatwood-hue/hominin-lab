import { Component, Suspense, lazy, type ErrorInfo, type ReactNode, useEffect } from "react";
import { Shell } from "./components/layout/Shell";
import { Button } from "./components/ui";
import { useSession } from "./stores/session";

const MuseumWorkspace = lazy(() =>
  import("./workspaces/museum/MuseumWorkspace").then((m) => ({ default: m.MuseumWorkspace })),
);
const LaboratoryWorkspace = lazy(() =>
  import("./workspaces/laboratory/LaboratoryWorkspace").then((m) => ({ default: m.LaboratoryWorkspace })),
);
const ComparativeWorkspace = lazy(() =>
  import("./workspaces/comparative/ComparativeWorkspace").then((m) => ({ default: m.ComparativeWorkspace })),
);
const MorphometricsWorkspace = lazy(() =>
  import("./workspaces/morphometrics/MorphometricsWorkspace").then((m) => ({ default: m.MorphometricsWorkspace })),
);
const EvolutionWorkspace = lazy(() =>
  import("./workspaces/evolution/EvolutionWorkspace").then((m) => ({ default: m.EvolutionWorkspace })),
);
const ResearchWorkspace = lazy(() =>
  import("./workspaces/research/ResearchWorkspace").then((m) => ({ default: m.ResearchWorkspace })),
);
const DocentWorkspace = lazy(() =>
  import("./workspaces/docent/DocentWorkspace").then((m) => ({ default: m.DocentWorkspace })),
);
const LibraryWorkspace = lazy(() =>
  import("./workspaces/library/LibraryWorkspace").then((m) => ({ default: m.LibraryWorkspace })),
);
const SettingsWorkspace = lazy(() =>
  import("./workspaces/settings/SettingsWorkspace").then((m) => ({ default: m.SettingsWorkspace })),
);

class WorkspaceBoundary extends Component<
  { resetKey: string; children: ReactNode },
  { error: Error | null }
> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidUpdate(prevProps: { resetKey: string }) {
    if (prevProps.resetKey !== this.props.resetKey && this.state.error) {
      this.setState({ error: null });
    }
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Workspace render error:", error, info.componentStack);
  }

  render() {
    if (this.state.error) {
      return (
        <div className="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
          <p className="text-danger">This workspace encountered a rendering error: {this.state.error.message}</p>
          <p className="text-muted">Your local database and archived specimen files were not modified.</p>
          <Button onClick={() => this.setState({ error: null })}>Reload workspace</Button>
        </div>
      );
    }
    return this.props.children;
  }
}

export default function App() {
  const boot = useSession((state) => state.boot);
  const error = useSession((state) => state.error);
  const workspace = useSession((state) => state.workspace);
  const data = useSession((state) => state.data);
  useEffect(() => {
    void boot();
  }, [boot]);
  if (error) {
    return (
      <div className="grid h-full place-items-center p-8 text-danger">
        <div className="space-y-3 text-center">
          <p>{error}</p>
          <Button onClick={() => void boot()}>Retry</Button>
        </div>
      </div>
    );
  }
  if (!data) {
    return <div className="grid h-full place-items-center text-muted">Opening the local database…</div>;
  }
  return (
    <Shell>
      <WorkspaceBoundary resetKey={workspace}>
        <Suspense fallback={<div className="grid h-full place-items-center text-muted">Loading workspace…</div>}>
          {workspace === "museum" ? <MuseumWorkspace /> : null}
          {workspace === "laboratory" ? <LaboratoryWorkspace /> : null}
          {workspace === "comparative" ? <ComparativeWorkspace /> : null}
          {workspace === "morphometrics" ? <MorphometricsWorkspace /> : null}
          {workspace === "evolution" ? <EvolutionWorkspace /> : null}
          {workspace === "research" ? <ResearchWorkspace /> : null}
          {workspace === "docent" ? <DocentWorkspace /> : null}
          {workspace === "library" ? <LibraryWorkspace /> : null}
          {workspace === "settings" ? <SettingsWorkspace /> : null}
        </Suspense>
      </WorkspaceBoundary>
    </Shell>
  );
}
