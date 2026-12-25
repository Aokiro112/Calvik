"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { API_URL, apiDownload, apiFetch } from "@/lib/api";

interface CallSummary {
  id: string;
  direction: string;
  from: string;
  to: string;
  livekit_room: string;
  status: string;
  duration_sec: number;
  terminal_source: string | null;
  recording_s3_key: string | null;
  created_at: string;
}

interface CallDetail {
  call: CallSummary & { summary: string | null };
  leg_attempts: { attempt_no: number; provider: string; sip_status: number; q850_cause: string; failover_reason: string | null; setup_latency_ms: number }[];
  transcripts: { id: string; speaker: string; text: string; stt_ms: number; llm_ttft_ms: number; tts_ms: number; seq_no: number }[];
}

export default function CallHistoryPage() {
  const [calls, setCalls] = useState<CallSummary[]>([]);
  const [detail, setDetail] = useState<CallDetail | null>(null);
  const [statusFilter, setStatusFilter] = useState("");
  const [signedAudioUrl, setSignedAudioUrl] = useState("");
  const [signedExpiresAt, setSignedExpiresAt] = useState("");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  async function load() {
    const q = statusFilter ? `?status=${statusFilter}` : "";
    const res = await apiFetch<{ calls: CallSummary[] }>(`/v1/calls${q}`);
    setCalls(res.calls);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, [statusFilter]);

  async function inspectCall(id: string, clearStatus = true) {
    setErr("");
    if (clearStatus) setMsg("");
    setSignedAudioUrl("");
    setSignedExpiresAt("");
    try {
      const res = await apiFetch<CallDetail>(`/v1/calls/${id}`);
      setDetail(res);
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to load call detail");
    }
  }

  async function generateSignedUrl(callId: string) {
    setErr("");
    setMsg("");
    try {
      const res = await apiFetch<{ download_path: string; expires_at: string }>(`/v1/calls/${callId}/recording/signed-url`, {
        method: "POST",
      });
      const fullUrl = `${API_URL}${res.download_path}`;
      setSignedAudioUrl(fullUrl);
      setSignedExpiresAt(res.expires_at);
      setMsg(`Signed download URL generated (expires ${res.expires_at}).`);
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to generate signed URL");
    }
  }

  async function deleteRecording(callId: string) {
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/v1/calls/${callId}/recording`, { method: "DELETE" });
      setSignedAudioUrl("");
      setSignedExpiresAt("");
      setMsg("Recording deleted from S3 storage and database.");
      await inspectCall(callId, false);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to delete recording");
    }
  }

  return (
    <ConsoleShell title="Call History & Transcripts" subtitle="Inspect SIP crankback attempts, Voice AI latency metrics, and WAV recordings.">
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <div className="mb-4 flex gap-3 items-center">
        <select aria-label="Filter call status" value={statusFilter} onChange={(e) => setStatusFilter(e.target.value)} className="rounded border border-black/20 bg-white px-3 py-1.5 text-xs">
          <option value="">All statuses</option>
          <option value="in_progress">in_progress</option>
          <option value="completed">completed</option>
          <option value="busy">busy</option>
          <option value="failed">failed</option>
        </select>
        <button type="button" onClick={load} className="px-3 py-1.5 rounded border border-black/20 text-xs">
          Refresh
        </button>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
        <div className="lg:col-span-2 bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="border-b border-black/10 bg-[#e9e2d4]">
              <tr>
                <th className="p-3">From -&gt; To</th>
                <th className="p-3">Status</th>
                <th className="p-3">Duration</th>
                <th className="p-3">Closure</th>
                <th className="p-3">Inspect</th>
              </tr>
            </thead>
            <tbody>
              {calls.map((c) => (
                <tr key={c.id} className="border-b border-black/10">
                  <td className="p-3 font-mono">{c.from} -&gt; {c.to}</td>
                  <td className="p-3 font-mono">{c.status}</td>
                  <td className="p-3 font-mono">{c.duration_sec}s</td>
                  <td className="p-3 font-mono text-[11px]">{c.terminal_source || "-"}</td>
                  <td className="p-3">
                    <button type="button" onClick={() => inspectCall(c.id)} className="px-2.5 py-1 rounded bg-[#28282A] text-[#F4EDDE] text-[11px]">
                      Inspect
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-4">
          <h2 className="text-sm font-semibold">Call Inspector</h2>
          {!detail ? (
            <p className="text-xs text-[#63625f]">Select a call to view SIP failover legs, AI transcripts, and recording.</p>
          ) : (
            <>
              <div className="text-xs space-y-1">
                <div className="font-mono text-[11px] break-all">Room: {detail.call.livekit_room}</div>
                <div>Summary: {detail.call.summary || "Session in progress"}</div>
                {detail.call.recording_s3_key && (
                  <div className="mt-2 space-y-2">
                    <div className="flex flex-wrap gap-2">
                      <button
                        type="button"
                        onClick={() => apiDownload(`/v1/calls/${detail.call.id}/recording`, `recording-${detail.call.id}.wav`)}
                        className="px-3 py-1.5 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium"
                      >
                        Download Recording (.wav)
                      </button>
                      <button
                        type="button"
                        onClick={() => generateSignedUrl(detail.call.id)}
                        className="px-3 py-1.5 rounded border border-black/20 bg-white text-xs font-medium"
                      >
                        Play / Signed URL
                      </button>
                      <button
                        type="button"
                        onClick={() => deleteRecording(detail.call.id)}
                        className="px-3 py-1.5 rounded border border-[#A54E46]/40 text-[#7c2f28] bg-white text-xs font-medium"
                      >
                        Delete Recording
                      </button>
                    </div>
                    {signedAudioUrl && (
                      <div className="p-2 rounded border border-black/10 bg-white space-y-1">
                        <audio controls src={signedAudioUrl} className="w-full h-8" />
                        <div className="font-mono text-[10px] break-all text-[#63625f]">
                          Signed until {signedExpiresAt}: {signedAudioUrl}
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </div>

              <div>
                <h3 className="text-xs font-semibold mb-1">SIP Trunk Leg Attempts</h3>
                <ul className="space-y-1 text-[11px] font-mono">
                  {detail.leg_attempts.map((l) => (
                    <li key={l.attempt_no} className="p-2 rounded bg-white border border-black/10">
                      #{l.attempt_no} · {l.provider} · SIP {l.sip_status} ({l.setup_latency_ms}ms)
                      {l.failover_reason && <div className="text-[#A54E46]">{l.failover_reason}</div>}
                    </li>
                  ))}
                </ul>
              </div>

              <div>
                <h3 className="text-xs font-semibold mb-1">Conversation Transcripts</h3>
                <ul className="space-y-1.5 text-xs">
                  {detail.transcripts.map((t) => (
                    <li key={t.id} className="p-2 rounded bg-white border border-black/10">
                      <div className="flex justify-between text-[10px] font-mono text-[#63625f]">
                        <span>{t.speaker.toUpperCase()}</span>
                        <span>STT {t.stt_ms}ms · LLM {t.llm_ttft_ms}ms · TTS {t.tts_ms}ms</span>
                      </div>
                      <div className="mt-0.5">{t.text}</div>
                    </li>
                  ))}
                </ul>
              </div>
            </>
          )}
        </div>
      </div>
    </ConsoleShell>
  );
}
