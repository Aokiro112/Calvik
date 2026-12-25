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
  const [fromAddr, setFromAddr] = useState("");
  const [toAddr, setToAddr] = useState("");
  const [body, setBody] = useState("");
  const [idemKey, setIdemKey] = useState("");
  const [tplName, setTplName] = useState("");
  const [tplCategory, setTplCategory] = useState("UTILITY");
  const [mediaType, setMediaType] = useState("");
  const [mediaUrl, setMediaUrl] = useState("");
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
        body: JSON.stringify({
          channel,
          from: fromAddr,
          to: toAddr,
          body,
          template_name: channel === "whatsapp" && tplName.trim() ? tplName.trim() : undefined,
          template_category: channel === "whatsapp" && tplName.trim() ? tplCategory : undefined,
          media_type: channel === "whatsapp" && mediaType ? mediaType : undefined,
          media_url: channel === "whatsapp" && mediaUrl.trim() ? mediaUrl.trim() : undefined,
        }),
      });
      setStatusMsg(`Queued ${res.id} (${res.segments} segment(s)) -> outbox dispatching.`);
      await load();
      setTimeout(() => {
        load().catch(() => {});
      }, 700);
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
    setErr("");
    setStatusMsg("");
    try {
      await apiFetch(`/v1/opt-outs/${encodeURIComponent(toAddr)}`, { method: "DELETE" });
      setStatusMsg(`Removed opt-out block for ${toAddr}.`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to clear opt-out");
    }
  }

  return (
    <ConsoleShell
      title="Programmable Messaging (SMS & WhatsApp)"
      subtitle="PostgreSQL transactional outbox -> NATS JetStream -> live carrier adapters (requires provider keys in Vault)."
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
            <input id="msg-from" required value={fromAddr} onChange={(e) => setFromAddr(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" placeholder="+1..." />
          </div>
          <div>
            <label htmlFor="msg-to" className="block text-xs font-medium mb-1">To (E.164)</label>
            <input id="msg-to" required value={toAddr} onChange={(e) => setToAddr(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" placeholder="+1..." />
          </div>
          <div>
            <label htmlFor="msg-idem" className="block text-xs font-medium mb-1">Idempotency-Key (optional)</label>
            <input id="msg-idem" value={idemKey} onChange={(e) => setIdemKey(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" placeholder="order_123_sms" />
          </div>
        </div>
        <div>
          <label htmlFor="msg-body" className="block text-xs font-medium mb-1">Message Body</label>
          <textarea id="msg-body" required rows={2} value={body} onChange={(e) => setBody(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm" placeholder="Enter SMS or WhatsApp message text..." />
        </div>
        {channel === "whatsapp" && (
          <div className="grid grid-cols-1 md:grid-cols-4 gap-3 pt-1 border-t border-black/10">
            <div>
              <label htmlFor="msg-tpl" className="block text-xs font-medium mb-1">WA Template Name (optional)</label>
              <input id="msg-tpl" value={tplName} onChange={(e) => setTplName(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-1.5 text-xs font-mono" placeholder="welcome_v1" />
            </div>
            <div>
              <label htmlFor="msg-tpl-cat" className="block text-xs font-medium mb-1">Template Category</label>
              <select id="msg-tpl-cat" value={tplCategory} onChange={(e) => setTplCategory(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-1.5 text-xs">
                <option value="UTILITY">UTILITY</option>
                <option value="AUTHENTICATION">AUTHENTICATION</option>
                <option value="MARKETING">MARKETING</option>
              </select>
            </div>
            <div>
              <label htmlFor="msg-media-type" className="block text-xs font-medium mb-1">Media Type (optional)</label>
              <select id="msg-media-type" value={mediaType} onChange={(e) => setMediaType(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-1.5 text-xs">
                <option value="">None</option>
                <option value="image">image</option>
                <option value="document">document</option>
                <option value="video">video</option>
              </select>
            </div>
            <div>
              <label htmlFor="msg-media-url" className="block text-xs font-medium mb-1">Media URL</label>
              <input id="msg-media-url" value={mediaUrl} onChange={(e) => setMediaUrl(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-1.5 text-xs font-mono" placeholder="https://example.com/file.pdf" />
            </div>
          </div>
        )}
        <div className="flex flex-wrap gap-2">
          <button type="submit" disabled={busy} className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium disabled:opacity-50">
            {busy ? "Queueing..." : "Send message"}
          </button>
          <button type="button" onClick={handleInboundStop} className="px-3 py-2 rounded border border-black/20 text-xs">
            Trigger inbound STOP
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
