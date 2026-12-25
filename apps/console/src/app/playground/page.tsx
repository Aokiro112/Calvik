"use client";

import { useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { API_URL, getActiveTenantId, getToken } from "@/lib/api";

const PRESETS = [
  { label: "GET /v1/overview", method: "GET", path: "/v1/overview", body: "" },
  {
    label: "POST /v1/messages (SMS)",
    method: "POST",
    path: "/v1/messages",
    body: JSON.stringify({ channel: "sms", from: "<YOUR_E164_DID>", to: "<RECIPIENT_E164>", body: "Message body" }, null, 2),
  },
  {
    label: "POST /v1/calls (Voice AI)",
    method: "POST",
    path: "/v1/calls",
    body: JSON.stringify({ from: "<YOUR_E164_DID>", to: "<CALLEE_E164>" }, null, 2),
  },
  {
    label: "POST /v1/lookup",
    method: "POST",
    path: "/v1/lookup",
    body: JSON.stringify({ phone_number: "<TARGET_E164>" }, null, 2),
  },
];

export default function ApiPlaygroundPage() {
  const [method, setMethod] = useState("GET");
  const [path, setPath] = useState("/v1/overview");
  const [customKey, setCustomKey] = useState("");
  const [body, setBody] = useState("");
  const [statusLine, setStatusLine] = useState("");
  const [responseOut, setResponseOut] = useState("");
  const [busy, setBusy] = useState(false);

  async function executeRequest(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    const t0 = performance.now();
    try {
      const headers: Record<string, string> = {};
      if (body && method !== "GET") headers["Content-Type"] = "application/json";
      if (customKey.trim()) {
        headers["X-Calvik-Key"] = customKey.trim();
      } else {
        const tok = getToken();
        if (tok) headers["Authorization"] = `Bearer ${tok}`;
        const tid = getActiveTenantId();
        if (tid) headers["X-Tenant-Id"] = tid;
      }
      const res = await fetch(`${API_URL}${path}`, {
        method,
        headers,
        body: method === "GET" || method === "DELETE" ? undefined : body || undefined,
      });
      const elapsed = Math.round(performance.now() - t0);
      setStatusLine(`HTTP ${res.status} (${elapsed} ms)`);
      const text = await res.text();
      try {
        setResponseOut(JSON.stringify(JSON.parse(text), null, 2));
      } catch {
        setResponseOut(text);
      }
    } catch (err) {
      setStatusLine("Network Error");
      setResponseOut(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <ConsoleShell title="Documentation & Live API Playground" subtitle="Execute live requests against calvik-api using either your session or a generated ck_ API key.">
      <div className="mb-4 flex flex-wrap gap-2">
        {PRESETS.map((p) => (
          <button
            key={p.label}
            type="button"
            onClick={() => {
              setMethod(p.method);
              setPath(p.path);
              setBody(p.body);
            }}
            className="px-3 py-1.5 rounded border border-black/20 bg-[#faf6ec] text-xs font-mono hover:bg-[#e9e2d4]"
          >
            {p.label}
          </button>
        ))}
      </div>

      <form onSubmit={executeRequest} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-3">
        <div className="grid grid-cols-1 md:grid-cols-4 gap-3">
          <div>
            <label htmlFor="pg-method" className="block text-xs font-medium mb-1">Method</label>
            <select id="pg-method" value={method} onChange={(e) => setMethod(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs font-mono">
              <option value="GET">GET</option>
              <option value="POST">POST</option>
              <option value="PATCH">PATCH</option>
              <option value="DELETE">DELETE</option>
            </select>
          </div>
          <div className="md:col-span-2">
            <label htmlFor="pg-path" className="block text-xs font-medium mb-1">Endpoint Path</label>
            <input id="pg-path" required value={path} onChange={(e) => setPath(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" />
          </div>
          <div>
            <label htmlFor="pg-key" className="block text-xs font-medium mb-1">Optional X-Calvik-Key</label>
            <input id="pg-key" value={customKey} onChange={(e) => setCustomKey(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" placeholder="Uses session if blank" />
          </div>
        </div>
        {method !== "GET" && method !== "DELETE" && (
          <div>
            <label htmlFor="pg-body" className="block text-xs font-medium mb-1">JSON Request Body</label>
            <textarea id="pg-body" rows={5} value={body} onChange={(e) => setBody(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" />
          </div>
        )}
        <button type="submit" disabled={busy} className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
          {busy ? "Sending..." : "Execute API Call"}
        </button>
      </form>

      {statusLine && (
        <div className="bg-[#28282A] text-[#F4EDDE] rounded-lg p-4">
          <div className="text-xs font-mono text-[#e48e85] mb-2">{statusLine}</div>
          <pre className="text-xs overflow-x-auto">{responseOut}</pre>
        </div>
      )}
    </ConsoleShell>
  );
}
