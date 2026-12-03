import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { Button, Field, Notice, SelectInput, TextInput } from "../../components/ui";
import { api } from "../../services/api";
import { useSession, useSpecimen } from "../../stores/session";
import { specimenLabel, type ChatMessage, type Conversation } from "../../types";

function errText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function DocentWorkspace() {
  const data = useSession((state) => state.data);
  const reload = useSession((state) => state.reload);
  const setMessage = useSession((state) => state.setMessage);
  const specimen = useSpecimen();
  const [providerId, setProviderId] = useState(data?.providers[0]?.id ?? "");
  const [modelDraft, setModelDraft] = useState("");
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [conversationId, setConversationId] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [streaming, setStreaming] = useState("");
  const [tools, setTools] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);

  const conversationIdRef = useRef<string | null>(null);
  conversationIdRef.current = conversationId;

  const provider = data?.providers.find((item) => item.id === providerId) ?? data?.providers[0];

  useEffect(() => {
    if (!providerId && data?.providers[0]?.id) {
      setProviderId(data.providers[0].id);
    }
  }, [data?.providers, providerId]);

  useEffect(() => {
    setModelDraft(provider?.model ?? "");
  }, [provider?.id, provider?.model]);

  async function refreshConversations() {
    try {
      setConversations(await api.listConversations());
    } catch (error) {
      setMessage(errText(error));
    }
  }

  useEffect(() => {
    void refreshConversations();
  }, []);

  // Register Tauri AI stream listeners ONCE so creating a new conversation never drops initial events.
  useEffect(() => {
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const registrations = [
      listen<{ conversationId: string; text: string }>("ai-token", (event) => {
        const active = conversationIdRef.current;
        if (active == null || event.payload.conversationId === active) {
          setStreaming((value) => value + event.payload.text);
        }
      }),
      listen<{ conversationId: string; name: string }>("ai-tool", (event) => {
        const active = conversationIdRef.current;
        if (active == null || event.payload.conversationId === active) {
          setTools((value) => [...value, event.payload.name]);
        }
      }),
      listen<{ conversationId?: string; message: string }>("ai-status", (event) => {
        const active = conversationIdRef.current;
        if (!event.payload.conversationId || active == null || event.payload.conversationId === active) {
          setTools((value) => [...value, event.payload.message]);
        }
      }),
      listen<{ conversationId?: string; message: string }>("ai-error", (event) => {
        const active = conversationIdRef.current;
        if (!event.payload.conversationId || active == null || event.payload.conversationId === active) {
          setBusy(false);
          setTools((value) => [...value, event.payload.message]);
          setMessage(event.payload.message);
        }
      }),
      listen<{ conversationId?: string }>("ai-done", (event) => {
        const targetId = event.payload.conversationId ?? conversationIdRef.current;
        const active = conversationIdRef.current;
        if (active != null && targetId && targetId !== active) return;
        setBusy(false);
        setStreaming("");
        if (targetId) {
          void api
            .getConversation(targetId)
            .then((conversation) => setMessages(conversation.messages))
            .catch(() => {});
        }
        void api
          .listConversations()
          .then(setConversations)
          .catch(() => {});
      }),
    ];
    for (const reg of registrations) {
      void reg
        .then((fn) => {
          if (disposed) fn();
          else unlisteners.push(fn);
        })
        .catch(() => {});
    }
    return () => {
      disposed = true;
      for (const fn of unlisteners) fn();
    };
  }, [setMessage]);

  async function saveModel(nextModel: string) {
    if (!provider) return;
    const trimmed = nextModel.trim();
    if (trimmed === (provider.model ?? "")) return;
    try {
      await api.saveProvider({ ...provider, model: trimmed || null });
      await reload();
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function openConversation(id: string) {
    try {
      const conv = await api.getConversation(id);
      setConversationId(conv.id);
      conversationIdRef.current = conv.id;
      setMessages(conv.messages);
      setStreaming("");
      setTools([]);
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function removeConversation(id: string) {
    try {
      await api.deleteConversation(id);
      if (conversationId === id) {
        setConversationId(null);
        conversationIdRef.current = null;
        setMessages([]);
        setStreaming("");
      }
      await refreshConversations();
    } catch (error) {
      setMessage(errText(error));
    }
  }

  async function send() {
    if (!provider || !draft.trim() || busy) return;
    if (modelDraft.trim() !== (provider.model ?? "")) {
      await saveModel(modelDraft);
    }
    const text = draft;
    setBusy(true);
    setTools([]);
    setStreaming("");
    try {
      const id = await api.sendMessage({
        conversationId,
        providerId: provider.id,
        content: text,
        specimenIds: specimen ? [specimen.id] : [],
        comparisonId: null,
      });
      setConversationId(id);
      conversationIdRef.current = id;
      setMessages((value) => [
        ...value,
        { id: `local-${Date.now()}`, role: "user", content: text, toolName: null, createdAt: "" },
      ]);
      setDraft("");
      void refreshConversations();
    } catch (error) {
      setBusy(false);
      const msg = errText(error);
      setTools([msg]);
      setMessage(msg);
    }
  }

  async function test() {
    if (!provider) return;
    if (modelDraft.trim() !== (provider.model ?? "")) {
      await saveModel(modelDraft);
    }
    try {
      const result = await api.testProvider(provider.id);
      await reload();
      const note = String(result.note ?? "Connection test finished.");
      setTools([note]);
      setMessage(note);
    } catch (error) {
      await reload();
      const msg = errText(error);
      setTools([msg]);
      setMessage(msg);
    }
  }

  async function fetchModels() {
    if (!provider) return;
    try {
      const models = await api.listModels(provider.id);
      if (models[0] && !modelDraft.trim()) {
        await api.saveProvider({ ...provider, model: models[0] });
        setModelDraft(models[0]);
        await reload();
      }
      setTools(models.length > 0 ? models : ["No models returned by endpoint."]);
    } catch (error) {
      const msg = errText(error);
      setTools([msg]);
      setMessage(msg);
    }
  }

  return (
    <div className="grid h-full grid-cols-[260px_1fr]">
      <aside className="space-y-3 overflow-auto border-r border-line p-3">
        <Field label="Provider">
          <SelectInput value={provider?.id ?? ""} onChange={(event) => setProviderId(event.target.value)}>
            {data?.providers.map((item) => (
              <option key={item.id} value={item.id}>
                {item.name}
              </option>
            ))}
          </SelectInput>
        </Field>
        <p className="break-all text-muted">{provider?.baseUrl}</p>
        <p className={provider?.lastOk === false ? "text-danger" : "text-muted"}>
          {provider?.lastError ||
            (provider?.lastOk
              ? "Last test reached the server."
              : "Not tested. The rest of the lab does not need this provider.")}
        </p>
        <Field label="Model">
          <div className="flex gap-1">
            <TextInput
              value={modelDraft}
              onChange={(event) => setModelDraft(event.target.value)}
              onBlur={() => void saveModel(modelDraft)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void saveModel(modelDraft);
              }}
            />
            <Button onClick={() => void saveModel(modelDraft)}>Save</Button>
          </div>
        </Field>
        <div className="flex flex-wrap gap-1">
          <Button onClick={() => void test()}>Test connection</Button>
          <Button onClick={() => void fetchModels()}>List models</Button>
        </div>
        <div className="flex gap-1">
          <Button
            onClick={() => {
              setConversationId(null);
              conversationIdRef.current = null;
              setMessages([]);
              setStreaming("");
              setTools([]);
            }}
          >
            New chat
          </Button>
          {conversationId ? (
            <Button
              onClick={() =>
                void api
                  .clearConversation(conversationId)
                  .then(() => {
                    setMessages([]);
                    void refreshConversations();
                  })
                  .catch((error: unknown) => setMessage(errText(error)))
              }
            >
              Clear
            </Button>
          ) : null}
        </div>
        <Notice>
          Answers should stay inside stored records and tool results. If the provider is off, this page fails and the museum does not.
        </Notice>
        <h3 className="text-[11px] uppercase tracking-wide text-muted">Conversations</h3>
        <div className="space-y-1">
          {conversations.length === 0 ? (
            <p className="text-muted">No saved conversations.</p>
          ) : (
            conversations.map((conv) => (
              <div key={conv.id} className="flex items-center gap-1">
                <button
                  className={`min-w-0 flex-1 truncate border border-line px-2 py-1 text-left ${conv.id === conversationId ? "bg-panel-2" : ""}`}
                  onClick={() => void openConversation(conv.id)}
                  title={conv.title}
                >
                  {conv.title}
                </button>
                <Button onClick={() => void removeConversation(conv.id)}>×</Button>
              </div>
            ))
          )}
        </div>
      </aside>
      <div className="flex min-h-0 flex-col">
        <div className="min-h-0 flex-1 space-y-3 overflow-auto p-4">
          <p className="text-muted">Attached specimen: {specimen ? specimenLabel(specimen) : "none"}.</p>
          {messages.map((message, index) => (
            <article key={`${message.id}-${index}`} className="border-b border-line pb-2">
              <p className="text-[11px] uppercase tracking-wide text-muted">
                {message.role}
                {message.toolName ? ` · ${message.toolName}` : ""}
              </p>
              <p className="whitespace-pre-wrap">{message.content}</p>
              <Button onClick={() => void navigator.clipboard.writeText(message.content).catch(() => {})}>
                Copy
              </Button>
            </article>
          ))}
          {streaming ? <p className="whitespace-pre-wrap">{streaming}</p> : null}
          {tools.length > 0 ? <p className="text-muted">Tools and status: {tools.join(" · ")}</p> : null}
        </div>
        <div className="flex gap-2 border-t border-line p-3">
          <TextInput
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.shiftKey) void send();
            }}
            placeholder="Ask about the selected specimen"
          />
          <Button onClick={() => void send()} disabled={busy || !draft.trim()}>
            Send
          </Button>
          <Button
            onClick={() =>
              conversationId &&
              void api.cancelGeneration(conversationId).catch((error: unknown) => setMessage(errText(error)))
            }
            disabled={!busy}
          >
            Stop
          </Button>
        </div>
      </div>
    </div>
  );
}
