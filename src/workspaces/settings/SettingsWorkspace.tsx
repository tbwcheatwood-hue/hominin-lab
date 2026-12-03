import { useEffect, useState } from "react";
import { Button, Field, Notice, TextInput } from "../../components/ui";
import { detectGpu, type GraphicsPreset } from "../../engine/gpu";
import { api } from "../../services/api";
import { useSession } from "../../stores/session";
import type { Provider } from "../../types";

function errText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function SettingsWorkspace() {
  const data = useSession((state) => state.data);
  const reload = useSession((state) => state.reload);
  const setMessage = useSession((state) => state.setMessage);
  const [gpu] = useState(() => detectGpu());
  const [backups, setBackups] = useState<string[]>([]);
  const [url, setUrl] = useState("http://127.0.0.1:1234/v1");
  const [name, setName] = useState("LAN endpoint");
  const [draftUrls, setDraftUrls] = useState<Record<string, string>>({});
  const [draftTemps, setDraftTemps] = useState<Record<string, number>>({});

  useEffect(() => {
    const nextUrls: Record<string, string> = {};
    const nextTemps: Record<string, number> = {};
    for (const provider of data?.providers ?? []) {
      nextUrls[provider.id] = provider.baseUrl;
      nextTemps[provider.id] = provider.temperature;
    }
    setDraftUrls(nextUrls);
    setDraftTemps(nextTemps);
  }, [data?.providers]);

  useEffect(() => {
    void api
      .listBackups()
      .then(setBackups)
      .catch(() => {});
  }, []);

  async function chooseGraphics(preset: GraphicsPreset | "auto") {
    try {
      await api.setSetting("graphics", preset);
      await api.setSetting("graphicsUserSet", preset !== "auto");
      await reload();
      setMessage(
        preset === "auto"
          ? "Graphics will use the balanced preset unless WebGL is missing."
          : `Graphics preset: ${preset}. No restart required.`,
      );
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function backupNow() {
    try {
      const path = await api.backupDatabase();
      setBackups(await api.listBackups());
      setMessage(`Backup written to ${path}`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function refreshBackups() {
    try {
      const list = await api.listBackups();
      setBackups(list);
      setMessage(`Found ${list.length} backup file(s).`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function restoreBackup(path: string) {
    if (!window.confirm("Replace the current database with this backup? A pre-restore copy is written first.")) {
      return;
    }
    try {
      await api.restoreDatabase(path);
      await reload();
      setBackups(await api.listBackups());
      setMessage(`Restored database from ${path}.`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function saveProviderPatch(provider: Provider, patch: Partial<Provider>) {
    try {
      await api.saveProvider({ ...provider, ...patch });
      await reload();
      setMessage(`Saved endpoint "${provider.name}".`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function removeProvider(provider: Provider) {
    try {
      await api.deleteProvider(provider.id);
      await reload();
      setMessage(`Removed endpoint "${provider.name}".`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function addEndpoint() {
    try {
      await api.saveProvider({
        kind: "openai_compat",
        name,
        baseUrl: url,
        model: null,
        temperature: 0.2,
        contextWindow: null,
        timeoutMs: 60000,
        enabled: true,
      });
      await reload();
      setMessage(`Added OpenAI-compatible endpoint "${name}".`);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  const currentPreset = String(data?.settings.graphics ?? "auto");

  return (
    <div className="grid h-full grid-cols-2 gap-px overflow-auto bg-line">
      <section className="space-y-3 bg-canvas p-4">
        <h2 className="text-[11px] uppercase tracking-wide text-muted">Graphics</h2>
        <p>WebGL: {gpu.version}</p>
        <p>Renderer: {gpu.renderer ?? "not exposed"}</p>
        <p>Max texture size: {gpu.maxTextureSize ?? "not exposed"}</p>
        <p>deviceMemory: {gpu.deviceMemoryGb != null ? `${gpu.deviceMemoryGb} GB` : "not exposed"}</p>
        <p>hardwareConcurrency: {gpu.hardwareConcurrency ?? "not exposed"}</p>
        <p className="text-muted">{gpu.note}</p>
        <p>
          Suggested from what was exposed: {gpu.suggested}. Current: {currentPreset}
        </p>
        <div className="flex flex-wrap gap-1">
          {(["auto", "low", "balanced", "high", "ultra"] as const).map((preset) => (
            <Button
              key={preset}
              variant={currentPreset === preset ? "solid" : "ghost"}
              onClick={() => void chooseGraphics(preset)}
            >
              {preset}
            </Button>
          ))}
        </div>
        <Notice>
          Screen-space ambient occlusion is not enabled. Use the raking light in the laboratory to read surface relief. Video memory is not guessed.
        </Notice>
      </section>
      <section className="space-y-3 bg-canvas p-4">
        <h2 className="text-[11px] uppercase tracking-wide text-muted">Storage</h2>
        <p className="break-all">{data?.storage.root}</p>
        <p className="break-all text-muted">{data?.storage.databasePath}</p>
        {data?.storage.recoveryNote ? <p className="text-warn">{data.storage.recoveryNote}</p> : null}
        <div className="flex flex-wrap gap-1">
          <Button onClick={() => void backupNow()}>Back up database</Button>
          <Button onClick={() => void refreshBackups()}>Refresh backups</Button>
        </div>
        {backups.map((path) => (
          <div key={path} className="flex items-center justify-between gap-2">
            <span className="truncate text-muted" title={path}>
              {path}
            </span>
            <Button onClick={() => void restoreBackup(path)}>Restore</Button>
          </div>
        ))}
      </section>
      <section className="space-y-3 bg-canvas p-4">
        <h2 className="text-[11px] uppercase tracking-wide text-muted">AI endpoints</h2>
        <p className="text-muted">
          LM Studio and Ollama are preconfigured for localhost. Custom endpoints are requested only by the Rust client after you save them. The webview is not given general network access.
        </p>
        {data?.providers.map((provider) => {
          const isBuiltIn = provider.id === "provider-lmstudio" || provider.id === "provider-ollama";
          const draftUrl = draftUrls[provider.id] ?? provider.baseUrl;
          const draftTemp = draftTemps[provider.id] ?? provider.temperature;
          return (
            <div key={provider.id} className="space-y-2 border border-line p-2">
              <div className="flex items-center justify-between gap-2">
                <p>
                  {provider.name} · {provider.kind}
                </p>
                {!isBuiltIn ? (
                  <Button variant="danger" onClick={() => void removeProvider(provider)}>
                    Remove
                  </Button>
                ) : null}
              </div>
              <div className="flex gap-1">
                <TextInput
                  value={draftUrl}
                  onChange={(event) =>
                    setDraftUrls((current) => ({ ...current, [provider.id]: event.target.value }))
                  }
                />
                <Button
                  disabled={draftUrl.trim() === provider.baseUrl}
                  onClick={() => void saveProviderPatch(provider, { baseUrl: draftUrl })}
                >
                  Save URL
                </Button>
              </div>
              <Field label={`Temperature (${draftTemp.toFixed(2)})`}>
                <input
                  type="range"
                  min="0"
                  max="1.5"
                  step="0.05"
                  value={draftTemp}
                  onChange={(event) =>
                    setDraftTemps((current) => ({ ...current, [provider.id]: Number(event.target.value) }))
                  }
                  onPointerUp={() => {
                    if (draftTemp !== provider.temperature) {
                      void saveProviderPatch(provider, { temperature: draftTemp });
                    }
                  }}
                  onKeyUp={() => {
                    if (draftTemp !== provider.temperature) {
                      void saveProviderPatch(provider, { temperature: draftTemp });
                    }
                  }}
                />
              </Field>
            </div>
          );
        })}
        <Field label="New endpoint name">
          <TextInput value={name} onChange={(event) => setName(event.target.value)} />
        </Field>
        <Field label="Base URL">
          <TextInput value={url} onChange={(event) => setUrl(event.target.value)} />
        </Field>
        <Button onClick={() => void addEndpoint()}>Add OpenAI-compatible endpoint</Button>
      </section>
      <section className="space-y-3 bg-canvas p-4">
        <h2 className="text-[11px] uppercase tracking-wide text-muted">Offline</h2>
        <p>
          Catalog text, schematics, imports, measurements, references, and notes are local. Network is used only when you test or message an AI endpoint, or open a DOI link yourself.
        </p>
        <p className="text-muted">
          Bundled crania are generated illustrations. They are not scans of TM 266, KNM-ER 1813, KNM-ER 3733, La Ferrassie 1, or AL 288-1.
        </p>
      </section>
    </div>
  );
}
