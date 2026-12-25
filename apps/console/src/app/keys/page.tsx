"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface ApiKeyItem {
  id: string;
  name: string;
  key_prefix: string;
  scopes: string[];
  revoked_at: string | null;
  last_used_at: string | null;
  created_at: string;
}

const ALL_SCOPES = ["messages:write", "calls:write", "verify:write", "webhooks:write", "ledger:read", "admin"];

export default function ApiKeysPage() {
  const [keys, setKeys] = useState<ApiKeyItem[]>([]);
  const [name, setName] = useState("");
  const [scopes, setScopes] = useState<string[]>([...ALL_SCOPES]);
  const [newSecret, setNewSecret] = useState("");
  const [copied, setCopied] = useState(false);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  async function load() {
    const res = await apiFetch<{ keys: ApiKeyItem[] }>("/v1/keys");
    setKeys(res.keys);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  function toggleScope(s: string) {
    setScopes((prev) => (prev.includes(s) ? prev.filter((x) => x !== s) : [...prev, s]));
  }

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setErr("");
    try {
      const res = await apiFetch<{ secret_key: string }>("/v1/keys", {
        method: "POST",
        body: JSON.stringify({ name, scopes }),
      });
      setNewSecret(res.secret_key);
      setName("");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to create API key");
    } finally {
      setBusy(false);
    }
  }

  async function handleRevoke(id: string) {
    if (!window.confirm("Revoke this API key immediately? Active services using it will get 401 Unauthorized.")) {
      return;
    }
    try {
      await apiFetch(`/v1/keys/${id}`, { method: "DELETE" });
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Revoke failed");
    }
  }

  async function copySecret() {
    try {
      await navigator.clipboard.writeText(newSecret);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      setErr("Clipboard permission denied; copy secret manually from the banner.");
    }
  }

  return (
    <ConsoleShell
      title="API Keys & Scoped Permissions"
      subtitle="Keys are SHA-256 hashed at rest. Copy freshly minted secrets immediately."
    >
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      {newSecret && (
        <div className="mb-6 p-4 rounded-lg bg-[#28282A] text-[#F4EDDE] border border-[#A54E46]">
          <div className="text-xs text-[#e48e85] font-medium mb-1">New API Key Created (shown once)</div>
          <div className="flex flex-wrap items-center gap-3">
            <code className="text-xs bg-black/40 px-3 py-1.5 rounded break-all">{newSecret}</code>
            <button type="button" onClick={copySecret} className="px-3 py-1.5 rounded bg-[#A54E46] text-xs font-medium">
              {copied ? "Copied!" : "Copy key"}
            </button>
          </div>
        </div>
      )}

      <form onSubmit={handleCreate} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-3">
        <div className="flex flex-col sm:flex-row gap-3 items-end">
          <div className="flex-1 w-full">
            <label htmlFor="key-name" className="block text-xs font-medium mb-1">Key label</label>
            <input id="key-name" required value={name} onChange={(e) => setName(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm" placeholder="Backend Dispatch Worker" />
          </div>
          <button
            type="submit"
            disabled={busy || scopes.length === 0}
            title={scopes.length === 0 ? "Select at least one permission scope" : undefined}
            className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-sm font-medium disabled:opacity-50"
          >
            {busy ? "Generating..." : "Generate API key"}
          </button>
        </div>
        <div className="flex flex-wrap gap-3 pt-1">
          {ALL_SCOPES.map((s) => (
            <label key={s} className="inline-flex items-center gap-1.5 text-xs">
              <input type="checkbox" checked={scopes.includes(s)} onChange={() => toggleScope(s)} />
              <span className="font-mono">{s}</span>
            </label>
          ))}
        </div>
      </form>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Name</th>
              <th className="p-3">Prefix</th>
              <th className="p-3">Scopes</th>
              <th className="p-3">Status</th>
              <th className="p-3">Actions</th>
            </tr>
          </thead>
          <tbody>
            {keys.length === 0 ? (
              <tr><td colSpan={5} className="p-4 text-[#63625f]">No API keys generated yet.</td></tr>
            ) : keys.map((k) => (
              <tr key={k.id} className="border-b border-black/10">
                <td className="p-3 font-medium">{k.name}</td>
                <td className="p-3 font-mono">{k.key_prefix}***</td>
                <td className="p-3 font-mono text-[11px]">{k.scopes.join(", ")}</td>
                <td className="p-3">{k.revoked_at ? <span className="text-[#A54E46] font-medium">Revoked</span> : "Active"}</td>
                <td className="p-3">
                  <button
                    type="button"
                    disabled={Boolean(k.revoked_at)}
                    title={k.revoked_at ? "Key has already been revoked" : "Revoke API key"}
                    onClick={() => handleRevoke(k.id)}
                    className="px-2.5 py-1 rounded border border-[#A54E46] text-[#A54E46] text-[11px] disabled:opacity-30"
                  >
                    {k.revoked_at ? "Revoked" : "Revoke"}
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
