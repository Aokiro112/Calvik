"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface DeliveryItem {
  id: string;
  event_id: string;
  url: string;
  event_type: string;
  attempt: number;
  last_error: string | null;
}

export default function DeadLetterQueuePage() {
  const [items, setItems] = useState<DeliveryItem[]>([]);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ deliveries: DeliveryItem[] }>("/v1/webhooks/deliveries?dlq=true");
    setItems(res.deliveries);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function replayOne(id: string) {
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/v1/webhooks/deliveries/${id}/replay`, { method: "POST" });
      setMsg(`Replayed DLQ item ${id}.`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Replay failed");
    }
  }

  async function replayAll() {
    setErr("");
    setMsg("");
    try {
      const res = await apiFetch<{ requeued_count: number }>("/v1/webhooks/dlq/replay-all", { method: "POST" });
      setMsg(`Requeued ${res.requeued_count} dead-lettered callbacks.`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Replay all failed");
    }
  }

  return (
    <ConsoleShell title="Dead-Letter Queue (DLQ)" subtitle="Exhausted or failed webhook deliveries ready for 1-click replay once endpoint recovers.">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <div className="mb-4 flex gap-3">
        <button type="button" disabled={items.length === 0} title={items.length === 0 ? "Dead-letter queue is empty" : "Replay all failed webhooks"} onClick={replayAll} className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium disabled:opacity-40">
          Replay all DLQ ({items.length})
        </button>
        <button type="button" onClick={load} className="px-3 py-2 rounded border border-black/20 text-xs">
          Refresh
        </button>
      </div>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Event Type</th>
              <th className="p-3">Event ID</th>
              <th className="p-3">Endpoint</th>
              <th className="p-3">Last Error</th>
              <th className="p-3">Action</th>
            </tr>
          </thead>
          <tbody>
            {items.length === 0 ? (
              <tr><td colSpan={5} className="p-4 text-[#63625f]">Dead-letter queue is empty.</td></tr>
            ) : items.map((d) => (
              <tr key={d.id} className="border-b border-black/10">
                <td className="p-3 font-mono">{d.event_type}</td>
                <td className="p-3 font-mono text-[11px]">{d.event_id}</td>
                <td className="p-3 font-mono">{d.url}</td>
                <td className="p-3 text-[#A54E46]">{d.last_error}</td>
                <td className="p-3">
                  <button type="button" onClick={() => replayOne(d.id)} className="px-2.5 py-1 rounded bg-[#28282A] text-[#F4EDDE] text-[11px]">
                    Replay now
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
