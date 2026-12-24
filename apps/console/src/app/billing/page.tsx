"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch, formatMicros } from "@/lib/api";

interface WalletData {
  available_micros: number;
  reserved_micros: number;
  version: number;
}
interface LedgerRow {
  id: string;
  idempotency_key: string;
  entry_kind: string;
  unit_type: string;
  units: number;
  amount_signed_micros: number;
  balance_after_micros: number;
  description: string;
  created_at: string;
}

export default function BillingWalletPage() {
  const [wallet, setWallet] = useState<WalletData | null>(null);
  const [entries, setEntries] = useState<LedgerRow[]>([]);
  const [topupUsd, setTopupUsd] = useState("5.00");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const [w, l] = await Promise.all([
      apiFetch<WalletData>("/v1/billing/wallet"),
      apiFetch<{ entries: LedgerRow[] }>("/v1/billing/ledger"),
    ]);
    setWallet(w);
    setEntries(l.entries);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function handleTopup(e: React.FormEvent) {
    e.preventDefault();
    setErr("");
    setMsg("");
    const micros = Math.round(Number(topupUsd) * 1_000_000);
    try {
      await apiFetch("/v1/billing/topup", {
        method: "POST",
        body: JSON.stringify({ amount_micros: micros, description: `Console topup ($${topupUsd})` }),
      });
      setMsg(`Credited $${topupUsd} atomically.`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Topup failed");
    }
  }

  return (
    <ConsoleShell title="Billing & Append-Only Wallet Ledger" subtitle="Duplicate-proof ledger_entries (UNIQUE idempotency_key + DB immutability trigger).">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <div className="grid grid-cols-1 md:grid-cols-2 gap-4 mb-6">
        <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4">
          <div className="text-xs text-[#63625f]">Available Balance</div>
          <div className="text-2xl font-semibold font-mono mt-1">{wallet ? formatMicros(wallet.available_micros) : "-"}</div>
          <div className="text-xs font-mono text-[#63625f] mt-1">
            Reserved call holds: {wallet ? formatMicros(wallet.reserved_micros) : "-"} · Balance v{wallet?.version ?? 0}
          </div>
        </div>

        <form onSubmit={handleTopup} className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 flex gap-3 items-end">
          <div className="flex-1">
            <label htmlFor="topup-usd" className="block text-xs font-medium mb-1">Credit Topup (USD)</label>
            <input id="topup-usd" type="number" step="0.5" min="1" value={topupUsd} onChange={(e) => setTopupUsd(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-xs font-mono" />
          </div>
          <button type="submit" className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
            Add credit
          </button>
        </form>
      </div>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Kind</th>
              <th className="p-3">Description</th>
              <th className="p-3">Idempotency Key</th>
              <th className="p-3">Delta</th>
              <th className="p-3">Balance After</th>
            </tr>
          </thead>
          <tbody>
            {entries.map((e) => (
              <tr key={e.id} className="border-b border-black/10">
                <td className="p-3 font-mono">{e.entry_kind}</td>
                <td className="p-3">{e.description}</td>
                <td className="p-3 font-mono text-[11px]">{e.idempotency_key}</td>
                <td className={`p-3 font-mono ${e.amount_signed_micros < 0 ? "text-[#A54E46]" : "text-emerald-700"}`}>
                  {formatMicros(e.amount_signed_micros)}
                </td>
                <td className="p-3 font-mono">{formatMicros(e.balance_after_micros)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ConsoleShell>
  );
}
