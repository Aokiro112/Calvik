"use client";

import Link from "next/link";
import { usePathname, useRouter } from "next/navigation";
import { useEffect, useState } from "react";
import {
  apiFetch,
  formatMicros,
  getActiveTenantId,
  getToken,
  setActiveTenantId,
  setToken,
  SITE_URL,
} from "@/lib/api";

export interface ConsoleTenant {
  id: string;
  org_id: string;
  name: string;
  slug: string;
  mode: string;
  available_micros: number;
}

export interface ConsoleOrg {
  id: string;
  name: string;
  slug: string;
  role: string;
}

export interface ConsoleUser {
  id: string;
  email: string;
  full_name: string;
  role: string;
}

const NAV_GROUPS = [
  {
    label: "Core",
    items: [
      { href: "/overview", label: "Overview" },
      { href: "/orgs", label: "Organizations" },
      { href: "/projects", label: "Projects" },
      { href: "/keys", label: "API Keys" },
    ],
  },
  {
    label: "Messaging",
    items: [
      { href: "/numbers", label: "Phone Numbers" },
      { href: "/messages", label: "Messages" },
      { href: "/lookup", label: "Number Lookup" },
      { href: "/verify", label: "OTP Verification" },
    ],
  },
  {
    label: "Voice & AI",
    items: [
      { href: "/voice", label: "Programmable Voice" },
      { href: "/calls/active", label: "Active Calls" },
      { href: "/calls", label: "Call History" },
      { href: "/conferences", label: "Conferences" },
      { href: "/agents", label: "Voice AI Agents" },
    ],
  },
  {
    label: "Events & Vault",
    items: [
      { href: "/webhooks", label: "Webhooks" },
      { href: "/webhooks/deliveries", label: "Delivery History" },
      { href: "/webhooks/dlq", label: "Dead-Letter Queue" },
      { href: "/providers", label: "Providers Vault" },
    ],
  },
  {
    label: "Billing & Security",
    items: [
      { href: "/usage", label: "Usage Analytics" },
      { href: "/billing", label: "Billing & Wallet" },
      { href: "/invoices", label: "Invoices & Exports" },
      { href: "/audit-logs", label: "Audit Logs" },
      { href: "/security", label: "Security & Keys" },
      { href: "/playground", label: "API Playground" },
    ],
  },
];

export function ConsoleShell({
  title,
  subtitle,
  children,
}: {
  title: string;
  subtitle?: string;
  children: React.ReactNode;
}) {
  const pathname = usePathname();
  const router = useRouter();
  const [user, setUser] = useState<ConsoleUser | null>(null);
  const [tenants, setTenants] = useState<ConsoleTenant[]>([]);
  const [activeTenant, setActiveTenant] = useState<string>("");
  const [menuOpen, setMenuOpen] = useState(false);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    const tok = getToken();
    if (!tok) {
      router.replace("/login");
      return;
    }
    let cancelled = false;
    apiFetch<{ user: ConsoleUser; tenants: ConsoleTenant[] }>("/auth/me")
      .then((res) => {
        if (cancelled) return;
        setUser(res.user);
        setTenants(res.tenants);
        const saved = getActiveTenantId();
        const found = res.tenants.find((t) => t.id === saved) || res.tenants[0];
        if (found) {
          setActiveTenant(found.id);
          setActiveTenantId(found.id);
        }
        setLoading(false);
      })
      .catch((err) => {
        if (cancelled) return;
        const msg = err instanceof Error ? err.message : "";
        if (msg.includes("401") || msg.toLowerCase().includes("unauthorized") || msg.toLowerCase().includes("invalid") || msg.toLowerCase().includes("expired")) {
          setToken(null);
          router.replace("/login");
        } else {
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [router]);

  const currentTenant = tenants.find((t) => t.id === activeTenant);

  async function handleLogout() {
    try {
      await apiFetch("/auth/logout", { method: "POST" });
    } catch {
      // ignore offline logout
    }
    setToken(null);
    setActiveTenantId(null);
    router.push("/login");
  }

  function handleTenantChange(id: string) {
    setActiveTenant(id);
    setActiveTenantId(id);
    window.location.reload();
  }

  if (loading) {
    return (
      <div className="min-h-screen flex items-center justify-center p-8 text-sm text-[#63625f]">
        Loading Calvik Console...
      </div>
    );
  }

  return (
    <div className="min-h-screen flex flex-col md:flex-row">
      {/* Mobile Header */}
      <div className="md:hidden flex items-center justify-between px-4 py-3 bg-[#28282A] text-[#F4EDDE] border-b border-black/15">
        <Link href="/overview" className="font-semibold tracking-tight flex items-center gap-2">
          <span className="inline-block w-3 h-3 rounded-full border-2 border-[#A54E46]" />
          Calvik Console
        </Link>
        <button
          type="button"
          className="px-3 py-1.5 rounded border border-white/20 text-xs"
          onClick={() => setMenuOpen(!menuOpen)}
        >
          {menuOpen ? "Close" : "Menu"}
        </button>
      </div>

      {/* Sidebar */}
      <aside
        className={`${
          menuOpen ? "block" : "hidden"
        } md:block w-full md:w-64 shrink-0 bg-[#28282A] text-[#F4EDDE] p-4 flex flex-col justify-between border-r border-black/15`}
      >
        <div>
          <div className="hidden md:flex items-center justify-between mb-4 pb-3 border-b border-white/10">
            <Link href="/overview" className="font-semibold text-base tracking-tight flex items-center gap-2">
              <span className="inline-block w-3 h-3 rounded-full border-2 border-[#A54E46]" />
              Calvik Console
            </Link>
            <a
              href={SITE_URL}
              className="text-[11px] text-[#a6a29a] hover:text-[#F4EDDE]"
            >
              Docs
            </a>
          </div>

          <div className="mb-4">
            <label htmlFor="tenant-switcher" className="block text-[11px] uppercase tracking-wider text-[#a6a29a] mb-1">
              Active Project
            </label>
            <select
              id="tenant-switcher"
              value={activeTenant}
              onChange={(e) => handleTenantChange(e.target.value)}
              className="w-full rounded bg-[#343435] text-[#F4EDDE] text-xs px-2.5 py-2 border border-white/15"
            >
              {tenants.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name} ({t.mode})
                </option>
              ))}
            </select>
            {currentTenant && (
              <div className="mt-2 flex items-center justify-between text-[11px] text-[#a6a29a] font-mono">
                <span>Bal: {formatMicros(currentTenant.available_micros)}</span>
                <span className="uppercase text-[#e48e85]">{currentTenant.mode}</span>
              </div>
            )}
          </div>

          <nav className="space-y-4">
            {NAV_GROUPS.map((grp) => (
              <div key={grp.label}>
                <div className="text-[10px] uppercase tracking-wider text-[#a6a29a] px-2 mb-1">
                  {grp.label}
                </div>
                <ul className="space-y-0.5">
                  {grp.items.map((item) => {
                    const active = pathname === item.href;
                    return (
                      <li key={item.href}>
                        <Link
                          href={item.href}
                          onClick={() => setMenuOpen(false)}
                          className={`block px-2.5 py-1.5 rounded text-xs transition-colors ${
                            active
                              ? "bg-[#A54E46] text-[#F4EDDE] font-medium"
                              : "text-[#d6d4cf] hover:bg-white/10"
                          }`}
                        >
                          {item.label}
                        </Link>
                      </li>
                    );
                  })}
                </ul>
              </div>
            ))}
          </nav>
        </div>

        <div className="mt-6 pt-4 border-t border-white/10 text-xs">
          <div className="text-[#d6d4cf] truncate">{user?.full_name}</div>
          <div className="text-[#a6a29a] truncate text-[11px] mb-2">{user?.email}</div>
          <button
            type="button"
            onClick={handleLogout}
            className="w-full text-left px-2.5 py-1.5 rounded border border-white/20 text-[#F4EDDE] hover:bg-white/10 text-xs"
          >
            Log out
          </button>
        </div>
      </aside>

      {/* Main Content */}
      <main className="flex-1 min-w-0 p-5 md:p-8">
        <header className="mb-6 pb-4 border-b border-[rgba(40,40,42,0.14)] flex flex-col sm:flex-row sm:items-center sm:justify-between gap-2">
          <div>
            <h1 className="text-2xl font-medium tracking-tight">{title}</h1>
            {subtitle && <p className="text-sm text-[#63625f] mt-0.5">{subtitle}</p>}
          </div>
          {currentTenant && (
            <div className="text-xs font-mono bg-[#e9e2d4] px-3 py-1.5 rounded border border-black/10">
              tenant_id: {currentTenant.id}
            </div>
          )}
        </header>
        {children}
      </main>
    </div>
  );
}
