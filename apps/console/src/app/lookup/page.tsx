"use client";

import { useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

export default function LookupPage() {
  const [phone, setPhone] = useState("+919876543210");
  const [result, setResult] = useState<Record<string, unknown> | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  async function handleLookup(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setErr("");
    try {
      const res = await apiFetch<Record<string, unknown>>("/v1/lookup", {
        method: "POST",
        body: JSON.stringify({ phone_number: phone }),
      });
      setResult(res);
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Lookup failed");
    } finally {
      setBusy(false);
    }
  }

  return (
    <ConsoleShell title="Number Lookup & Hygiene" subtitle="E.164 normalization, line-type intelligence, and pumping risk scoring.">
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}
      <form onSubmit={handleLookup} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 flex flex-col sm:flex-row gap-3 items-end">
        <div className="flex-1 w-full">
          <label htmlFor="lk-num" className="block text-xs font-medium mb-1">Phone number (E.164)</label>
          <input id="lk-num" required value={phone} onChange={(e) => setPhone(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm font-mono" />
        </div>
        <button type="submit" disabled={busy} className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
          {busy ? "Checking..." : "Run Lookup"}
        </button>
      </form>
      {result && (
        <pre className="p-4 rounded-lg bg-[#28282A] text-[#F4EDDE] text-xs overflow-x-auto">
          {JSON.stringify(result, null, 2)}
        </pre>
      )}
    </ConsoleShell>
  );
}
