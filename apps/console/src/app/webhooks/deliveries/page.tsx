"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface DeliveryItem {
  id: string;
  event_id: string;
  url: string;
  event_type: string;
  status: string;
  attempt: number;
  max_attempts: number;
  http_status: number | null;
  last_error: string | null;
  in_dlq: boolean;
}

export default function WebhookDeliveriesPage() {
  const [deliveries, setDeliveries] = useState<DeliveryItem[]>([]);
  const [statusFilter, setStatusFilter] = useState("");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const q = statusFilter ? `?status=${statusFilter}` : "";
    const res = await apiFetch<{ deliveries: DeliveryItem[] }>(`/v1/webhooks/deliveries${q}`);
    setDeliveries(res.deliveries);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, [statusFilter]);

  async function retry(id: string) {
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/v1/webhooks/deliveries/${id}/replay`, { method: "POST" });
      setMsg(`Requeued delivery ${id} with stable X-Calvik-Event-Id.`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Replay failed");
    }
  }

  return (
    <ConsoleShell title="Webhook Delivery History" subtitle="Inspect every HTTP attempt, status code, lease-fenced retry, and replay cleanly.">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <div className="mb-4 flex gap-3">
        <select aria-label="Filter delivery status" value={statusFilter} onChange={(e) => setStatusFilter(e.target.value)} className="rounded border border-black/20 bg-white px-3 py-1.5 text-xs">
          <option value="">All statuses</option>
          <option value="pending">pending</option>
          <option value="retry_scheduled">retry_scheduled</option>
          <option value="delivered">delivered</option>
          <option value="dead_lettered">dead_lettered</option>
        </select>
        <button type="button" onClick={load} className="px-3 py-1.5 rounded border border-black/20 text-xs">
          Refresh
        </button>
      </div>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Event</th>
              <th className="p-3">Target URL</th>
              <th className="p-3">Status</th>
              <th className="p-3">Attempts</th>
              <th className="p-3">HTTP / Error</th>
              <th className="p-3">Action</th>
            </tr>
          </thead>
          <tbody>
            {deliveries.map((d) => (
              <tr key={d.id} className="border-b border-black/10">
                <td className="p-3 font-mono">{d.event_type}</td>
                <td className="p-3 font-mono truncate max-w-xs">{d.url}</td>
                <td className="p-3 font-mono">{d.status}</td>
                <td className="p-3 font-mono">{d.attempt}/{d.max_attempts}</td>
                <td className="p-3 font-mono text-[11px]">{d.http_status || "-"} {d.last_error || ""}</td>
                <td className="p-3">
                  <button type="button" onClick={() => retry(d.id)} className="px-2.5 py-1 rounded bg-[#28282A] text-[#F4EDDE] text-[11px]">
                    Replay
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
