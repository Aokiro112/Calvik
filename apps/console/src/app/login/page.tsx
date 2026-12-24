"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { apiFetch, setToken, SITE_URL } from "@/lib/api";

export default function LoginPage() {
  const router = useRouter();
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    setError("");
    setLoading(true);
    try {
      const res = await apiFetch<{ token: string }>("/auth/login", {
        method: "POST",
        body: JSON.stringify({ email, password }),
      });
      setToken(res.token);
      router.push("/overview");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Login failed");
    } finally {
      setLoading(false);
    }
  }

  return (
    <div className="min-h-screen flex items-center justify-center p-6">
      <div className="w-full max-w-md bg-[#faf6ec] border border-black/15 rounded-lg p-7 shadow-sm">
        <div className="flex items-center justify-between mb-6">
          <div className="font-semibold text-lg flex items-center gap-2">
            <span className="inline-block w-3 h-3 rounded-full border-2 border-[#A54E46]" />
            Calvik Console
          </div>
          <a href={SITE_URL} className="text-xs underline text-[#63625f]">
            Back to website
          </a>
        </div>
        <h1 className="text-xl font-medium mb-1">Sign in to your account</h1>
        <p className="text-xs text-[#63625f] mb-5">
          Manage API keys, Voice AI agents, webhooks, and billing ledgers.
        </p>

        {error && (
          <div className="mb-4 p-3 rounded bg-[#A54E46]/10 border border-[#A54E46] text-xs text-[#7c2f28]">
            {error}
          </div>
        )}

        <form onSubmit={handleSubmit} className="space-y-4">
          <div>
            <label htmlFor="login-email" className="block text-xs font-medium mb-1">
              Work email
            </label>
            <input
              id="login-email"
              type="email"
              required
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm"
              placeholder="dev@company.example"
            />
          </div>
          <div>
            <label htmlFor="login-pw" className="block text-xs font-medium mb-1">
              Password
            </label>
            <input
              id="login-pw"
              type="password"
              required
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm"
              placeholder="••••••••"
            />
          </div>
          <button
            type="submit"
            disabled={loading}
            className="w-full rounded bg-[#A54E46] text-[#F4EDDE] py-2.5 text-sm font-medium hover:opacity-90 disabled:opacity-50"
          >
            {loading ? "Signing in..." : "Sign in"}
          </button>
        </form>

        <p className="mt-5 text-xs text-[#63625f] text-center">
          New to Calvik?{" "}
          <Link href="/register" className="text-[#A54E46] underline font-medium">
            Create workspace account
          </Link>
        </p>
      </div>
    </div>
  );
}
