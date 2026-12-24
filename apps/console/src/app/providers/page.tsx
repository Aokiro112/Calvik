"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface ProviderItem {
  id: string;
  provider: string;
  channel: string;
  display_name: string;
  dek_version: number;
  is_active: boolean;
}

export default function ProvidersVaultPage() {
  const [providers, setProviders] = useState<ProviderItem[]>([]);
  const [provider, setProvider] = useState("telnyx");
  const [channel, setChannel] = useState("sms");
  const [displayName, setDisplayName] = useState("Primary Telnyx SMS");
  const [apiKeyVal, setApiKeyVal] = useState("");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ providers: ProviderItem[] }>("/v1/providers");
    setProviders(res.providers);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function handleAdd(e: React.FormEvent) {
    e.preventDefault();
    setErr("");
    setMsg("");
    try {
      await apiFetch("/v1/providers", {
        method: "POST",
        body: JSON.stringify({
          provider,
          channel,
          display_name: displayName,
          credentials: { api_key: apiKeyVal },
        }),
      });
      setApiKeyVal("");
      setMsg("Carrier credential encrypted with tenant DEK & AAD binding.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to save provider");
    }
  }

  async function handleDelete(id: string) {
    if (!window.confirm("Remove encrypted provider credentials?")) return;
    await apiFetch(`/v1/providers/${id}`, { method: "DELETE" });
    await load();
  }

  return (
    <ConsoleShell title="Provider Integrations Vault" subtitle="Store BYOC carrier & AI API credentials encrypted per-tenant using AES-256-GCM + AAD.">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <form onSubmit={handleAdd} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 grid grid-cols-1 md:grid-cols-5 gap-3 items-end">
        <div>
          <label htmlFor="pv-prov" className="block text-xs font-medium mb-1">Provider</label>
          <select id="pv-prov" value={provider} onChange={(e) => setProvider(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
            <option value="telnyx">telnyx</option>
            <option value="twilio">twilio</option>
            <option value="meta_whatsapp">meta_whatsapp</option>
            <option value="deepgram">deepgram</option>
            <option value="openai">openai</option>
          </select>
        </div>
        <div>
          <label htmlFor="pv-ch" className="block text-xs font-medium mb-1">Channel</label>
          <select id="pv-ch" value={channel} onChange={(e) => setChannel(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
            <option value="sms">sms</option>
            <option value="whatsapp">whatsapp</option>
            <option value="voice">voice</option>
            <option value="ai">ai</option>
          </select>
        </div>
        <div>
          <label htmlFor="pv-disp" className="block text-xs font-medium mb-1">Label</label>
          <input id="pv-disp" required value={displayName} onChange={(e) => setDisplayName(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs" />
        </div>
        <div>
          <label htmlFor="pv-sec" className="block text-xs font-medium mb-1">Secret / API Key</label>
          <input id="pv-sec" type="password" required value={apiKeyVal} onChange={(e) => setApiKeyVal(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs" placeholder="KEY_..." />
        </div>
        <button type="submit" className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
          Save encrypted
        </button>
      </form>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Label</th>
              <th className="p-3">Provider</th>
              <th className="p-3">Channel</th>
              <th className="p-3">DEK Version</th>
              <th className="p-3">Action</th>
            </tr>
          </thead>
          <tbody>
            {providers.length === 0 ? (
              <tr><td colSpan={5} className="p-4 text-[#63625f]">No live carrier keys configured; built-in sandbox adapter is active.</td></tr>
            ) : providers.map((p) => (
              <tr key={p.id} className="border-b border-black/10">
                <td className="p-3 font-medium">{p.display_name}</td>
                <td className="p-3 font-mono">{p.provider}</td>
                <td className="p-3 font-mono">{p.channel}</td>
                <td className="p-3 font-mono">DEK v{p.dek_version}</td>
                <td className="p-3">
                  <button type="button" onClick={() => handleDelete(p.id)} className="text-xs text-[#A54E46] underline">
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
