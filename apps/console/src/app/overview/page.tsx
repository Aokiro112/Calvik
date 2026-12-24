"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch, formatMicros } from "@/lib/api";

interface OverviewData {
  tenant_name: string;
  mode: string;
  active_dek_version: number;
  rate_limit_rpm: number;
  spend_cap_micros: number;
  metrics: {
    messages_total: number;
    messages_delivered: number;
    calls_total: number;
    active_calls: number;
    dlq_count: number;
    available_micros: number;
    reserved_micros: number;
  };
}

export default function OverviewPage() {
  const [data, setData] = useState<OverviewData | null>(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);

  async function load() {
    setLoading(true);
    setError("");
    try {
      const ov = await apiFetch<OverviewData>("/v1/overview");
      setData(ov);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Failed to load overview");
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    load();
  }, []);

  return (
    <ConsoleShell
      title="Overview & Telemetry"
      subtitle="Live project counters directly from PostgreSQL and tenant ledger."
    >
      <div className="mb-4 flex items-center justify-between">
        <span className="text-xs text-[#63625f]">
          {data ? `Environment: ${data.mode.toUpperCase()} · DEK v${data.active_dek_version} · ${data.rate_limit_rpm} req/min` : ""}
        </span>
        <button
          type="button"
          onClick={load}
          className="px-3 py-1.5 rounded border border-black/20 bg-[#faf6ec] text-xs font-medium hover:bg-[#e9e2d4]"
        >
          Refresh metrics
        </button>
      </div>

      {error && (
        <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">
          {error}
        </div>
      )}

      {loading && !data ? (
        <p className="text-sm text-[#63625f]">Loading metrics...</p>
      ) : data ? (
        <>
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4 mb-6">
            <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4">
              <div className="text-xs text-[#63625f]">Available Wallet</div>
              <div className="text-2xl font-semibold mt-1 font-mono">
                {formatMicros(data.metrics.available_micros)}
              </div>
              <div className="text-[11px] text-[#63625f] mt-1 font-mono">
                Reserved hold: {formatMicros(data.metrics.reserved_micros)}
              </div>
            </div>
            <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4">
              <div className="text-xs text-[#63625f]">Messages Sent</div>
              <div className="text-2xl font-semibold mt-1 font-mono">
                {data.metrics.messages_total}
              </div>
              <div className="text-[11px] text-[#63625f] mt-1">
                {data.metrics.messages_delivered} delivered
              </div>
            </div>
            <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4">
              <div className="text-xs text-[#63625f]">Voice Calls</div>
              <div className="text-2xl font-semibold mt-1 font-mono">
                {data.metrics.calls_total}
              </div>
              <div className="text-[11px] text-[#63625f] mt-1">
                {data.metrics.active_calls} currently active
              </div>
            </div>
            <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4">
              <div className="text-xs text-[#63625f]">Dead-Letter Queue</div>
              <div className="text-2xl font-semibold mt-1 font-mono">
                {data.metrics.dlq_count}
              </div>
              <div className="text-[11px] text-[#63625f] mt-1">
                Failed webhook callbacks
              </div>
            </div>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
            <Link
              href="/messages"
              className="block bg-[#faf6ec] border border-black/15 rounded-lg p-4 hover:border-[#A54E46]"
            >
              <div className="font-medium text-sm">Send SMS / WhatsApp</div>
              <p className="text-xs text-[#63625f] mt-1">
                Dispatch outbound messages with idempotency keys and segmentation inspection.
              </p>
            </Link>
            <Link
              href="/voice"
              className="block bg-[#faf6ec] border border-black/15 rounded-lg p-4 hover:border-[#A54E46]"
            >
              <div className="font-medium text-sm">Launch Voice / SIP Call</div>
              <p className="text-xs text-[#63625f] mt-1">
                Test priority SIP failover trunks and connect LiveKit AI Voice Agents.
              </p>
            </Link>
            <Link
              href="/playground"
              className="block bg-[#faf6ec] border border-black/15 rounded-lg p-4 hover:border-[#A54E46]"
            >
              <div className="font-medium text-sm">Open API Playground</div>
              <p className="text-xs text-[#63625f] mt-1">
                Execute authenticated REST calls against live Calvik endpoints.
              </p>
            </Link>
          </div>
        </>
      ) : null}
    </ConsoleShell>
  );
}
