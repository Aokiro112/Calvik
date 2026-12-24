"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface CallItem {
  id: string;
  from: string;
  to: string;
  livekit_room: string;
  status: string;
  muted: boolean;
  on_hold: boolean;
  last_dtmf: string | null;
}

export default function ActiveCallsPage() {
  const [calls, setCalls] = useState<CallItem[]>([]);
  const [dtmf, setDtmf] = useState("1");
  const [transferTo, setTransferTo] = useState("+14155550999");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ calls: CallItem[] }>("/v1/calls?active_only=true");
    setCalls(res.calls);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function sendAction(callId: string, action: string, extra?: Record<string, string>) {
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/v1/calls/${callId}/actions`, {
        method: "POST",
        body: JSON.stringify({ action, ...extra }),
      });
      setMsg(`Executed '${action}' on ${callId}`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Action failed");
    }
  }

  return (
    <ConsoleShell
      title="Active Calls Control"
      subtitle="Live call state control (DTMF, Mute, Hold, Transfer, Hangup + billing settlement)."
    >
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <div className="mb-4 flex flex-wrap gap-3 items-end bg-[#faf6ec] border border-black/15 rounded-lg p-3">
        <div>
          <label htmlFor="ac-dtmf" className="block text-xs font-medium mb-1">DTMF digits</label>
          <input id="ac-dtmf" value={dtmf} onChange={(e) => setDtmf(e.target.value)} className="rounded border border-black/20 bg-white px-2.5 py-1.5 text-xs font-mono w-24" />
        </div>
        <div>
          <label htmlFor="ac-xfer" className="block text-xs font-medium mb-1">Transfer target</label>
          <input id="ac-xfer" value={transferTo} onChange={(e) => setTransferTo(e.target.value)} className="rounded border border-black/20 bg-white px-2.5 py-1.5 text-xs font-mono" />
        </div>
        <button type="button" onClick={load} className="px-3 py-1.5 rounded border border-black/20 text-xs">
          Refresh active calls
        </button>
      </div>

      {calls.length === 0 ? (
        <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-6 text-xs text-[#63625f]">
          No active calls right now. Place a call from Programmable Voice to control it live.
        </div>
      ) : (
        <div className="space-y-3">
          {calls.map((c) => (
            <div key={c.id} className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 flex flex-col lg:flex-row lg:items-center justify-between gap-4">
              <div>
                <div className="font-mono text-sm font-medium">{c.from} -&gt; {c.to}</div>
                <div className="text-xs text-[#63625f] font-mono mt-0.5">
                  Room: {c.livekit_room} · Status: {c.status} · Muted: {String(c.muted)} · Hold: {String(c.on_hold)} {c.last_dtmf ? `· DTMF: ${c.last_dtmf}` : ""}
                </div>
              </div>
              <div className="flex flex-wrap gap-2">
                <button type="button" onClick={() => sendAction(c.id, "dtmf", { digits: dtmf })} className="px-2.5 py-1.5 rounded border border-black/20 text-xs">
                  Send DTMF
                </button>
                <button type="button" onClick={() => sendAction(c.id, c.muted ? "unmute" : "mute")} className="px-2.5 py-1.5 rounded border border-black/20 text-xs">
                  {c.muted ? "Unmute" : "Mute"}
                </button>
                <button type="button" onClick={() => sendAction(c.id, c.on_hold ? "resume" : "hold")} className="px-2.5 py-1.5 rounded border border-black/20 text-xs">
                  {c.on_hold ? "Resume" : "Hold"}
                </button>
                <button type="button" onClick={() => sendAction(c.id, "transfer", { target: transferTo })} className="px-2.5 py-1.5 rounded border border-black/20 text-xs">
                  Transfer
                </button>
                <button type="button" onClick={() => sendAction(c.id, "hangup")} className="px-3 py-1.5 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
                  Hangup &amp; Settle
                </button>
              </div>
            </div>
          ))}
        </div>
      )}
    </ConsoleShell>
  );
}
