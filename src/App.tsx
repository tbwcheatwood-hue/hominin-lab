import { useEffect } from "react";
import { Shell } from "./components/layout/Shell";
import { useSession } from "./stores/session";
import { ComparativeWorkspace } from "./workspaces/comparative/ComparativeWorkspace";
import { MorphometricsWorkspace } from "./workspaces/morphometrics/MorphometricsWorkspace";
import { DocentWorkspace } from "./workspaces/docent/DocentWorkspace";
import { EvolutionWorkspace } from "./workspaces/evolution/EvolutionWorkspace";
import { LaboratoryWorkspace } from "./workspaces/laboratory/LaboratoryWorkspace";
import { LibraryWorkspace } from "./workspaces/library/LibraryWorkspace";
import { MuseumWorkspace } from "./workspaces/museum/MuseumWorkspace";
import { ResearchWorkspace } from "./workspaces/research/ResearchWorkspace";
import { SettingsWorkspace } from "./workspaces/settings/SettingsWorkspace";

export default function App() {
  const boot = useSession((state) => state.boot);
  const error = useSession((state) => state.error);
  const workspace = useSession((state) => state.workspace);
  const data = useSession((state) => state.data);
  useEffect(() => {
    void boot();
  }, [boot]);
  if (error) {
    return <div className="grid h-full place-items-center p-8 text-danger">{error}</div>;
  }
  if (!data) {
    return <div className="grid h-full place-items-center text-muted">Opening the local database…</div>;
  }
  return (
    <Shell>
      {workspace === "museum" ? <MuseumWorkspace /> : null}
      {workspace === "laboratory" ? <LaboratoryWorkspace /> : null}
      {workspace === "comparative" ? <ComparativeWorkspace /> : null}
      {workspace === "morphometrics" ? <MorphometricsWorkspace /> : null}
      {workspace === "evolution" ? <EvolutionWorkspace /> : null}
      {workspace === "research" ? <ResearchWorkspace /> : null}
      {workspace === "docent" ? <DocentWorkspace /> : null}
      {workspace === "library" ? <LibraryWorkspace /> : null}
      {workspace === "settings" ? <SettingsWorkspace /> : null}
    </Shell>
  );
}
