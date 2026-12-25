"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiDownload, apiFetch, formatMicros } from "@/lib/api";

interface InvoiceItem {
  id: string;
  total_units: number;
  total_carrier_micros: number;
  total_fee_micros: number;
  status: string;
  created_at: string;
}

export default function InvoicesPage() {
  const [invoices, setInvoices] = useState<InvoiceItem[]>([]);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const res = await apiFetch<{ invoices: InvoiceItem[] }>("/v1/billing/invoices");
    setInvoices(res.invoices);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function generateInvoice() {
    setErr("");
    setMsg("");
    try {
      await apiFetch("/v1/billing/invoices", { method: "POST" });
      setMsg("Issued statement from current ledger entries.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to issue statement");
    }
  }

  return (
    <ConsoleShell title="Invoices & CSV Exports" subtitle="Generate billing statements and export auditable CSV ledgers.">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <div className="mb-4 flex flex-wrap gap-3">
        <button type="button" onClick={generateInvoice} className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium">
          Generate Statement
        </button>
        <button
          type="button"
          onClick={() => apiDownload("/v1/billing/export.csv", "calvik-ledger.csv").catch((e) => setErr(e.message))}
          className="px-4 py-2 rounded bg-[#28282A] text-[#F4EDDE] text-xs font-medium"
        >
          Download CSV Ledger Export
        </button>
      </div>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Statement ID</th>
              <th className="p-3">Total Units</th>
              <th className="p-3">Carrier Cost</th>
              <th className="p-3">Platform Fee</th>
              <th className="p-3">Status</th>
            </tr>
          </thead>
          <tbody>
            {invoices.length === 0 ? (
              <tr><td colSpan={5} className="p-4 text-[#63625f]">No invoices generated yet.</td></tr>
            ) : invoices.map((inv) => (
              <tr key={inv.id} className="border-b border-black/10">
                <td className="p-3 font-mono">{inv.id}</td>
                <td className="p-3 font-mono">{inv.total_units}</td>
                <td className="p-3 font-mono">{formatMicros(inv.total_carrier_micros)}</td>
                <td className="p-3 font-mono">{formatMicros(inv.total_fee_micros)}</td>
                <td className="p-3 font-mono">{inv.status}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ConsoleShell>
  );
}
