"use client";

import { useEffect, useState } from "react";
import { ConsoleShell } from "@/components/ConsoleShell";
import { apiFetch } from "@/lib/api";

interface OrgItem {
  id: string;
  slug: string;
  name: string;
  role: string;
  created_at: string;
}

export default function OrgsPage() {
  const [orgs, setOrgs] = useState<OrgItem[]>([]);
  const [name, setName] = useState("");
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);

  async function load() {
    const res = await apiFetch<{ organizations: OrgItem[] }>("/console/orgs");
    setOrgs(res.organizations);
  }

  useEffect(() => {
    load().catch((e) => setErr(e.message));
  }, []);

  async function handleCreate(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setMsg("");
    setErr("");
    try {
      await apiFetch("/console/orgs", {
        method: "POST",
        body: JSON.stringify({ name }),
      });
      setName("");
      setMsg("Organization created.");
      await load();
    } catch (e) {
      setErr(e instanceof Error ? e.message : "Failed to create organization");
    } finally {
      setBusy(false);
    }
  }

  return (
    <ConsoleShell
      title="Organizations & Tenants"
      subtitle="Top-level organizations own projects, members, and billing isolation."
    >
      {msg && <div className="mb-4 p-3 rounded border border-emerald-700/40 bg-emerald-50 text-xs text-emerald-900">{msg}</div>}
      {err && <div className="mb-4 p-3 rounded border border-[#A54E46] bg-[#A54E46]/10 text-xs text-[#7c2f28]">{err}</div>}

      <form onSubmit={handleCreate} className="mb-6 bg-[#faf6ec] border border-black/15 rounded-lg p-4 flex flex-col sm:flex-row gap-3 items-end">
        <div className="flex-1 w-full">
          <label htmlFor="org-name" className="block text-xs font-medium mb-1">
            New organization name
          </label>
          <input
            id="org-name"
            required
            value={name}
            onChange={(e) => setName(e.target.value)}
            className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm"
            placeholder="Calvik Telecom Production"
          />
        </div>
        <button
          type="submit"
          disabled={busy}
          className="px-4 py-2 rounded bg-[#A54E46] text-[#F4EDDE] text-sm font-medium disabled:opacity-50"
        >
          {busy ? "Creating..." : "Create organization"}
        </button>
      </form>

      <div className="bg-[#faf6ec] border border-black/15 rounded-lg overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="border-b border-black/10 bg-[#e9e2d4]">
            <tr>
              <th className="p-3">Organization</th>
              <th className="p-3">Slug</th>
              <th className="p-3">Role</th>
              <th className="p-3">ID</th>
            </tr>
          </thead>
          <tbody>
            {orgs.map((o) => (
              <tr key={o.id} className="border-b border-black/10">
                <td className="p-3 font-medium">{o.name}</td>
                <td className="p-3 font-mono">{o.slug}</td>
                <td className="p-3">{o.role}</td>
                <td className="p-3 font-mono text-[11px]">{o.id}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ConsoleShell>
  );
}
