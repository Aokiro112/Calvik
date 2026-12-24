"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface MsgItem {
  id: string;
  channel: string;
  direction: string;
  from: string;
  to: string;
  body: string;
  encoding: string;
  segments: number;
  status: string;
  delivery_mode: string;
  provider_sid: string | null;
  created_at: string;
}

export default function MessagesPage() {
  const [messages, setMessages] = useState<MsgItem[]>([]);
  const [channel, setChannel] = useState("sms");
  const [fromAddr, setFromAddr] = useState("+15550100001");
  const [toAddr, setToAddr] = useState("+14155550199");
  const [body, setBody] = useState("Your Calvik appointment is confirmed for Friday at 10:00.");
  const [idemKey, setIdemKey] = useState("");
  const [filterChan, setFilterChan] = useState("");
  const [filterStatus, setFilterStatus] = useState("");
  const [searchQ, setSearchQ] = useState("");
  const [statusMsg, setStatusMsg] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  async function load() {
    const params = new URLSearchParams();
    if (filterChan) params.set("channel", filterChan);
    if (filterStatus) params.set("status", filterStatus);
    if (searchQ) params.set("q", searchQ);
    const res = await apiFetch<{ messages: MsgItem[] }>(`/v1/messages?${params.toString()}`);
    setMessages(res.messages);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, [filterChan, filterStatus]);

  async function handleSend(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setErr("");
    setStatusMsg("");
    try {
      const res = await apiFetch<{ id: string; status: string; segments: number }>("/v1/messages", {
        method: "POST",
        idempotencyKey: idemKey || undefined,
        body: JSON.stringify({ channel, from: fromAddr, to: toAddr, body }),
      });
      setStatusMsg(`Queued ${res.id} (${res.segments} segment(s)) -> outbox dispatching.`);
      setTimeout(() => {
        load().catch(() => {});
      }, 600);
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to send message");
    } finally {
      setBusy(false);
    }
  }

  async function handleInboundStop() {
    setErr("");
    setStatusMsg("");
    try {
      const res = await apiFetch<{ opt_action: string }>("/v1/messages/inbound", {
        method: "POST",
        body: JSON.stringify({ channel, from: toAddr, to: fromAddr, body: "STOP" }),
      });
      setStatusMsg(`Simulated inbound STOP from ${toAddr} (action=${res.opt_action}).`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Inbound simulation failed");
    }
  }

  async function handleOptIn() {
    await apiFetch(`/v1/opt-outs/${encodeURIComponent(toAddr)}`, { method: "DELETE" });
    setStatusMsg(`Removed opt-out block for ${toAddr}.`);
  }

  return (
    <ConsoleShell
      title="Programmable Messaging (SMS & WhatsApp)"
      subtitle="PostgreSQL transactional outbox -> NATS JetStream -> trait adapters (sandbox simulated unless carrier keys attached)."
    >
      {statusMsg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{statusMsg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <form onSubmit={handleSend} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-3">
        <div className="grid grid-cols-1 md:grid-cols-4 gap-3">
          <div>
            <label htmlFor="msg-ch" className="block text-xs font-medium mb-1">Channel</label>
            <select id="msg-ch" value={channel} onChange={(e) => setChannel(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
              <option value="sms">SMS</option>
              <option value="whatsapp">WhatsApp</option>
            </select>
          </div>
          <div>
            <label htmlFor="msg-from" className="block text-xs font-medium mb-1">From (E.164)</label>
            <input id="msg-from" required value={fromAddr} onChange={(e) => setFromAddr(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" />
          </div>
          <div>
            <label htmlFor="msg-to" className="block text-xs font-medium mb-1">To (E.164)</label>
            <input id="msg-to" required value={toAddr} onChange={(e) => setToAddr(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" />
          </div>
          <div>
            <label htmlFor="msg-idem" className="block text-xs font-medium mb-1">Idempotency-Key (optional)</label>
            <input id="msg-idem" value={idemKey} onChange={(e) => setIdemKey(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" placeholder="order_123_sms" />
          </div>
        </div>
        <div>
          <label htmlFor="msg-body" className="block text-xs font-medium mb-1">Message Body</label>
          <textarea id="msg-body" required rows={2} value={body} onChange={(e) => setBody(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm" />
        </div>
        <div className="flex flex-wrap gap-2">
          <button type="submit" disabled={busy} className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium disabled:opacity-50">
            {busy ? "Queueing..." : "Send message"}
          </button>
          <button type="button" onClick={handleInboundStop} className="px-3 py-2 rounded border border-black/20 text-xs">
            Simulate inbound STOP
          </button>
          <button type="button" onClick={handleOptIn} className="px-3 py-2 rounded border border-black/20 text-xs">
            Clear opt-out
          </button>
          <button type="button" onClick={load} className="px-3 py-2 rounded border border-black/20 text-xs">
            Refresh
          </button>
        </div>
      </form>

      <div className="mb-3 flex flex-wrap gap-2 items-center">
        <input
          value={searchQ}
          onChange={(e) => setSearchQ(e.target.value)}
          placeholder="Search recipient or body..."
          className="rounded border border-black/20 bg-white px-3 py-1.5 text-xs"
        />
        <button type="button" onClick={load} className="px-3 py-1.5 rounded bg-[#28282A] text-[#F4EDDE] text-xs">
          Filter
        </button>
        <select aria-label="Filter channel" value={filterChan} onChange={(e) => setFilterChan(e.target.value)} className="rounded border border-black/20 bg-white px-2.5 py-1.5 text-xs">
          <option value="">All channels</option>
          <option value="sms">sms</option>
          <option value="whatsapp">whatsapp</option>
        </select>
        <select aria-label="Filter status" value={filterStatus} onChange={(e) => setFilterStatus(e.target.value)} className="rounded border border-black/20 bg-white px-2.5 py-1.5 text-xs">
          <option value="">All statuses</option>
          <option value="queued">queued</option>
          <option value="delivered">delivered</option>
          <option value="failed">failed</option>
        </select>
      </div>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Direction / Channel</th>
              <th className="p-3">From -&gt; To</th>
              <th className="p-3">Body</th>
              <th className="p-3">Segments</th>
              <th className="p-3">Status</th>
              <th className="p-3">Mode</th>
            </tr>
          </thead>
          <tbody>
            {messages.length === 0 ? (
              <tr><td colSpan={6} className="p-4 text-[#63625f]">No messages match your filter yet.</td></tr>
            ) : messages.map((m) => (
              <tr key={m.id} className="border-b border-black/10">
                <td className="p-3 font-mono">{m.direction} · {m.channel}</td>
                <td className="p-3 font-mono">{m.from} -&gt; {m.to}</td>
                <td className="p-3 max-w-xs truncate">{m.body}</td>
                <td className="p-3 font-mono">{m.segments} ({m.encoding})</td>
                <td className="p-3 font-mono">{m.status}</td>
                <td className="p-3 text-[11px]">{m.delivery_mode}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ConsoleShell>
  );
}
