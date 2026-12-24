"use client";

import { useEffect } from "react";

export function KitBootstrap() {
  useEffect(() => {
    let cancelled = false;

    function loadModule(src: string): Promise<void> {
      return new Promise((resolve) => {
        if (document.querySelector(`script[data-kit-src="${src}"]`)) {
          resolve();
          return;
        }
        const script = document.createElement("script");
        script.type = "module";
        script.src = src;
        script.dataset.kitSrc = src;
        script.onload = () => resolve();
        script.onerror = () => resolve();
        document.body.appendChild(script);
      });
    }

    async function boot() {
      const modules = [
        "/assets/system.js",
        "/assets/motion/motion.js",
        "/assets/layout/layout.js",
        "/assets/diagrams/mount.js",
      ];
      for (const src of modules) {
        if (cancelled) return;
        await loadModule(src);
      }
    }

    boot();
    return () => {
      cancelled = true;
    };
  }, []);

  return null;
}
