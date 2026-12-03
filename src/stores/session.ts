import { create } from "zustand";
import { api } from "../services/api";
import type { Bootstrap, Specimen, Workspace } from "../types";

const WORKSPACES: Workspace[] = [
  "museum",
  "laboratory",
  "comparative",
  "morphometrics",
  "evolution",
  "research",
  "docent",
  "library",
  "settings",
];

type Session = {
  data: Bootstrap | null;
  error: string | null;
  workspace: Workspace;
  selectedId: string | null;
  message: string | null;
  online: boolean;
  boot: () => Promise<void>;
  reload: () => Promise<void>;
  setWorkspace: (workspace: Workspace) => void;
  select: (id: string) => Promise<void>;
  replaceSpecimen: (specimen: Specimen) => void;
  patch: (partial: Partial<Bootstrap>) => void;
  setMessage: (message: string | null) => void;
  setOnline: (online: boolean) => void;
};

function syncViewerContext(workspace: Workspace, selectedId: string | null, data: Bootstrap | null) {
  const specimen = data?.specimens.find((item) => item.id === selectedId) ?? null;
  const active = specimen?.meshes.find((mesh) => mesh.active) ?? specimen?.meshes[0] ?? null;
  void api
    .setViewerContext({
      workspace,
      selectedSpecimenId: specimen?.id ?? null,
      selectedTaxon: specimen?.taxon ?? null,
      selectedSpecimenCode: specimen?.specimenCode ?? null,
      activeMeshId: active?.id ?? null,
      activeMeshRole: active?.role ?? null,
    })
    .catch(() => {});
}

export const useSession = create<Session>((set, get) => ({
  data: null,
  error: null,
  workspace: "museum",
  selectedId: null,
  message: null,
  online: typeof navigator === "undefined" ? false : navigator.onLine,
  boot: async () => {
    try {
      const data = await api.bootstrap();
      const saved = data.settings.workspace;
      const workspace = WORKSPACES.includes(saved as Workspace) ? (saved as Workspace) : "museum";
      const validRecent = data.recent.find((id) => data.specimens.some((item) => item.id === id));
      const selectedId = validRecent ?? data.specimens[0]?.id ?? null;
      set({
        data,
        error: null,
        workspace,
        selectedId,
      });
      syncViewerContext(workspace, selectedId, data);
    } catch (error) {
      set({ error: error instanceof Error ? error.message : String(error) });
    }
  },
  reload: async () => {
    const data = await api.bootstrap();
    const current = get().selectedId;
    const stillExists = current != null && data.specimens.some((item) => item.id === current);
    const validRecent = data.recent.find((id) => data.specimens.some((item) => item.id === id));
    const selectedId = stillExists ? current : (validRecent ?? data.specimens[0]?.id ?? null);
    set({ data, selectedId });
    syncViewerContext(get().workspace, selectedId, data);
  },
  setWorkspace: (workspace) => {
    set({ workspace });
    void api.setSetting("workspace", workspace).catch(() => {});
    syncViewerContext(workspace, get().selectedId, get().data);
  },
  select: async (id) => {
    set({ selectedId: id });
    try {
      await api.touchRecent(id);
    } catch {
      // Non-fatal if specimen was just deleted concurrently.
    }
    const data = get().data;
    if (!data) return;
    const nextData = { ...data, recent: [id, ...data.recent.filter((item) => item !== id)].slice(0, 12) };
    set({ data: nextData });
    syncViewerContext(get().workspace, id, nextData);
  },
  replaceSpecimen: (specimen) => {
    const data = get().data;
    if (!data) return;
    const nextData = {
      ...data,
      specimens: data.specimens.map((item) => (item.id === specimen.id ? specimen : item)),
    };
    set({ data: nextData });
    if (get().selectedId === specimen.id) {
      syncViewerContext(get().workspace, specimen.id, nextData);
    }
  },
  patch: (partial) => {
    const data = get().data;
    if (!data) return;
    set({ data: { ...data, ...partial } });
  },
  setMessage: (message) => set({ message }),
  setOnline: (online) => set({ online }),
}));

export function useSpecimen(): Specimen | null {
  return useSession((state) => state.data?.specimens.find((item) => item.id === state.selectedId) ?? null);
}
