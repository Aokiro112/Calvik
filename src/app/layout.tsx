import type { Metadata } from "next";
import Script from "next/script";
import { KitBootstrap } from "@/components/KitBootstrap";
import "./globals.css";

export const metadata: Metadata = {
  title: "Calvik: voice and messaging orchestration for AI products",
  description:
    "Calvik routes outbound SMS, WhatsApp, and LiveKit SIP calls to your AI agents over WebSockets with a PostgreSQL usage ledger.",
  icons: {
    icon: [{ url: "/favicon.svg", type: "image/svg+xml" }],
  },
  openGraph: {
    type: "website",
    title: "Calvik: voice and messaging orchestration for AI products",
    description:
      "Programmable voice, messaging, webhook queues, and tenant usage ledgers on a self-hostable Rust and LiveKit SIP stack.",
    images: ["/share.jpg"],
  },
  twitter: {
    card: "summary_large_image",
  },
  other: {
    "site-kind": "software",
    "page-type": "software",
    "theme-color": "#f4edde",
  },
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html
      lang="en"
      data-type="software"
      data-radius="sharp"
      data-ground="sand"
      data-buttons="tonal"
      data-motion=""
      suppressHydrationWarning
    >
      <head>
        <link rel="preconnect" href="https://fonts.googleapis.com" />
        <link
          rel="preconnect"
          href="https://fonts.gstatic.com"
          crossOrigin="anonymous"
        />
        <link
          href="https://fonts.googleapis.com/css2?family=DM+Mono:wght@400;500&family=Poppins:wght@400;500&display=swap"
          rel="stylesheet"
        />
        <link rel="stylesheet" href="/assets/system.css" />
        <link rel="stylesheet" href="/assets/ui/cards.css" />
        <link rel="stylesheet" href="/assets/motion/motion.css" />
        <link rel="stylesheet" href="/assets/backgrounds/backgrounds.css" />
        <link rel="stylesheet" href="/assets/layout/layout.css" />
        <link rel="stylesheet" href="/assets/icons/icon.css" />
        <link rel="stylesheet" href="/assets/ui/base.css" />
        <link rel="stylesheet" href="/assets/ui/window/fragment.css" />
        <link rel="stylesheet" href="/assets/ui/chat/fragment.css" />
        <link rel="stylesheet" href="/assets/ui/voice/fragment.css" />
        <link rel="stylesheet" href="/assets/ui/pipeline-board/fragment.css" />
        <link rel="stylesheet" href="/assets/ui/notify/fragment.css" />
        <link rel="stylesheet" href="/assets/ui/terminal-run/fragment.css" />
        <link rel="stylesheet" href="/assets/ui/checklist/fragment.css" />
        <link rel="stylesheet" href="/assets/ui/code/fragment.css" />
        <link rel="stylesheet" href="/assets/diagrams/diagram.css" />
        <link
          rel="stylesheet"
          href="/assets/moments/word-highlight/moment.css"
        />
        <link rel="modulepreload" href="/assets/moments/moments.js" />
        <link rel="modulepreload" href="/assets/moments/lib.js" />
        <link
          rel="modulepreload"
          href="/assets/moments/word-highlight/moment.js"
        />
      </head>
      <body suppressHydrationWarning>
        <Script id="kit-early" strategy="beforeInteractive">
          {`document.documentElement.classList.add('m-enter');setTimeout(()=>document.documentElement.classList.add('m-enter-done'),700);document.documentElement.classList.add('mo-js');setTimeout(()=>document.documentElement.classList.add('mo-safe'),2500);`}
        </Script>
        <Script src="/assets/backgrounds/backgrounds.js" strategy="beforeInteractive" />
        {children}
        <KitBootstrap />
      </body>
    </html>
  );
}
