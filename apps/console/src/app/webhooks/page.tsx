"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface EndpointItem {
  id: string;
  url: string;
  description: string;
  events: string[];
  circuit_state: string;
  consecutive_failures: number;
  is_active: boolean;
  dual_signing_until: string | null;
}

export default function WebhooksPage() {
  const [endpoints, setEndpoints] = useState<EndpointItem[]>([]);
  const [url, setUrl] = useState("");
  const [desc, setDesc] = useState("");
  const [secretBanner, setSecretBanner] = useState("");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ endpoints: EndpointItem[] }>("/v1/webhooks/endpoints");
    setEndpoints(res.endpoints);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    setErr("");
    setMsg("");
    try {
      const res = await apiFetch<{ signing_secret: string }>("/v1/webhooks/endpoints", {
        method: "POST",
        body: JSON.stringify({ url, description: desc, events: ["*"] }),
      });
      setSecretBanner(res.signing_secret);
      setMsg("Webhook endpoint registered.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to register endpoint");
    }
  }

  async function rotateSecret(id: string) {
    setErr("");
    setMsg("");
    try {
      const res = await apiFetch<{ new_signing_secret: string; dual_signing_until: string }>(
        `/v1/webhooks/endpoints/${id}/rotate-secret`,
        { method: "POST" }
      );
      setSecretBanner(`${res.new_signing_secret} (dual-signing active until ${res.dual_signing_until})`);
      setMsg("Webhook secret rotated with 24h dual-signing grace window.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to rotate secret");
    }
  }

  async function sendTest(id: string) {
    setErr("");
    setMsg("");
    try {
      const res = await apiFetch<{ delivery_id: string }>(`/v1/webhooks/endpoints/${id}/test`, {
        method: "POST",
      });
      setMsg(`Enqueued signed test ping (delivery ${res.delivery_id}).`);
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to trigger test ping");
    }
  }

  async function handleDelete(id: string) {
    if (!window.confirm("Remove this webhook endpoint?")) return;
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/v1/webhooks/endpoints/${id}`, { method: "DELETE" });
      setMsg("Webhook endpoint removed.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to remove endpoint");
    }
  }

  return (
    <ConsoleShell
      title="Webhook Endpoints"
      subtitle="SSRF-protected HTTPS targets signed with X-Calvik-Signature HMAC-SHA256."
    >
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}
      {secretBanner && (
        <div className="mb-4 p-3 rounded bg-[#28282A] text-[#F4EDDE] font-mono text-xs">
          Signing secret: {secretBanner}
        </div>
      )}

      <form onSubmit={handleCreate} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 grid grid-cols-1 md:grid-cols-3 gap-3 items-end">
        <div>
          <label htmlFor="wh-url" className="block text-xs font-medium mb-1">Endpoint URL (SSRF blocked on private IPs in prod)</label>
          <input id="wh-url" required value={url} onChange={(e) => setUrl(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" placeholder="https://api.example.com/webhooks/calvik" />
        </div>
        <div>
          <label htmlFor="wh-desc" className="block text-xs font-medium mb-1">Description</label>
          <input id="wh-desc" value={desc} onChange={(e) => setDesc(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs" placeholder="Production webhook receiver" />
        </div>
        <button type="submit" className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
          Add webhook endpoint
        </button>
      </form>

      <div className="space-y-3">
        {endpoints.map((ep) => (
          <div key={ep.id} className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 flex flex-col md:flex-row md:items-center justify-between gap-3">
            <div>
              <div className="font-mono text-xs font-medium">{ep.url}</div>
              <div className="text-[11px] text-[#63625f] mt-0.5">
                {ep.description} · Circuit: {ep.circuit_state} · Failures: {ep.consecutive_failures} · Active: {String(ep.is_active)}
              </div>
            </div>
            <div className="flex flex-wrap gap-2">
              <button type="button" onClick={() => sendTest(ep.id)} className="px-2.5 py-1.5 rounded bg-[#28282A] text-[#F4EDDE] text-xs">
                Send test ping
              </button>
              <button type="button" onClick={() => rotateSecret(ep.id)} className="px-2.5 py-1.5 rounded border border-black/20 text-xs">
                Rotate secret
              </button>
              <button type="button" onClick={() => handleDelete(ep.id)} className="px-2.5 py-1.5 rounded border border-[#A54E46] text-[#A54E46] text-xs">
                Delete
              </button>
            </div>
          </div>
        ))}
      </div>
    </ConsoleShell>
  );
}
