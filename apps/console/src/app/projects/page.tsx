"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch, formatMicros, setActiveTenantId } from "@/lib/api";

interface ProjectItem {
  id: string;
  org_id: string;
  slug: string;
  name: string;
  mode: string;
  spend_cap_micros: number;
  rate_limit_rpm: number;
  active_dek_version: number;
  available_micros: number;
}

interface OrgItem {
  id: string;
  name: string;
}

export default function ProjectsPage() {
  const [projects, setProjects] = useState<ProjectItem[]>([]);
  const [orgs, setOrgs] = useState<OrgItem[]>([]);
  const [name, setName] = useState("");
  const [orgId, setOrgId] = useState("");
  const [mode, setMode] = useState("live");
  const [rateRpm, setRateRpm] = useState("600");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  async function load() {
    const [p, o] = await Promise.all([
      apiFetch<{ projects: ProjectItem[] }>("/console/projects"),
      apiFetch<{ organizations: OrgItem[] }>("/console/orgs"),
    ]);
    setProjects(p.projects);
    setOrgs(o.organizations);
    if (!orgId && o.organizations[0]) setOrgId(o.organizations[0].id);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setErr("");
    setMsg("");
    try {
      await apiFetch("/console/projects", {
        method: "POST",
        body: JSON.stringify({
          org_id: orgId || undefined,
          name,
          mode,
          rate_limit_rpm: Number(rateRpm) || 600,
        }),
      });
      setName("");
      setMsg("Project created with isolated RLS tenant & DEK v1.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to create project");
    } finally {
      setBusy(false);
    }
  }

  async function toggleMode(p: ProjectItem) {
    const nextMode = p.mode === "sandbox" ? "live" : "sandbox";
    try {
      await apiFetch(`/console/projects/${p.id}`, {
        method: "PATCH",
        body: JSON.stringify({ mode: nextMode }),
      });
      setMsg(`Updated ${p.name} mode to ${nextMode}.`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Update failed");
    }
  }

  async function updateSpendCap(p: ProjectItem, usdRaw: string | null) {
    if (!usdRaw) return;
    const micros = Math.round(Number(usdRaw) * 1_000_000);
    if (!Number.isFinite(micros) || micros < 0) {
      setErr("Spend cap must be a valid non-negative USD amount.");
      return;
    }
    setErr("");
    setMsg("");
    try {
      await apiFetch(`/console/projects/${p.id}`, {
        method: "PATCH",
        body: JSON.stringify({ spend_cap_micros: micros }),
      });
      setMsg(`Updated ${p.name} spend cap to $${(micros / 1_000_000).toFixed(2)}.`);
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Spend cap update failed");
    }
  }

  function switchProject(id: string) {
    setActiveTenantId(id);
    window.location.href = "/overview";
  }

  return (
    <ConsoleShell
      title="Projects & Subaccounts"
      subtitle="Each project maps to an RLS-isolated tenant_id with its own wallet, DEK keyring, and rate limit."
    >
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <form onSubmit={handleCreate} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 grid grid-cols-1 md:grid-cols-5 gap-3 items-end">
        <div>
          <label htmlFor="prj-org" className="block text-xs font-medium mb-1">Organization</label>
          <select id="prj-org" value={orgId} onChange={(e) => setOrgId(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
            {orgs.map((o) => <option key={o.id} value={o.id}>{o.name}</option>)}
          </select>
        </div>
        <div className="md:col-span-2">
          <label htmlFor="prj-name" className="block text-xs font-medium mb-1">Project name</label>
          <input id="prj-name" required value={name} onChange={(e) => setName(e.target.value)} className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm" placeholder="Production Voice App" />
        </div>
        <div>
          <label htmlFor="prj-mode" className="block text-xs font-medium mb-1">Mode</label>
          <select id="prj-mode" value={mode} onChange={(e) => setMode(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2.5 py-2 text-xs">
            <option value="sandbox">sandbox</option>
            <option value="live">live</option>
          </select>
        </div>
        <div className="flex gap-2">
          <div className="w-20">
            <label htmlFor="prj-rpm" className="block text-xs font-medium mb-1">RPM</label>
            <input id="prj-rpm" type="number" min={1} value={rateRpm} onChange={(e) => setRateRpm(e.target.value)} className="w-full rounded border border-black/20 bg-white px-2 py-2 text-xs" />
          </div>
          <button type="submit" disabled={busy} className="flex-1 rounded bg-[#A54E46] text-[#F4EDDE] px-3 py-2 text-xs font-medium disabled:opacity-50">
            {busy ? "Creating..." : "Create"}
          </button>
        </div>
      </form>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Project</th>
              <th className="p-3">Mode</th>
              <th className="p-3">Balance</th>
              <th className="p-3">Spend Cap</th>
              <th className="p-3">Rate Limit</th>
              <th className="p-3">DEK</th>
              <th className="p-3">Actions</th>
            </tr>
          </thead>
          <tbody>
            {projects.map((p) => (
              <tr key={p.id} className="border-b border-black/10">
                <td className="p-3">
                  <div className="font-medium">{p.name}</div>
                  <div className="font-mono text-[11px] text-[#63625f]">{p.id}</div>
                </td>
                <td className="p-3 uppercase font-mono">{p.mode}</td>
                <td className="p-3 font-mono">{formatMicros(p.available_micros)}</td>
                <td className="p-3 font-mono">{formatMicros(p.spend_cap_micros)}</td>
                <td className="p-3 font-mono">{p.rate_limit_rpm}/min</td>
                <td className="p-3 font-mono">v{p.active_dek_version}</td>
                <td className="p-3 flex flex-wrap gap-2">
                  <button type="button" onClick={() => switchProject(p.id)} className="px-2.5 py-1 rounded bg-[#28282A] text-[#F4EDDE] text-[11px]">
                    Select
                  </button>
                  <button type="button" onClick={() => toggleMode(p)} className="px-2.5 py-1 rounded border border-black/20 text-[11px]">
                    Toggle mode
                  </button>
                  <button
                    type="button"
                    onClick={() => updateSpendCap(p, window.prompt(`New spend cap (USD) for ${p.name}:`, (p.spend_cap_micros / 1_000_000).toFixed(2)))}
                    className="px-2.5 py-1 rounded border border-black/20 text-[11px]"
                  >
                    Set cap
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ConsoleShell>
  );
}
