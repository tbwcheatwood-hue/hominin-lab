import type { ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect } from "react";
import { api } from "../../services/api";
import { useSession } from "../../stores/session";
import type { Workspace } from "../../types";

const NAV: { id: Workspace; label: string }[] = [
  { id: "museum", label: "Museum" },
  { id: "laboratory", label: "Laboratory" },
  { id: "comparative", label: "Comparative" },
  { id: "morphometrics", label: "Morphometrics" },
  { id: "evolution", label: "Evolution" },
  { id: "research", label: "Research" },
  { id: "docent", label: "AI Docent" },
  { id: "library", label: "Library" },
  { id: "settings", label: "Settings" },
];

export function Shell({ children }: { children: ReactNode }) {
  const workspace = useSession((state) => state.workspace);
  const setWorkspace = useSession((state) => state.setWorkspace);
  const online = useSession((state) => state.online);
  const setOnline = useSession((state) => state.setOnline);
  const message = useSession((state) => state.message);
  const data = useSession((state) => state.data);

  useEffect(() => {
    const on = () => setOnline(true);
    const off = () => setOnline(false);
    window.addEventListener("online", on);
    window.addEventListener("offline", off);
    return () => {
      window.removeEventListener("online", on);
      window.removeEventListener("offline", off);
    };
  }, [setOnline]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement) return;
      const index = Number(event.key) - 1;
      if (index >= 0 && index < NAV.length) setWorkspace(NAV[index].id);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [setWorkspace]);

  useEffect(() => {
    let timer = 0;
    const save = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(async () => {
        const win = getCurrentWindow();
        const [position, size, maximized] = await Promise.all([
          win.outerPosition(),
          win.outerSize(),
          win.isMaximized(),
        ]);
        await api.setSetting("window", {
          x: position.x,
          y: position.y,
          width: size.width,
          height: size.height,
          maximized,
        });
      }, 400);
    };
    let unlisten: (() => void) | undefined;
    void getCurrentWindow().onResized(save).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "drop") {
          window.dispatchEvent(new CustomEvent("hominin-drop", { detail: event.payload.paths }));
        }
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => unlisten?.();
  }, []);

  return (
    <div className="flex h-full flex-col bg-canvas text-ink">
      <header className="drag flex h-9 items-center gap-3 border-b border-line px-3">
        <span className="text-[12px] tracking-wide">Hominin Lab</span>
        <span className="text-muted">{NAV.find((item) => item.id === workspace)?.label}</span>
        <div className="no-drag ml-auto flex">
          <WindowButton label="–" onClick={() => void getCurrentWindow().minimize()} />
          <WindowButton label="□" onClick={() => void getCurrentWindow().toggleMaximize()} />
          <WindowButton label="×" onClick={() => void getCurrentWindow().close()} />
        </div>
      </header>
      <div className="flex min-h-0 flex-1">
        <nav className="flex w-40 shrink-0 flex-col border-r border-line py-2">
          {NAV.map((item, index) => (
            <button
              key={item.id}
              className={`px-3 py-1.5 text-left ${workspace === item.id ? "bg-panel-2 text-ink" : "text-muted"}`}
              onClick={() => setWorkspace(item.id)}
            >
              <span className="mr-2 text-[10px]">{index + 1}</span>
              {item.label}
            </button>
          ))}
        </nav>
        <main className="min-w-0 flex-1">{children}</main>
      </div>
      <footer className="flex h-7 items-center gap-4 border-t border-line px-3 text-[11px] text-muted">
        <span>{online ? "Network: online" : "Network: offline"}</span>
        <span>Library and laboratory do not require the network.</span>
        <span>{data ? `${data.storage.importedCount} imported · ${data.storage.bundledCount} catalog` : "Opening database…"}</span>
        <span className="ml-auto truncate">{message}</span>
      </footer>
    </div>
  );
}

function WindowButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <button className="no-drag h-9 w-10 text-muted hover:bg-panel-2 hover:text-ink" onClick={onClick}>
      {label}
    </button>
  );
}
