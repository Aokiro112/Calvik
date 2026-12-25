"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface TrunkItem {
  id: string;
  pool_name: string;
  provider: string;
  priority: number;
  sip_uri: string;
  health_state: string;
  consecutive_failures: number;
  last_error: string | null;
}

interface AgentItem {
  id: string;
  name: string;
}

export default function ProgrammableVoicePage() {
  const [trunks, setTrunks] = useState<TrunkItem[]>([]);
  const [agents, setAgents] = useState<AgentItem[]>([]);
  const [fromAddr, setFromAddr] = useState("");
  const [toAddr, setToAddr] = useState("");
  const [agentId, setAgentId] = useState("");
  const [trunkUri, setTrunkUri] = useState("");
  const [trunkProv, setTrunkProv] = useState("telnyx");
  const [trunkPriority, setTrunkPriority] = useState("10");
  const [callOut, setCallOut] = useState<string>("");
  const [err, setErr] = useState("");

  async function load() {
    const [t, a] = await Promise.all([
      apiFetch<{ sip_trunks: TrunkItem[] }>("/v1/sip-trunks"),
      apiFetch<{ agents: AgentItem[] }>("/v1/agents"),
    ]);
    setTrunks(t.sip_trunks);
    setAgents(a.agents);
    if (!agentId && a.agents[0]) setAgentId(a.agents[0].id);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function handleDial(e: React.FormEvent) {
    e.preventDefault();
    setErr("");
    setCallOut("");
    try {
      const res = await apiFetch<Record<string, unknown>>("/v1/calls", {
        method: "POST",
        body: JSON.stringify({
          from: fromAddr,
          to: toAddr,
          voice_agent_id: agentId || undefined,
        }),
      });
      setCallOut(JSON.stringify(res, null, 2));
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to initiate call");
    }
  }

  async function handleAddTrunk(e: React.FormEvent) {
    e.preventDefault();
    setErr("");
    const parsedPri = Number.parseInt(trunkPriority, 10);
    try {
      await apiFetch("/v1/sip-trunks", {
        method: "POST",
        body: JSON.stringify({
          provider: trunkProv,
          priority: Number.isNaN(parsedPri) ? 10 : parsedPri,
          sip_uri: trunkUri,
        }),
      });
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to add SIP trunk");
    }
  }

  async function resetCircuit(id: string) {
    setErr("");
    try {
      await apiFetch(`/v1/sip-trunks/${id}/reset`, { method: "POST" });
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to reset trunk circuit");
    }
  }

  async function deleteTrunk(id: string) {
    if (!window.confirm("Remove this SIP trunk from routing pool?")) return;
    setErr("");
    try {
      await apiFetch(`/v1/sip-trunks/${id}`, { method: "DELETE" });
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to delete SIP trunk");
    }
  }

  return (
    <ConsoleShell
      title="Programmable Voice & SIP Failover"
      subtitle="Initiate calls with LiveKit room allocation, pre-auth ledger holds, and ordered SIP crankback trunks."
    >
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6 mb-6">
        <form onSubmit={handleDial} className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-3">
          <h2 className="text-sm font-semibold">Initiate Voice Call</h2>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label htmlFor="vc-from" className="block text-xs font-medium mb-1">From</label>
              <input id="vc-from" required value={fromAddr} onChange={(e) => setFromAddr(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs font-mono" placeholder="+1... (provisioned DID)" />
            </div>
            <div>
              <label htmlFor="vc-to" className="block text-xs font-medium mb-1">To</label>
              <input id="vc-to" required value={toAddr} onChange={(e) => setToAddr(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs font-mono" placeholder="+1... (callee E.164)" />
            </div>
          </div>
          <div>
            <label htmlFor="vc-agent" className="block text-xs font-medium mb-1">Voice AI Agent</label>
            <select id="vc-agent" value={agentId} onChange={(e) => setAgentId(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
              <option value="">Plain SIP Bridge (no agent)</option>
              {agents.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}
            </select>
          </div>
          <button type="submit" className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
            Place call
          </button>
          {callOut && (
            <pre className="p-3 rounded bg-[#28282A] text-[#F4EDDE] text-[11px] overflow-x-auto">{callOut}</pre>
          )}
        </form>

        <form onSubmit={handleAddTrunk} className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-3">
          <h2 className="text-sm font-semibold">Add Priority SIP Failover Trunk</h2>
          <div className="grid grid-cols-3 gap-2">
            <div>
              <label htmlFor="tr-prov" className="block text-xs font-medium mb-1">Provider</label>
              <select id="tr-prov" value={trunkProv} onChange={(e) => setTrunkProv(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
                <option value="telnyx">telnyx</option>
                <option value="twilio">twilio</option>
                <option value="mock">mock (Local SIP Simulator)</option>
              </select>
            </div>
            <div>
              <label htmlFor="tr-pri" className="block text-xs font-medium mb-1">Priority</label>
              <input id="tr-pri" type="number" required value={trunkPriority} onChange={(e) => setTrunkPriority(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs" />
            </div>
            <div>
              <label htmlFor="tr-uri" className="block text-xs font-medium mb-1">SIP URI</label>
              <input id="tr-uri" required value={trunkUri} onChange={(e) => setTrunkUri(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs font-mono" placeholder="sip:sip.telnyx.com:5060" />
            </div>
          </div>
          <p className="text-[11px] text-[#63625f]">
            Requires corresponding active Voice credentials stored in Providers Vault. Lowest priority tries first with automatic crankback on SIP 5xx.
          </p>
          <button type="submit" className="px-4 py-2 rounded bg-[#28282A] text-[#F4EDDE] text-xs font-medium">
            Add SIP trunk
          </button>
        </form>
      </div>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Priority</th>
              <th className="p-3">Provider</th>
              <th className="p-3">SIP URI</th>
              <th className="p-3">Circuit Breaker</th>
              <th className="p-3">Failures</th>
              <th className="p-3">Action</th>
            </tr>
          </thead>
          <tbody>
            {trunks.map((t) => (
              <tr key={t.id} className="border-b border-black/10">
                <td className="p-3 font-mono">{t.priority}</td>
                <td className="p-3">{t.provider}</td>
                <td className="p-3 font-mono">{t.sip_uri}</td>
                <td className="p-3 font-mono">{t.health_state}</td>
                <td className="p-3 font-mono">{t.consecutive_failures} {t.last_error ? `(${t.last_error})` : ""}</td>
                <td className="p-3 flex gap-2">
                  <button type="button" onClick={() => resetCircuit(t.id)} className="px-2.5 py-1 rounded border border-black/20 text-[11px]">
                    Reset circuit
                  </button>
                  <button type="button" onClick={() => deleteTrunk(t.id)} className="px-2.5 py-1 rounded border border-[#A54E46] text-[#A54E46] text-[11px]">
                    Delete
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
