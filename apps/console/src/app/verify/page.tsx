"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface VerifyItem {
  id: string;
  to: string;
  channel: string;
  attempts: number;
  status: string;
  created_at: string;
}

export default function VerifyPage() {
  const [list, setList] = useState<VerifyItem[]>([]);
  const [to, setTo] = useState("+14155550199");
  const [channel, setChannel] = useState("sms");
  const [vid, setVid] = useState("");
  const [code, setCode] = useState("");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ verifications: VerifyItem[] }>("/v1/verifications");
    setList(res.verifications);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function startChallenge(e: React.FormEvent) {
    e.preventDefault();
    setErr("");
    setMsg("");
    try {
      const res = await apiFetch<{ id: string; sandbox_code?: string }>("/v1/verify/start", {
        method: "POST",
        body: JSON.stringify({ to, channel }),
      });
      setVid(res.id);
      if (res.sandbox_code) setCode(res.sandbox_code);
      setMsg(`OTP started (${res.id})${res.sandbox_code ? ` · Sandbox OTP: ${res.sandbox_code}` : ""}`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Start failed");
    }
  }

  async function checkChallenge(e: React.FormEvent) {
    e.preventDefault();
    setErr("");
    setMsg("");
    try {
      const res = await apiFetch<{ valid: boolean; status: string }>("/v1/verify/check", {
        method: "POST",
        body: JSON.stringify({ verification_id: vid || undefined, to, code }),
      });
      setMsg(res.valid ? "Verification approved & billed once." : "Incorrect code; attempt incremented.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Check failed");
    }
  }

  return (
    <ConsoleShell title="OTP Verification (Verify)" subtitle="Start SMS/WhatsApp/Voice OTP challenges and validate attempts cleanly.">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <div className="grid grid-cols-1 md:grid-cols-2 gap-6 mb-6">
        <form onSubmit={startChallenge} className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-3">
          <h2 className="text-sm font-semibold">1. Start Verification</h2>
          <div className="grid grid-cols-2 gap-2">
            <div>
              <label htmlFor="vf-to" className="block text-xs font-medium mb-1">Target E.164</label>
              <input id="vf-to" required value={to} onChange={(e) => setTo(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs font-mono" />
            </div>
            <div>
              <label htmlFor="vf-ch" className="block text-xs font-medium mb-1">Channel</label>
              <select id="vf-ch" value={channel} onChange={(e) => setChannel(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
                <option value="sms">sms</option>
                <option value="whatsapp">whatsapp</option>
                <option value="voice">voice</option>
              </select>
            </div>
          </div>
          <button type="submit" className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
            Send OTP challenge
          </button>
        </form>

        <form onSubmit={checkChallenge} className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-3">
          <h2 className="text-sm font-semibold">2. Check OTP Code</h2>
          <div className="grid grid-cols-2 gap-2">
            <div>
              <label htmlFor="vf-id" className="block text-xs font-medium mb-1">Verification ID</label>
              <input id="vf-id" value={vid} onChange={(e) => setVid(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs font-mono" />
            </div>
            <div>
              <label htmlFor="vf-code" className="block text-xs font-medium mb-1">6-digit code</label>
              <input id="vf-code" required value={code} onChange={(e) => setCode(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs font-mono" />
            </div>
          </div>
          <button type="submit" className="px-4 py-2 rounded bg-[#28282A] text-[#F4EDDE] text-xs font-medium">
            Verify code
          </button>
        </form>
      </div>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Target</th>
              <th className="p-3">Channel</th>
              <th className="p-3">Attempts</th>
              <th className="p-3">Status</th>
            </tr>
          </thead>
          <tbody>
            {list.map((v) => (
              <tr key={v.id} className="border-b border-black/10">
                <td className="p-3 font-mono">{v.to}</td>
                <td className="p-3 font-mono">{v.channel}</td>
                <td className="p-3 font-mono">{v.attempts}</td>
                <td className="p-3 font-mono">{v.status}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ConsoleShell>
  );
}
