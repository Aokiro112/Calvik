"use client";

import { useEffect } from "react";
import { useRouter } from "next/navigation";
import { getToken } from "@/lib/api";

export default function ConsoleIndexPage() {
  const router = useRouter();
  useEffect(() => {
    if (getToken()) router.replace("/overview");
    else router.replace("/login");
  }, [router]);
  return (
    <div className="min-h-screen flex items-center justify-center text-sm text-[#63625f]">
      Redirecting to Calvik Console...
    </div>
  );
}
