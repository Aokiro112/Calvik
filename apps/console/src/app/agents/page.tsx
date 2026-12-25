"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface AgentItem {
  id: string;
  name: string;
  system_prompt: string;
  stt_provider: string;
  llm_provider: string;
  llm_model: string;
  tts_provider: string;
  vad_threshold: number;
  barge_in_enabled: boolean;
}

export default function AgentsPage() {
  const [agents, setAgents] = useState<AgentItem[]>([]);
  const [name, setName] = useState("");
  const [prompt, setPrompt] = useState("");
  const [stt, setStt] = useState("deepgram");
  const [llm, setLlm] = useState("openai");
  const [llmModel, setLlmModel] = useState("gpt-4o-mini");
  const [tts, setTts] = useState("elevenlabs");
  const [bargeIn, setBargeIn] = useState(true);
  const [testInputs, setTestInputs] = useState<Record<string, string>>({});
  const [testOutputs, setTestOutputs] = useState<Record<string, string>>({});
  const [testingId, setTestingId] = useState<string | null>(null);
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ agents: AgentItem[] }>("/v1/agents");
    setAgents(res.agents);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    setErr("");
    try {
      await apiFetch("/v1/agents", {
        method: "POST",
        body: JSON.stringify({
          name,
          system_prompt: prompt,
          stt_provider: stt,
          llm_provider: llm,
          llm_model: llmModel,
          tts_provider: tts,
          barge_in_enabled: bargeIn,
        }),
      });
      setName("");
      setPrompt("");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to create agent");
    }
  }

  async function handleDelete(id: string) {
    if (!window.confirm("Delete this Voice AI Agent configuration?")) return;
    setErr("");
    try {
      await apiFetch(`/v1/agents/${id}`, { method: "DELETE" });
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to delete agent");
    }
  }

  async function handleTestTurn(id: string) {
    const message = (testInputs[id] || "").trim();
    if (!message) {
      setErr("Enter a test message before running live LLM inference.");
      return;
    }
    setErr("");
    setTestingId(id);
    try {
      const res = await apiFetch<Record<string, unknown>>(`/v1/agents/${id}/test`, {
        method: "POST",
        body: JSON.stringify({ message }),
      });
      setTestOutputs((prev) => ({ ...prev, [id]: JSON.stringify(res, null, 2) }));
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Live AI test turn failed");
    } finally {
      setTestingId(null);
    }
  }

  return (
    <ConsoleShell title="Voice AI Agents" subtitle="Configure live LiveKit Agents (STT, LLM, TTS, Silero VAD) backed by your API keys in Providers Vault or .env.">
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <form onSubmit={handleCreate} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-3">
        <div className="grid grid-cols-1 md:grid-cols-5 gap-3">
          <div>
            <label htmlFor="ag-name" className="block text-xs font-medium mb-1">Agent Name</label>
            <input id="ag-name" required value={name} onChange={(e) => setName(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs" placeholder="Support Concierge" />
          </div>
          <div>
            <label htmlFor="ag-stt" className="block text-xs font-medium mb-1">STT Provider</label>
            <select id="ag-stt" value={stt} onChange={(e) => setStt(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
              <option value="deepgram">deepgram</option>
              <option value="openai">openai (whisper-1)</option>
              <option value="mock">mock (Local Simulator)</option>
            </select>
          </div>
          <div>
            <label htmlFor="ag-llm" className="block text-xs font-medium mb-1">LLM Provider</label>
            <select id="ag-llm" value={llm} onChange={(e) => setLlm(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
              <option value="openai">openai</option>
              <option value="mock">mock (Local Simulator)</option>
            </select>
          </div>
          <div>
            <label htmlFor="ag-model" className="block text-xs font-medium mb-1">LLM Model</label>
            <input id="ag-model" required value={llmModel} onChange={(e) => setLlmModel(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs font-mono" placeholder="gpt-4o-mini" />
          </div>
          <div>
            <label htmlFor="ag-tts" className="block text-xs font-medium mb-1">TTS Provider</label>
            <select id="ag-tts" value={tts} onChange={(e) => setTts(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
              <option value="elevenlabs">elevenlabs</option>
              <option value="openai">openai (tts-1)</option>
              <option value="mock">mock (Local Simulator)</option>
            </select>
          </div>
        </div>
        <div>
          <label htmlFor="ag-prompt" className="block text-xs font-medium mb-1">System Prompt</label>
          <textarea id="ag-prompt" required rows={2} value={prompt} onChange={(e) => setPrompt(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs" placeholder="Describe the agent's role, tone, and instructions..." />
        </div>
        <div className="flex items-center justify-between">
          <label className="inline-flex items-center gap-2 text-xs">
            <input type="checkbox" checked={bargeIn} onChange={(e) => setBargeIn(e.target.checked)} />
            Enable VAD barge-in interruption handling
          </label>
          <button type="submit" className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
            Create Voice Agent
          </button>
        </div>
      </form>

      {agents.length === 0 ? (
        <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-6 text-xs text-[#63625f]">
          No Voice AI Agents configured yet. Create one above and attach your OpenAI / Deepgram / ElevenLabs API keys in Providers Vault or .env.
        </div>
      ) : (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {agents.map((a) => (
            <div key={a.id} className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-2.5">
              <div className="flex items-center justify-between">
                <div className="font-semibold text-sm">{a.name}</div>
                <button type="button" onClick={() => handleDelete(a.id)} className="text-xs text-[#A54E46] underline">
                  Delete
                </button>
              </div>
              <p className="text-xs text-[#63625f]">{a.system_prompt}</p>
              <div className="text-[11px] font-mono bg-[#e9e2d4] px-2.5 py-1.5 rounded">
                STT: {a.stt_provider} · LLM: {a.llm_provider}/{a.llm_model} · TTS: {a.tts_provider} · barge-in: {String(a.barge_in_enabled)}
              </div>
              <div className="flex gap-2 pt-1">
                <input
                  value={testInputs[a.id] || ""}
                  onChange={(e) => setTestInputs((prev) => ({ ...prev, [a.id]: e.target.value }))}
                  placeholder="Ask this AI agent a test prompt..."
                  className="flex-1 rounded border border-black/20 bg-white px-2.5 py-1.5 text-xs"
                />
                <button
                  type="button"
                  disabled={testingId === a.id}
                  onClick={() => handleTestTurn(a.id)}
                  className="px-3 py-1.5 rounded bg-[#28282A] text-[#F4EDDE] text-xs disabled:opacity-50"
                >
                  {testingId === a.id ? "Running..." : "Test AI"}
                </button>
              </div>
              {testOutputs[a.id] && (
                <pre className="p-2.5 rounded bg-[#28282A] text-[#F4EDDE] text-[11px] overflow-x-auto">{testOutputs[a.id]}</pre>
              )}
            </div>
          ))}
        </div>
      )}
    </ConsoleShell>
  );
}
