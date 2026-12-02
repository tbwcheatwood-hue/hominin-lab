import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { Button, Field, Notice, SelectInput, TextInput } from "../../components/ui";
import { api } from "../../services/api";
import { useSession, useSpecimen } from "../../stores/session";
import type { ChatMessage } from "../../types";

export function DocentWorkspace() {
  const data = useSession((state) => state.data);
  const reload = useSession((state) => state.reload);
  const specimen = useSpecimen();
  const [providerId, setProviderId] = useState(data?.providers[0]?.id ?? "");
  const [conversationId, setConversationId] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [streaming, setStreaming] = useState("");
  const [tools, setTools] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const provider = data?.providers.find((item) => item.id === providerId);

  useEffect(() => {
    const unlisten: Promise<() => void>[] = [
      listen<{ conversationId: string; text: string }>("ai-token", (event) => {
        if (event.payload.conversationId === conversationId || conversationId == null) {
          setStreaming((value) => value + event.payload.text);
        }
      }),
      listen<{ conversationId: string; name: string }>("ai-tool", (event) => {
        setTools((value) => [...value, event.payload.name]);
      }),
      listen<{ message: string }>("ai-status", (event) => setTools((value) => [...value, event.payload.message])),
      listen<{ message: string }>("ai-error", (event) => {
        setBusy(false);
        setTools((value) => [...value, event.payload.message]);
      }),
      listen("ai-done", () => {
        setBusy(false);
        setStreaming("");
        if (conversationId) void api.getConversation(conversationId).then((conversation) => setMessages(conversation.messages));
      }),
    ];
    return () => {
      void Promise.all(unlisten).then((fns) => fns.forEach((fn) => fn()));
    };
  }, [conversationId]);

  async function send() {
    if (!providerId || !draft.trim()) return;
    setBusy(true);
    setTools([]);
    const id = await api.sendMessage({
      conversationId,
      providerId,
      content: draft,
      specimenIds: specimen ? [specimen.id] : [],
      comparisonId: null,
    });
    setConversationId(id);
    setMessages((value) => [...value, { id: "local", role: "user", content: draft, toolName: null, createdAt: "" }]);
    setDraft("");
    setStreaming("");
  }

  async function test() {
    if (!providerId) return;
    const result = await api.testProvider(providerId);
    await reload();
    setTools([String(result.note ?? "Connection test finished.")]);
  }

  return (
    <div className="grid h-full grid-cols-[240px_1fr]">
      <aside className="space-y-3 border-r border-line p-3">
        <Field label="Provider">
          <SelectInput value={providerId} onChange={(event) => setProviderId(event.target.value)}>
            {data?.providers.map((item) => <option key={item.id} value={item.id}>{item.name}</option>)}
          </SelectInput>
        </Field>
        <p className="text-muted">{provider?.baseUrl}</p>
        <p className="text-muted">{provider?.lastError || (provider?.lastOk ? "Last test reached the server." : "Not tested. The rest of the lab does not need this provider.")}</p>
        <Field label="Model">
          <TextInput
            value={provider?.model ?? ""}
            onChange={(event) => provider && void api.saveProvider({ ...provider, model: event.target.value }).then(() => reload())}
          />
        </Field>
        <div className="flex gap-1">
          <Button onClick={() => void test()}>Test connection</Button>
          <Button onClick={() => providerId && void api.listModels(providerId).then(async (models) => {
            if (provider && models[0]) await api.saveProvider({ ...provider, model: models[0] });
            await reload();
            setTools(models);
          })}>List models</Button>
        </div>
        <Button onClick={() => { setConversationId(null); setMessages([]); setStreaming(""); }}>New conversation</Button>
        {conversationId ? <Button onClick={() => void api.clearConversation(conversationId).then(() => setMessages([]))}>Clear</Button> : null}
        <Notice>Answers should stay inside stored records and tool results. If the provider is off, this page fails and the museum does not.</Notice>
      </aside>
      <div className="flex min-h-0 flex-col">
        <div className="min-h-0 flex-1 space-y-3 overflow-auto p-4">
          <p className="text-muted">Attached specimen: {specimen?.specimenCode ?? "none"}.</p>
          {messages.map((message) => (
            <article key={message.id + message.createdAt} className="border-b border-line pb-2">
              <p className="text-[11px] uppercase tracking-wide text-muted">{message.role}{message.toolName ? ` · ${message.toolName}` : ""}</p>
              <p className="whitespace-pre-wrap">{message.content}</p>
              <Button onClick={() => void navigator.clipboard.writeText(message.content)}>Copy</Button>
            </article>
          ))}
          {streaming ? <p className="whitespace-pre-wrap">{streaming}</p> : null}
          {tools.length > 0 ? <p className="text-muted">Tools and status: {tools.join(" · ")}</p> : null}
        </div>
        <div className="flex gap-2 border-t border-line p-3">
          <TextInput value={draft} onChange={(event) => setDraft(event.target.value)} onKeyDown={(event) => { if (event.key === "Enter") void send(); }} placeholder="Ask about the selected specimen" />
          <Button onClick={() => void send()} disabled={busy}>Send</Button>
          <Button onClick={() => conversationId && void api.cancelGeneration(conversationId)} disabled={!busy}>Stop</Button>
        </div>
      </div>
    </div>
  );
}
