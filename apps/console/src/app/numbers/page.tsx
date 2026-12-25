"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface NumberItem {
  id: string;
  e164_number: string;
  friendly_name: string;
  capabilities: string[];
  voice_agent_id: string | null;
}
interface AgentItem {
  id: string;
  name: string;
}

export default function NumbersPage() {
  const [numbers, setNumbers] = useState<NumberItem[]>([]);
  const [agents, setAgents] = useState<AgentItem[]>([]);
  const [e164, setE164] = useState("");
  const [friendly, setFriendly] = useState("");
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");

  async function load() {
    const [n, a] = await Promise.all([
      apiFetch<{ numbers: NumberItem[] }>("/v1/numbers"),
      apiFetch<{ agents: AgentItem[] }>("/v1/agents"),
    ]);
    setNumbers(n.numbers);
    setAgents(a.agents);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function handleProvision(e: React.FormEvent) {
    e.preventDefault();
    setErr("");
    setMsg("");
    try {
      await apiFetch("/v1/numbers", {
        method: "POST",
        body: JSON.stringify({ e164_number: e164, friendly_name: friendly, capabilities: ["sms", "whatsapp", "voice"] }),
      });
      setMsg(`Provisioned ${e164}`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to provision number");
    }
  }

  async function bindAgent(numId: string, agentId: string) {
    try {
      await apiFetch(`/v1/numbers/${numId}`, {
        method: "PATCH",
        body: JSON.stringify({ voice_agent_id: agentId || null }),
      });
      setMsg("Updated number voice agent routing.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Update failed");
    }
  }

  async function handleRelease(id: string) {
    if (!window.confirm("Release this phone number from project inventory?")) return;
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/v1/numbers/${id}`, { method: "DELETE" });
      setMsg("Released phone number.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Release failed");
    }
  }

  return (
    <ConsoleShell title="Phone Numbers" subtitle="Provision E.164 DIDs and bind inbound calls to Voice AI agents.">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <form onSubmit={handleProvision} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 flex flex-col sm:flex-row gap-3 items-end">
        <div className="flex-1">
          <label htmlFor="num-e164" className="block text-xs font-medium mb-1">E.164 Number</label>
          <input id="num-e164" required value={e164} onChange={(e) => setE164(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm font-mono" placeholder="+1..." />
        </div>
        <div className="flex-1">
          <label htmlFor="num-name" className="block text-xs font-medium mb-1">Friendly Name</label>
          <input id="num-name" required value={friendly} onChange={(e) => setFriendly(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm" placeholder="Main Inbound Line" />
        </div>
        <button type="submit" className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-sm font-medium">
          Provision number
        </button>
      </form>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Number</th>
              <th className="p-3">Label</th>
              <th className="p-3">Capabilities</th>
              <th className="p-3">Voice Agent</th>
              <th className="p-3">Actions</th>
            </tr>
          </thead>
          <tbody>
            {numbers.map((n) => (
              <tr key={n.id} className="border-b border-black/10">
                <td className="p-3 font-mono font-medium">{n.e164_number}</td>
                <td className="p-3">{n.friendly_name}</td>
                <td className="p-3 font-mono">{n.capabilities.join(", ")}</td>
                <td className="p-3">
                  <select
                    aria-label={`Assign voice agent for ${n.e164_number}`}
                    value={n.voice_agent_id || ""}
                    onChange={(e) => bindAgent(n.id, e.target.value)}
                    className="rounded border border-black/20 bg-white px-2 py-1 text-xs"
                  >
                    <option value="">Unassigned</option>
                    {agents.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
                  </select>
                </td>
                <td className="p-3">
                  <button type="button" onClick={() => handleRelease(n.id)} className="px-2.5 py-1 rounded border border-[#A54E46] text-[#A54E46] text-[11px]">
                    Release
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ConsoleShell>
  );
}
