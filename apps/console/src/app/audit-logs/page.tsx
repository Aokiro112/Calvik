"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface AuditItem {
  id: string;
  actor_type: string;
  actor_id: string;
  action: string;
  target_type: string;
  target_id: string;
  diff: Record<string, unknown>;
  created_at: string;
}

export default function AuditLogsPage() {
  const [logs, setLogs] = useState<AuditItem[]>([]);
  const [q, setQ] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ logs: AuditItem[] }>("/v1/audit-logs");
    setLogs(res.logs);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  const filtered = q
    ? logs.filter((l) => l.action.toLowerCase().includes(q.toLowerCase()) || l.target_type.toLowerCase().includes(q.toLowerCase()))
    : logs;

  return (
    <ConsoleShell title="Audit Logs" subtitle="Immutable security trail for API keys, key rotations, DLQ replays, and project mutations.">
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}
      <div className="mb-4 flex gap-2">
        <input value={q} onChange={(e) => setQ(e.target.value)} placeholder="Filter by action (e.g. key, rotate, dlq)..." className="rounded border border-black/20 bg-white px-3 py-1.5 text-xs w-72" />
        <button type="button" onClick={load} className="px-3 py-1.5 rounded border border-black/20 text-xs">Refresh</button>
      </div>
      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Timestamp</th>
              <th className="p-3">Action</th>
              <th className="p-3">Actor</th>
              <th className="p-3">Target</th>
              <th className="p-3">Diff</th>
            </tr>
          </thead>
          <tbody>
            {filtered.map((l) => (
              <tr key={l.id} className="border-b border-black/10">
                <td className="p-3 font-mono text-[11px]">{l.created_at}</td>
                <td className="p-3 font-mono font-medium">{l.action}</td>
                <td className="p-3 font-mono text-[11px]">{l.actor_type}</td>
                <td className="p-3 font-mono text-[11px]">{l.target_type}</td>
                <td className="p-3 font-mono text-[11px]">{JSON.stringify(l.diff)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ConsoleShell>
  );
}
