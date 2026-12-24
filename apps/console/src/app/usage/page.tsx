"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch, formatMicros } from "@/lib/api";

interface UsageRow {
  unit_type: string;
  total_units: number;
  total_carrier_micros: number;
  total_fee_micros: number;
}

export default function UsageAnalyticsPage() {
  const [rows, setRows] = useState<UsageRow[]>([]);
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ breakdown: UsageRow[] }>("/v1/usage/summary");
    setRows(res.breakdown);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  return (
    <ConsoleShell title="Usage Analytics" subtitle="Real metered unit breakdown derived strictly from immutable ledger_entries.">
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}
      <div className="mb-4">
        <button type="button" onClick={load} className="px-3 py-1.5 rounded border border-black/20 text-xs">
          Refresh usage
        </button>
      </div>
      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Unit Type</th>
              <th className="p-3">Billed Units</th>
              <th className="p-3">Carrier Pass-through</th>
              <th className="p-3">Platform Fee</th>
              <th className="p-3">Total Cost</th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 ? (
              <tr><td colSpan={5} className="p-4 text-[#63625f]">No billable units recorded yet.</td></tr>
            ) : rows.map((r) => (
              <tr key={r.unit_type} className="border-b border-black/10">
                <td className="p-3 font-mono font-medium">{r.unit_type}</td>
                <td className="p-3 font-mono">{r.total_units}</td>
                <td className="p-3 font-mono">{formatMicros(r.total_carrier_micros)}</td>
                <td className="p-3 font-mono">{formatMicros(r.total_fee_micros)}</td>
                <td className="p-3 font-mono font-medium">{formatMicros(r.total_carrier_micros + r.total_fee_micros)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ConsoleShell>
  );
}
