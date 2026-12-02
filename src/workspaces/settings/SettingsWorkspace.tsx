import { useState } from "react";
import { Button, Field, Notice, TextInput } from "../../components/ui";
import { detectGpu, type GraphicsPreset } from "../../engine/gpu";
import { api } from "../../services/api";
import { useSession } from "../../stores/session";

export function SettingsWorkspace() {
  const data = useSession((state) => state.data);
  const reload = useSession((state) => state.reload);
  const setMessage = useSession((state) => state.setMessage);
  const [gpu] = useState(() => detectGpu());
  const [backups, setBackups] = useState<string[]>([]);
  const [url, setUrl] = useState("http://127.0.0.1:1234/v1");
  const [name, setName] = useState("LAN endpoint");

  async function chooseGraphics(preset: GraphicsPreset | "auto") {
    await api.setSetting("graphics", preset);
    await api.setSetting("graphicsUserSet", preset !== "auto");
    await reload();
    setMessage(preset === "auto" ? "Graphics will use the balanced preset unless WebGL is missing." : `Graphics preset: ${preset}. No restart required.`);
  }

  return (
    <div className="grid h-full grid-cols-2 gap-px overflow-auto bg-line">
      <section className="space-y-3 bg-canvas p-4">
        <h2 className="text-[11px] uppercase tracking-wide text-muted">Graphics</h2>
        <p>WebGL: {gpu.version}</p>
        <p>Renderer: {gpu.renderer ?? "not exposed"}</p>
        <p>Max texture size: {gpu.maxTextureSize ?? "not exposed"}</p>
        <p>deviceMemory: {gpu.deviceMemoryGb ?? "not exposed"} GB</p>
        <p>hardwareConcurrency: {gpu.hardwareConcurrency ?? "not exposed"}</p>
        <p className="text-muted">{gpu.note}</p>
        <p>Suggested from what was exposed: {gpu.suggested}. Current: {String(data?.settings.graphics ?? "auto")}</p>
        <div className="flex flex-wrap gap-1">
          {(["auto", "low", "balanced", "high", "ultra"] as const).map((preset) => (
            <Button key={preset} onClick={() => void chooseGraphics(preset)}>{preset}</Button>
          ))}
        </div>
        <Notice>Screen-space ambient occlusion is not enabled. Use the raking light in the laboratory to read surface relief. Video memory is not guessed.</Notice>
      </section>
      <section className="space-y-3 bg-canvas p-4">
        <h2 className="text-[11px] uppercase tracking-wide text-muted">Storage</h2>
        <p className="break-all">{data?.storage.root}</p>
        <p className="break-all text-muted">{data?.storage.databasePath}</p>
        {data?.storage.recoveryNote ? <p className="text-warn">{data.storage.recoveryNote}</p> : null}
        <Button onClick={() => void api.backupDatabase().then((path) => setMessage(`Backup written to ${path}`))}>Back up database</Button>
        <Button onClick={() => void api.listBackups().then(setBackups)}>Show backups</Button>
        {backups.map((path) => (
          <div key={path} className="flex items-center justify-between gap-2">
            <span className="truncate text-muted">{path}</span>
            <Button onClick={() => {
              if (window.confirm("Replace the current database with this backup? A pre-restore copy is written first.")) {
                void api.restoreDatabase(path).then(() => reload());
              }
            }}>Restore</Button>
          </div>
        ))}
      </section>
      <section className="space-y-3 bg-canvas p-4">
        <h2 className="text-[11px] uppercase tracking-wide text-muted">AI endpoints</h2>
        <p className="text-muted">LM Studio and Ollama are preconfigured for localhost. Custom endpoints are requested only by the Rust client after you save them. The webview is not given general network access.</p>
        {data?.providers.map((provider) => (
          <div key={provider.id} className="border border-line p-2">
            <p>{provider.name} · {provider.kind}</p>
            <TextInput value={provider.baseUrl} onChange={(event) => void api.saveProvider({ ...provider, baseUrl: event.target.value }).then(() => reload())} />
            <Field label="Temperature">
              <input type="range" min="0" max="1.5" step="0.05" value={provider.temperature} onChange={(event) => void api.saveProvider({ ...provider, temperature: Number(event.target.value) }).then(() => reload())} />
            </Field>
          </div>
        ))}
        <Field label="New endpoint name"><TextInput value={name} onChange={(event) => setName(event.target.value)} /></Field>
        <Field label="Base URL"><TextInput value={url} onChange={(event) => setUrl(event.target.value)} /></Field>
        <Button onClick={() => void api.saveProvider({
          kind: "openai_compat",
          name,
          baseUrl: url,
          model: null,
          temperature: 0.2,
          contextWindow: null,
          timeoutMs: 60000,
          enabled: true,
        }).then(() => reload())}>Add OpenAI-compatible endpoint</Button>
      </section>
      <section className="space-y-3 bg-canvas p-4">
        <h2 className="text-[11px] uppercase tracking-wide text-muted">Offline</h2>
        <p>Catalog text, schematics, imports, measurements, references, and notes are local. Network is used only when you test or message an AI endpoint, or open a DOI link yourself.</p>
        <p className="text-muted">Bundled crania are generated illustrations. They are not scans of TM 266, KNM-ER 1813, KNM-ER 3733, La Ferrassie 1, or AL 288-1.</p>
      </section>
    </div>
  );
}
