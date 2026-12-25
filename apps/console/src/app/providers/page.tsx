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
  const [displayName, setDisplayName] = useState("");
  const [apiKeyVal, setApiKeyVal] = useState("");
  const [secondaryVal, setSecondaryVal] = useState("");
  const [extraVal, setExtraVal] = useState("");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ providers: ProviderItem[] }>("/v1/providers");
    setProviders(res.providers);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  function buildCredentials(): Record<string, string> {
    if (provider === "twilio") {
      const creds: Record<string, string> = {
        account_sid: apiKeyVal.trim(),
        auth_token: secondaryVal.trim(),
      };
      if (extraVal.trim()) creds.twiml_url = extraVal.trim();
      return creds;
    }
    if (provider === "meta_whatsapp") {
      return {
        access_token: apiKeyVal.trim(),
        phone_number_id: secondaryVal.trim(),
      };
    }
    if (provider === "elevenlabs") {
      const creds: Record<string, string> = { api_key: apiKeyVal.trim() };
      if (secondaryVal.trim()) creds.voice_id = secondaryVal.trim();
      return creds;
    }
    if (provider === "telnyx") {
      const creds: Record<string, string> = { api_key: apiKeyVal.trim() };
      if (secondaryVal.trim()) creds.connection_id = secondaryVal.trim();
      return creds;
    }
    if (provider === "mock") {
      const creds: Record<string, string> = {
        scenario: apiKeyVal.trim() || "success",
      };
      if (secondaryVal.trim()) creds.delivery_status = secondaryVal.trim();
      return creds;
    }
    return { api_key: apiKeyVal.trim() };
  }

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
          display_name: displayName.trim() || `${provider} (${channel})`,
          credentials: buildCredentials(),
        }),
      });
      setDisplayName("");
      setApiKeyVal("");
      setSecondaryVal("");
      setExtraVal("");
      setMsg("Live carrier/AI credential encrypted with tenant DEK & AAD binding.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to save provider");
    }
  }

  async function handleDelete(id: string) {
    if (!window.confirm("Remove encrypted provider credentials?")) return;
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/v1/providers/${id}`, { method: "DELETE" });
      setMsg("Provider credential deleted.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Delete failed");
    }
  }

  const primaryLabel =
    provider === "twilio"
      ? "Account SID"
      : provider === "meta_whatsapp"
      ? "Access Token"
      : provider === "mock"
      ? "Scenario (success|fail|http_429)"
      : "API Key";
  const secondaryLabel =
    provider === "twilio"
      ? "Auth Token"
      : provider === "meta_whatsapp"
      ? "Phone Number ID"
      : provider === "elevenlabs"
      ? "Voice ID (optional)"
      : provider === "telnyx"
      ? "Connection ID (Voice optional)"
      : provider === "mock"
      ? "Delivery Status (optional)"
      : "";

  return (
    <ConsoleShell title="Provider Integrations Vault" subtitle="Store live BYOC carrier & AI API credentials encrypted per-tenant using AES-256-GCM + AAD.">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <form onSubmit={handleAdd} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 grid grid-cols-1 md:grid-cols-6 gap-3 items-end">
        <div>
          <label htmlFor="pv-prov" className="block text-xs font-medium mb-1">Provider</label>
          <select id="pv-prov" value={provider} onChange={(e) => { setProvider(e.target.value); setSecondaryVal(""); setExtraVal(""); }} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
            <option value="telnyx">telnyx</option>
            <option value="twilio">twilio</option>
            <option value="meta_whatsapp">meta_whatsapp</option>
            <option value="openai">openai</option>
            <option value="deepgram">deepgram</option>
            <option value="elevenlabs">elevenlabs</option>
            <option value="mock">mock (Local Dev/Test Simulator)</option>
          </select>
        </div>
        <div>
          <label htmlFor="pv-ch" className="block text-xs font-medium mb-1">Channel</label>
          <select id="pv-ch" value={channel} onChange={(e) => setChannel(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
            <option value="sms">sms</option>
            <option value="whatsapp">whatsapp</option>
            <option value="voice">voice</option>
            <option value="lookup">lookup</option>
            <option value="ai">ai</option>
          </select>
        </div>
        <div>
          <label htmlFor="pv-disp" className="block text-xs font-medium mb-1">Label</label>
          <input id="pv-disp" required value={displayName} onChange={(e) => setDisplayName(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs" placeholder="Production key" />
        </div>
        <div>
          <label htmlFor="pv-sec" className="block text-xs font-medium mb-1">{primaryLabel}</label>
          <input id="pv-sec" type="password" required value={apiKeyVal} onChange={(e) => setApiKeyVal(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs" placeholder={`Enter ${primaryLabel}`} />
        </div>
        {secondaryLabel ? (
          <div>
            <label htmlFor="pv-sec2" className="block text-xs font-medium mb-1">{secondaryLabel}</label>
            <input
              id="pv-sec2"
              type={provider === "twilio" ? "password" : "text"}
              required={provider === "twilio" || provider === "meta_whatsapp"}
              value={secondaryVal}
              onChange={(e) => setSecondaryVal(e.target.value)}
              className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs"
              placeholder={secondaryLabel}
            />
          </div>
        ) : <div />}
        <button type="submit" className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
          Save encrypted
        </button>
        {provider === "twilio" && channel === "voice" && (
          <div className="md:col-span-6">
            <label htmlFor="pv-twiml" className="block text-xs font-medium mb-1">Twilio TwiML URL (required for live Twilio outbound Voice calls)</label>
            <input id="pv-twiml" value={extraVal} onChange={(e) => setExtraVal(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs font-mono" placeholder="https://your-domain.example/v1/voice/twiml" />
          </div>
        )}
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
              <tr><td colSpan={5} className="p-4 text-[#63625f]">No provider credentials configured yet. Add your carrier/AI API keys above before sending traffic.</td></tr>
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
