"use client";

export const API_URL =
  process.env.NEXT_PUBLIC_API_URL || "http://127.0.0.1:8080";
export const SITE_URL =
  process.env.NEXT_PUBLIC_SITE_URL || "http://127.0.0.1:3001";

const TOKEN_KEY = "calvik_console_token";
const TENANT_KEY = "calvik_console_tenant_id";

export function getToken(): string | null {
  if (typeof window === "undefined") return null;
  return localStorage.getItem(TOKEN_KEY);
}

export function setToken(token: string | null) {
  if (typeof window === "undefined") return;
  if (token) localStorage.setItem(TOKEN_KEY, token);
  else localStorage.removeItem(TOKEN_KEY);
}

export function getActiveTenantId(): string | null {
  if (typeof window === "undefined") return null;
  return localStorage.getItem(TENANT_KEY);
}

export function setActiveTenantId(id: string | null) {
  if (typeof window === "undefined") return;
  if (id) localStorage.setItem(TENANT_KEY, id);
  else localStorage.removeItem(TENANT_KEY);
}

export async function apiFetch<T = Record<string, unknown>>(
  path: string,
  opts: RequestInit & { apiKey?: string; idempotencyKey?: string } = {}
): Promise<T> {
  const headers = new Headers(opts.headers);
  if (!headers.has("Content-Type") && opts.body) {
    headers.set("Content-Type", "application/json");
  }
  if (opts.apiKey) {
    headers.set("X-Calvik-Key", opts.apiKey);
  } else {
    const tok = getToken();
    if (tok) headers.set("Authorization", `Bearer ${tok}`);
    const tid = getActiveTenantId();
    if (tid) headers.set("X-Tenant-Id", tid);
  }
  if (opts.idempotencyKey) {
    headers.set("Idempotency-Key", opts.idempotencyKey);
  }

  const res = await fetch(`${API_URL}${path}`, {
    ...opts,
    headers,
  });

  const text = await res.text();
  let parsed: unknown = {};
  try {
    parsed = text ? JSON.parse(text) : {};
  } catch {
    parsed = { raw: text };
  }

  if (!res.ok) {
    const errObj = parsed as { error?: { message?: string; code?: string } };
    const msg =
      errObj?.error?.message || `Request failed with HTTP ${res.status}`;
    throw new Error(msg);
  }
  return parsed as T;
}

export async function apiDownload(path: string, filename: string): Promise<void> {
  const headers = new Headers();
  const tok = getToken();
  if (tok) headers.set("Authorization", `Bearer ${tok}`);
  const tid = getActiveTenantId();
  if (tid) headers.set("X-Tenant-Id", tid);

  const res = await fetch(`${API_URL}${path}`, { headers });
  if (!res.ok) {
    throw new Error(`Download failed (HTTP ${res.status})`);
  }
  const blob = await res.blob();
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

export function formatMicros(micros: number): string {
  return `$${(micros / 1_000_000).toFixed(4)}`;
}
