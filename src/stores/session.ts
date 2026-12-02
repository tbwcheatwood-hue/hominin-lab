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
      set({
        data,
        error: null,
        workspace,
        selectedId: data.recent[0] ?? data.specimens[0]?.id ?? null,
      });
    } catch (error) {
      set({ error: error instanceof Error ? error.message : String(error) });
    }
  },
  reload: async () => {
    const data = await api.bootstrap();
    set({ data, selectedId: get().selectedId ?? data.specimens[0]?.id ?? null });
  },
  setWorkspace: (workspace) => {
    set({ workspace });
    void api.setSetting("workspace", workspace);
  },
  select: async (id) => {
    set({ selectedId: id });
    await api.touchRecent(id);
    const data = get().data;
    if (!data) return;
    set({ data: { ...data, recent: [id, ...data.recent.filter((item) => item !== id)].slice(0, 12) } });
  },
  replaceSpecimen: (specimen) => {
    const data = get().data;
    if (!data) return;
    set({
      data: {
        ...data,
        specimens: data.specimens.map((item) => (item.id === specimen.id ? specimen : item)),
      },
    });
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
