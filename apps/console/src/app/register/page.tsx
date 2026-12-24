"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { apiFetch, setActiveTenantId, setToken } from "@/lib/api";

export default function RegisterPage() {
  const router = useRouter();
  const [fullName, setFullName] = useState("");
  const [orgName, setOrgName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    setError("");
    setLoading(true);
    try {
      const res = await apiFetch<{
        token: string;
        default_tenant: { id: string };
      }>("/auth/register", {
        method: "POST",
        body: JSON.stringify({
          full_name: fullName,
          organization_name: orgName || `${fullName} Org`,
          email,
          password,
        }),
      });
      setToken(res.token);
      if (res.default_tenant?.id) setActiveTenantId(res.default_tenant.id);
      router.push("/overview");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Registration failed");
    } finally {
      setLoading(false);
    }
  }

  return (
    <div className="min-h-screen flex items-center justify-center p-6">
      <div className="w-full max-w-md bg-[#faf6ec] border border-black/15 rounded-lg p-7 shadow-sm">
        <div className="font-semibold text-lg flex items-center gap-2 mb-6">
          <span className="inline-block w-3 h-3 rounded-full border-2 border-[#A54E46]" />
          Calvik Console
        </div>
        <h1 className="text-xl font-medium mb-1">Create Calvik workspace</h1>
        <p className="text-xs text-[#63625f] mb-5">
          Provisions an isolated tenant, DEK v1 encryption key, sandbox DID, and $10 evaluation balance.
        </p>

        {error && (
          <div className="mb-4 p-3 rounded bg-[#A54E46]/10 border border-[#A54E46] text-xs text-[#7c2f28]">
            {error}
          </div>
        )}

        <form onSubmit={handleSubmit} className="space-y-4">
          <div>
            <label htmlFor="reg-name" className="block text-xs font-medium mb-1">
              Full name
            </label>
            <input
              id="reg-name"
              type="text"
              required
              value={fullName}
              onChange={(e) => setFullName(e.target.value)}
              className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm"
              placeholder="Aarav Mehta"
            />
          </div>
          <div>
            <label htmlFor="reg-org" className="block text-xs font-medium mb-1">
              Organization name
            </label>
            <input
              id="reg-org"
              type="text"
              value={orgName}
              onChange={(e) => setOrgName(e.target.value)}
              className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm"
              placeholder="Acme Voice Labs"
            />
          </div>
          <div>
            <label htmlFor="reg-email" className="block text-xs font-medium mb-1">
              Work email
            </label>
            <input
              id="reg-email"
              type="email"
              required
              value={email}
              onChange={(e) => setEmail(e.target.value)}
              className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm"
              placeholder="aarav@acme.example"
            />
          </div>
          <div>
            <label htmlFor="reg-pw" className="block text-xs font-medium mb-1">
              Password (minimum 8 characters)
            </label>
            <input
              id="reg-pw"
              type="password"
              required
              minLength={8}
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              className="w-full rounded border border-black/20 bg-white px-3 py-2 text-sm"
              placeholder="Minimum 8 chars"
            />
          </div>
          <button
            type="submit"
            disabled={loading}
            className="w-full rounded bg-[#A54E46] text-[#F4EDDE] py-2.5 text-sm font-medium hover:opacity-90 disabled:opacity-50"
          >
            {loading ? "Provisioning workspace..." : "Create workspace"}
          </button>
        </form>

        <p className="mt-5 text-xs text-[#63625f] text-center">
          Already registered?{" "}
          <Link href="/login" className="text-[#A54E46] underline font-medium">
            Sign in
          </Link>
        </p>
      </div>
    </div>
  );
}
