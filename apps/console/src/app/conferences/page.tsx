"use client";

import { FormEvent, useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface ConferenceRow {
  id: string;
  friendly_name: string;
  livekit_room: string;
  status: string;
  record_audio: boolean;
  ended_at: string | null;
  created_at: string;
}

interface ParticipantRow {
  id: string;
  identity: string;
  phone_number: string | null;
  call_id: string | null;
  muted: boolean;
  on_hold: boolean;
  status: string;
  joined_at: string;
  left_at: string | null;
}

interface ConferenceDetail {
  conference: ConferenceRow;
  participants: ParticipantRow[];
}

interface ConfEventEntry {
  at: string;
  kind: "info" | "error";
  action: string;
  detail: string;
}

export default function ConferencesPage() {
  const [conferences, setConferences] = useState<ConferenceRow[]>([]);
  const [selected, setSelected] = useState<ConferenceDetail | null>(null);
  const [friendlyName, setFriendlyName] = useState("");
  const [recordAudio, setRecordAudio] = useState(true);
  const [participantIdentity, setParticipantIdentity] = useState("");
  const [participantPhone, setParticipantPhone] = useState("");
  const [participantCallId, setParticipantCallId] = useState("");
  const [lastToken, setLastToken] = useState<{ label: string; token: string; livekitSynced?: boolean } | null>(null);
  const [events, setEvents] = useState<ConfEventEntry[]>([]);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  function pushEvent(kind: "info" | "error", action: string, detail: string) {
    setEvents((prev) => [{ at: new Date().toISOString(), kind, action, detail }, ...prev].slice(0, 30));
  }

  async function loadConferences(selectId?: string) {
    const res = await apiFetch<{ conferences: ConferenceRow[] }>("/v1/conferences");
    setConferences(res.conferences);
    const targetId = selectId || selected?.conference.id;
    if (targetId) {
      try {
        const detail = await apiFetch<ConferenceDetail>(`/v1/conferences/${targetId}`);
        setSelected(detail);
      } catch {
        setSelected(null);
      }
    }
  }

  useEffect(() => {
    loadConferences().catch((e) => {
      const m = e instanceof Error ? e.message : "Failed to load conferences";
      setErr(m);
      pushEvent("error", "list_conferences", m);
    });
  }, []);

  async function handleCreate(e: FormEvent) {
    e.preventDefault();
    setErr("");
    setMsg("");
    setBusy(true);
    try {
      const res = await apiFetch<{
        id: string;
        friendly_name: string;
        livekit_room: string;
        livekit_synced: boolean;
        host_token: string;
        status: string;
      }>("/v1/conferences", {
        method: "POST",
        body: JSON.stringify({ friendly_name: friendlyName, record_audio: recordAudio }),
      });
      setFriendlyName("");
      setMsg(`Conference "${res.friendly_name}" created in room ${res.livekit_room}.`);
      setLastToken({ label: `Host token (${res.friendly_name})`, token: res.host_token, livekitSynced: res.livekit_synced });
      pushEvent("info", "create_conference", `Created ${res.friendly_name} (${res.id}), livekit_synced=${res.livekit_synced}`);
      await loadConferences(res.id);
    } catch (e) {
      const m = e instanceof Error ? e.message : "Failed to create conference";
      setErr(m);
      pushEvent("error", "create_conference", m);
    } finally {
      setBusy(false);
    }
  }

  async function inspectConference(id: string) {
    setErr("");
    try {
      const detail = await apiFetch<ConferenceDetail>(`/v1/conferences/${id}`);
      setSelected(detail);
      pushEvent("info", "inspect_conference", `Loaded ${detail.conference.friendly_name} (${detail.participants.length} participants)`);
    } catch (e) {
      const m = e instanceof Error ? e.message : "Failed to load conference detail";
      setErr(m);
      pushEvent("error", "inspect_conference", m);
    }
  }

  async function handleAddParticipant(e: FormEvent) {
    e.preventDefault();
    if (!selected) return;
    setErr("");
    setMsg("");
    setBusy(true);
    try {
      const payload: Record<string, unknown> = { identity: participantIdentity };
      if (participantPhone.trim()) payload.phone_number = participantPhone.trim();
      if (participantCallId.trim()) payload.call_id = participantCallId.trim();
      const res = await apiFetch<{
        participant_id: string;
        identity: string;
        livekit_room: string;
        token: string;
        status: string;
      }>(`/v1/conferences/${selected.conference.id}/participants`, {
        method: "POST",
        body: JSON.stringify(payload),
      });
      setParticipantIdentity("");
      setParticipantPhone("");
      setParticipantCallId("");
      setMsg(`Added participant "${res.identity}" to ${res.livekit_room}.`);
      setLastToken({ label: `Participant token (${res.identity})`, token: res.token });
      pushEvent("info", "add_participant", `Joined ${res.identity} (${res.participant_id})`);
      await loadConferences(selected.conference.id);
    } catch (e) {
      const m = e instanceof Error ? e.message : "Failed to add participant";
      setErr(m);
      pushEvent("error", "add_participant", m);
    } finally {
      setBusy(false);
    }
  }

  async function toggleMute(p: ParticipantRow) {
    if (!selected) return;
    setErr("");
    setMsg("");
    try {
      const nextMuted = !p.muted;
      await apiFetch(`/v1/conferences/${selected.conference.id}/participants/${p.id}/mute`, {
        method: "POST",
        body: JSON.stringify({ muted: nextMuted }),
      });
      setMsg(`${p.identity} ${nextMuted ? "muted" : "unmuted"}.`);
      pushEvent("info", nextMuted ? "mute_participant" : "unmute_participant", `${p.identity} (${p.id}) muted=${nextMuted}`);
      await loadConferences(selected.conference.id);
    } catch (e) {
      const m = e instanceof Error ? e.message : "Failed to toggle mute";
      setErr(m);
      pushEvent("error", "mute_participant", m);
    }
  }

  async function removeParticipant(p: ParticipantRow) {
    if (!selected) return;
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/v1/conferences/${selected.conference.id}/participants/${p.id}`, {
        method: "DELETE",
      });
      setMsg(`Removed ${p.identity} from conference.`);
      pushEvent("info", "remove_participant", `Removed ${p.identity} (${p.id})`);
      await loadConferences(selected.conference.id);
    } catch (e) {
      const m = e instanceof Error ? e.message : "Failed to remove participant";
      setErr(m);
      pushEvent("error", "remove_participant", m);
    }
  }

  async function endConference() {
    if (!selected) return;
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/v1/conferences/${selected.conference.id}/end`, {
        method: "POST",
      });
      setMsg(`Conference "${selected.conference.friendly_name}" ended.`);
      pushEvent("info", "end_conference", `Ended ${selected.conference.friendly_name} (${selected.conference.id})`);
      await loadConferences(selected.conference.id);
    } catch (e) {
      const m = e instanceof Error ? e.message : "Failed to end conference";
      setErr(m);
      pushEvent("error", "end_conference", m);
    }
  }

  const activeParticipants = selected ? selected.participants.filter((p) => p.status === "joined") : [];

  return (
    <ConsoleShell
      title="Conference Calling"
      subtitle="Create multi-party LiveKit rooms, join callers, control mute state, remove participants, and inspect conference events."
    >
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
        <div className="space-y-6">
          <form onSubmit={handleCreate} className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-3">
            <h2 className="text-sm font-semibold">Create Conference Room</h2>
            <div>
              <label htmlFor="conf-name" className="block text-xs font-medium mb-1">Friendly Name</label>
              <input
                id="conf-name"
                value={friendlyName}
                onChange={(e) => setFriendlyName(e.target.value)}
                placeholder="e.g. Support Escalation Bridge"
                required
                className="w-full rounded border border-black/20 bg-white px-3 py-1.5 text-xs"
              />
            </div>
            <label className="flex items-center gap-2 text-xs">
              <input
                type="checkbox"
                checked={recordAudio}
                onChange={(e) => setRecordAudio(e.target.checked)}
              />
              Record conference audio
            </label>
            <button
              type="submit"
              disabled={busy}
              className="w-full py-2 rounded bg-[#28282A] text-[#F4EDDE] text-xs font-medium disabled:opacity-50"
            >
              {busy ? "Creating..." : "Create Conference"}
            </button>
          </form>

          <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-hidden">
            <div className="px-4 py-3 border-b border-black/10 bg-[#e9e2d4] flex items-center justify-between">
              <h2 className="text-xs font-semibold">Conferences ({conferences.length})</h2>
              <button type="button" onClick={() => loadConferences()} className="px-2 py-1 rounded border border-black/20 bg-white text-[11px]">
                Refresh
              </button>
            </div>
            {conferences.length === 0 ? (
              <p className="p-4 text-xs text-[#63625f]">No conferences yet. Create one above.</p>
            ) : (
              <ul className="divide-y divide-black/10">
                {conferences.map((c) => (
                  <li key={c.id} className="p-3 flex items-center justify-between gap-2">
                    <div className="min-w-0">
                      <div className="text-xs font-semibold truncate">{c.friendly_name}</div>
                      <div className="text-[11px] font-mono text-[#63625f] truncate">{c.livekit_room}</div>
                      <div className="text-[10px] font-mono mt-0.5">
                        status: <span className={c.status === "active" ? "text-emerald-700 font-semibold" : "text-[#63625f]"}>{c.status}</span>
                        {c.record_audio ? " · rec" : ""}
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() => inspectConference(c.id)}
                      className="shrink-0 px-2.5 py-1 rounded bg-[#28282A] text-[#F4EDDE] text-[11px]"
                    >
                      Manage
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>

        <div className="lg:col-span-2 space-y-6">
          <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4 space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-black/10 pb-3">
              <div>
                <h2 className="text-sm font-semibold">
                  {selected ? selected.conference.friendly_name : "Conference Room Inspector"}
                </h2>
                <p className="text-xs font-mono text-[#63625f]">
                  {selected
                    ? `${selected.conference.livekit_room} · ${selected.conference.status} · ${activeParticipants.length} active participant(s)`
                    : "Select a conference on the left to manage participants."}
                </p>
              </div>
              {selected && selected.conference.status === "active" && (
                <button
                  type="button"
                  onClick={endConference}
                  className="px-3 py-1.5 rounded bg-[#A54E46] text-[#F4EDDE] text-xs font-medium"
                >
                  End Conference
                </button>
              )}
            </div>

            {lastToken && (
              <div className="p-3 rounded border border-black/15 bg-white space-y-1">
                <div className="flex items-center justify-between text-xs font-semibold">
                  <span>{lastToken.label}</span>
                  {lastToken.livekitSynced !== undefined && (
                    <span className="font-mono text-[11px]">
                      livekit_synced: {String(lastToken.livekitSynced)}
                    </span>
                  )}
                </div>
                <div className="font-mono text-[11px] break-all text-[#63625f]">{lastToken.token}</div>
                <button
                  type="button"
                  onClick={() => navigator.clipboard?.writeText(lastToken.token)}
                  className="px-2 py-0.5 rounded border border-black/20 text-[11px]"
                >
                  Copy LiveKit JWT
                </button>
              </div>
            )}

            {selected && (
              <>
                <form onSubmit={handleAddParticipant} className="grid grid-cols-1 md:grid-cols-4 gap-2 items-end bg-white border border-black/10 rounded p-3">
                  <div>
                    <label htmlFor="conf-part-id" className="block text-[11px] font-medium mb-1">Participant Identity</label>
                    <input
                      id="conf-part-id"
                      value={participantIdentity}
                      onChange={(e) => setParticipantIdentity(e.target.value)}
                      placeholder="e.g. agent-alex"
                      required
                      className="w-full rounded border border-black/20 px-2.5 py-1.5 text-xs font-mono"
                    />
                  </div>
                  <div>
                    <label htmlFor="conf-part-phone" className="block text-[11px] font-medium mb-1">Phone (E.164, opt)</label>
                    <input
                      id="conf-part-phone"
                      value={participantPhone}
                      onChange={(e) => setParticipantPhone(e.target.value)}
                      placeholder="+15550101234"
                      className="w-full rounded border border-black/20 px-2.5 py-1.5 text-xs font-mono"
                    />
                  </div>
                  <div>
                    <label htmlFor="conf-part-call" className="block text-[11px] font-medium mb-1">Call ID (UUID, opt)</label>
                    <input
                      id="conf-part-call"
                      value={participantCallId}
                      onChange={(e) => setParticipantCallId(e.target.value)}
                      placeholder="Optional call UUID"
                      className="w-full rounded border border-black/20 px-2.5 py-1.5 text-xs font-mono"
                    />
                  </div>
                  <button
                    type="submit"
                    disabled={busy || selected.conference.status !== "active"}
                    className="px-3 py-1.5 rounded bg-[#28282A] text-[#F4EDDE] text-xs font-medium disabled:opacity-50"
                  >
                    Add Participant
                  </button>
                </form>

                <div>
                  <h3 className="text-xs font-semibold mb-2">Participants ({selected.participants.length})</h3>
                  {selected.participants.length === 0 ? (
                    <p className="text-xs text-[#63625f]">No participants have joined this conference yet.</p>
                  ) : (
                    <div className="overflow-x-auto border border-black/10 rounded bg-white">
                      <table className="w-full text-left text-xs">
                        <thead className="border-b border-black/10 bg-[#e9e2d4]">
                          <tr>
                            <th className="p-2.5">Identity</th>
                            <th className="p-2.5">Phone / Call</th>
                            <th className="p-2.5">Status</th>
                            <th className="p-2.5">Controls</th>
                          </tr>
                        </thead>
                        <tbody>
                          {selected.participants.map((p) => (
                            <tr key={p.id} className="border-b border-black/10">
                              <td className="p-2.5 font-mono font-medium">{p.identity}</td>
                              <td className="p-2.5 font-mono text-[11px] text-[#63625f]">
                                {p.phone_number || p.call_id || "WebRTC / LiveKit"}
                              </td>
                              <td className="p-2.5 font-mono text-[11px]">
                                {p.status} {p.muted ? "· muted" : ""} {p.on_hold ? "· hold" : ""}
                              </td>
                              <td className="p-2.5">
                                {p.status === "joined" && selected.conference.status === "active" ? (
                                  <div className="flex flex-wrap gap-1.5">
                                    <button
                                      type="button"
                                      onClick={() => toggleMute(p)}
                                      className="px-2 py-1 rounded border border-black/20 text-[11px]"
                                    >
                                      {p.muted ? "Unmute" : "Mute"}
                                    </button>
                                    <button
                                      type="button"
                                      onClick={() => removeParticipant(p)}
                                      className="px-2 py-1 rounded bg-[#A54E46] text-[#F4EDDE] text-[11px]"
                                    >
                                      Remove
                                    </button>
                                  </div>
                                ) : (
                                  <span className="text-[11px] text-[#63625f]">left</span>
                                )}
                              </td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                </div>
              </>
            )}
          </div>

          <div className="bg-[#faf6ec] border border-black/15 rounded-lg p-4">
            <div className="flex items-center justify-between mb-2">
              <h3 className="text-xs font-semibold">Conference Event &amp; Error History</h3>
              <button type="button" onClick={() => setEvents([])} className="px-2 py-0.5 rounded border border-black/20 text-[11px]">
                Clear Log
              </button>
            </div>
            {events.length === 0 ? (
              <p className="text-xs text-[#63625f]">No conference actions recorded in this session yet.</p>
            ) : (
              <ul className="space-y-1.5 text-[11px] font-mono max-h-52 overflow-y-auto">
                {events.map((ev, i) => (
                  <li
                    key={`${ev.at}-${i}`}
                    className={`p-2 rounded border ${
                      ev.kind === "error"
                        ? "border-[#A54E46]/40 bg-[#A54E46]/10 text-[#7c2f28]"
                        : "border-black/10 bg-white"
                    }`}
                  >
                    <span className="text-[#63625f]">{ev.at}</span> · <strong>{ev.action}</strong> — {ev.detail}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      </div>
    </ConsoleShell>
  );
}
