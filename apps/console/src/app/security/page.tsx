"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface DekItem {
  id: string;
  dek_version: number;
  kek_id: string;
  state: string;
  created_at: string;
  rotated_at: string | null;
}

interface SecurityData {
  rls_enforced: boolean;
  ssrf_protection: boolean;
  active_kek_id: string;
  data_keys: DekItem[];
}

export default function SecuritySettingsPage() {
  const [data, setData] = useState<SecurityData | null>(null);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<SecurityData>("/v1/security/status");
    setData(res);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function rotateDek() {
    setErr("");
    setMsg("");
    try {
      const res = await apiFetch<{ new_dek_version: number; reencrypted_secrets: number }>("/v1/keys/rotate-dek", {
        method: "POST",
      });
      setMsg(`Rotated tenant DEK cleanly to v${res.new_dek_version} (re-encrypted ${res.reencrypted_secrets} secret record(s)).`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "DEK rotation failed");
    }
  }

  async function rewrapKek() {
    setErr("");
    setMsg("");
    try {
      const res = await apiFetch<{ active_kek_id: string; rewrapped_deks: number }>("/v1/keys/rotate-kek", {
        method: "POST",
      });
      setMsg(`Verified KEK '${res.active_kek_id}' wrapping (re-wrapped ${res.rewrapped_deks} DEKs).`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "KEK re-wrap failed");
    }
  }

  return (
    <ConsoleShell title="Security & Envelope Key Rotation" subtitle="PostgreSQL FORCE ROW LEVEL SECURITY, SSRF IP blocker, and online KEK/DEK key rotation.">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      {data && (
        <>
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4 mb-6">
            <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4">
              <div className="text-xs text-[#63625f]">PostgreSQL RLS</div>
              <div className="font-mono font-semibold mt-1">{data.rls_enforced ? "FORCE ENABLED" : "OFF"}</div>
            </div>
            <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4">
              <div className="text-xs text-[#63625f]">Webhook SSRF Guard</div>
              <div className="font-mono font-semibold mt-1">{data.ssrf_protection ? "STRICT BLOCK PRIVATE IPs" : "DEV ALLOW PRIVATE"}</div>
            </div>
            <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4">
              <div className="text-xs text-[#63625f]">Active Master KEK ID</div>
              <div className="font-mono font-semibold mt-1">{data.active_kek_id}</div>
            </div>
          </div>

          <div className="mb-6 flex flex-wrap gap-3">
            <button type="button" onClick={rotateDek} className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
              Rotate Tenant DEK (Zero Downtime)
            </button>
            <button type="button" onClick={rewrapKek} className="px-4 py-2 rounded bg-[#28282A] text-[#F4EDDE] text-xs font-medium">
              Re-wrap DEKs under Active KEK
            </button>
          </div>

          <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
            <table className="w-full text-left text-xs">
              <thead className="border-b border-black/10 bg-[#e9e2d4]">
                <tr>
                  <th className="p-3">DEK Version</th>
                  <th className="p-3">Wrapped By KEK</th>
                  <th className="p-3">State</th>
                  <th className="p-3">Rotated At</th>
                </tr>
              </thead>
              <tbody>
                {data.data_keys.map((k) => (
                  <tr key={k.id} className="border-b border-black/10">
                    <td className="p-3 font-mono font-medium">v{k.dek_version}</td>
                    <td className="p-3 font-mono">{k.kek_id}</td>
                    <td className="p-3 font-mono">{k.state}</td>
                    <td className="p-3 font-mono text-[11px]">{k.rotated_at || "-"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </ConsoleShell>
  );
}
