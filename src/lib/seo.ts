import type { Metadata } from "next";

export const SITE_URL = (
  process.env.NEXT_PUBLIC_SITE_URL || "http://127.0.0.1:3000"
).replace(/\/$/, "");

export const REPO_URL = "https://github.com/Aokiro112/Calvik";

export const SITE_NAME = "Calvik";

export const DEFAULT_TITLE =
  "Calvik: Open-Source AI Voice & Messaging Orchestration";

export const DEFAULT_DESCRIPTION =
  "Calvik is an open-source, self-hostable AI communications and mini-CPaaS platform built on Rust, Axum, PostgreSQL FORCE RLS, NATS JetStream, and LiveKit SIP.";

export const SHARE_IMAGE = {
  url: "/share.jpg",
  width: 1200,
  height: 630,
  alt: "Calvik open-source AI voice and messaging orchestration platform",
} as const;

export function buildPageMetadata({
  title,
  description,
  path,
  absoluteTitle = false,
}: {
  title: string;
  description: string;
  path: string;
  absoluteTitle?: boolean;
}): Metadata {
  const fullTitle = absoluteTitle ? title : `${title} | ${SITE_NAME}`;
  return {
    title: absoluteTitle ? { absolute: title } : title,
    description,
    alternates: {
      canonical: path,
      languages: {
        en: path,
        "x-default": path,
      },
    },
    openGraph: {
      type: "website",
      locale: "en_US",
      siteName: SITE_NAME,
      url: path,
      title: fullTitle,
      description,
      images: [SHARE_IMAGE],
    },
    twitter: {
      card: "summary_large_image",
      title: fullTitle,
      description,
      images: [SHARE_IMAGE.url],
    },
  };
}

export const DEFAULT_KEYWORDS = [
  "Calvik",
  "open source CPaaS",
  "self-hosted Twilio alternative",
  "programmable voice API",
  "LiveKit SIP AI voice agent",
  "SMS and WhatsApp orchestration API",
  "Rust Axum CPaaS",
  "BYOC SIP trunking",
  "AI communications API",
  "conversation relay WebSocket",
];

export const FAQ_ITEMS = [
  {
    q: "Does Calvik operate its own telecom carrier network?",
    a: "No. Calvik is a software orchestration layer. You connect licensed SMS, WhatsApp, and SIP trunk providers through isolated per-tenant adapters.",
  },
  {
    q: "How do AI voice agents connect to phone calls?",
    a: "LiveKit SIP bridges inbound or outbound carrier audio to a Python LiveKit Agents runtime over WebSockets, managing speech-to-text, LLM turns, and interruptions.",
  },
  {
    q: "How does Calvik handle failed webhook deliveries?",
    a: "Outbound events write to a PostgreSQL outbox and publish to NATS JetStream. Failed callbacks retry with backoff, move to a dead-letter queue, and replay on demand.",
  },
  {
    q: "Can we self-host the Calvik stack on a Linux VPS?",
    a: "Yes. The Rust Axum gateway, PostgreSQL, Redis, NATS JetStream, LiveKit SIP, and Python workers package into Docker containers for a Linux VPS.",
  },
] as const;

export function buildHomeJsonLd() {
  return {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "Organization",
        "@id": `${SITE_URL}/#organization`,
        name: SITE_NAME,
        url: SITE_URL,
        logo: `${SITE_URL}/favicon.svg`,
        sameAs: [REPO_URL],
      },
      {
        "@type": "WebSite",
        "@id": `${SITE_URL}/#website`,
        url: SITE_URL,
        name: SITE_NAME,
        description: DEFAULT_DESCRIPTION,
        inLanguage: "en",
        publisher: {
          "@id": `${SITE_URL}/#organization`,
        },
      },
      {
        "@type": "SoftwareApplication",
        "@id": `${SITE_URL}/#software`,
        name: SITE_NAME,
        applicationCategory: "DeveloperApplication",
        applicationSubCategory: "Communications Platform (CPaaS)",
        operatingSystem: "Linux, macOS, Windows",
        description: DEFAULT_DESCRIPTION,
        url: SITE_URL,
        downloadUrl: `${SITE_URL}/docs`,
        softwareHelp: `${SITE_URL}/docs`,
        codeRepository: REPO_URL,
        license: "https://www.apache.org/licenses/LICENSE-2.0",
        isAccessibleForFree: true,
        offers: {
          "@type": "Offer",
          price: "0",
          priceCurrency: "USD",
        },
        author: {
          "@id": `${SITE_URL}/#organization`,
        },
        featureList: [
          "Unified SMS, WhatsApp, Voice, Verify OTP, and SIP trunk REST APIs",
          "LiveKit SIP bidirectional AI voice agent bridge over WebSockets",
          "PostgreSQL 16 FORCE ROW LEVEL SECURITY multi-tenant isolation",
          "Append-only double-charge-safe usage ledger and balance holds",
          "Transactional outbox to NATS JetStream with HMAC-SHA256 webhooks and DLQ replay",
          "KEK/DEK AES-256-GCM envelope-encrypted BYOC credential vault",
          "Cross-platform calvik CLI and Docker Compose self-hosting",
        ],
      },
      {
        "@type": "FAQPage",
        "@id": `${SITE_URL}/#faq`,
        mainEntity: FAQ_ITEMS.map((item) => ({
          "@type": "Question",
          name: item.q,
          acceptedAnswer: {
            "@type": "Answer",
            text: item.a,
          },
        })),
      },
    ],
  };
}

export function buildDocsJsonLd() {
  return {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "BreadcrumbList",
        itemListElement: [
          {
            "@type": "ListItem",
            position: 1,
            name: "Home",
            item: SITE_URL,
          },
          {
            "@type": "ListItem",
            position: 2,
            name: "Installation & Run Guide",
            item: `${SITE_URL}/docs`,
          },
        ],
      },
      {
        "@type": "TechArticle",
        headline: "Calvik Installation & Self-Hosting Run Guide",
        description:
          "Install the calvik CLI with one command, generate cryptographic secrets, start PostgreSQL, Redis, NATS, MinIO, and LiveKit, and launch the API and Developer Console.",
        url: `${SITE_URL}/docs`,
        inLanguage: "en",
        author: {
          "@id": `${SITE_URL}/#organization`,
        },
        about: {
          "@id": `${SITE_URL}/#software`,
        },
      },
      {
        "@type": "HowTo",
        name: "Install and run Calvik locally with Docker Compose",
        description:
          "Boot the full self-hosted Calvik AI voice and messaging orchestration stack in three steps.",
        step: [
          {
            "@type": "HowToStep",
            position: 1,
            name: "Install the calvik CLI and initialize secrets",
            text: `Run curl -fsSL ${
              process.env.NEXT_PUBLIC_SITE_URL
                ? `${SITE_URL}/install`
                : "https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.sh"
            } | bash on Linux or macOS (or irm https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.ps1 | iex on Windows) to install calvik and generate ~/.calvik/.env secrets.`,
          },
          {
            "@type": "HowToStep",
            position: 2,
            name: "Boot the full Calvik stack",
            text: "Run calvik up --full to launch calvik-api (:8080), calvik-worker, calvik-ai, calvik-console (:3002), PostgreSQL, Redis, NATS JetStream, MinIO, and LiveKit.",
          },
          {
            "@type": "HowToStep",
            position: 3,
            name: "Verify readiness with calvik doctor",
            text: "Run calvik doctor and calvik status to verify Docker, API /readyz, and NATS JetStream health.",
          },
        ],
      },
    ],
  };
}

export function buildContributeJsonLd() {
  return {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "BreadcrumbList",
        itemListElement: [
          {
            "@type": "ListItem",
            position: 1,
            name: "Home",
            item: SITE_URL,
          },
          {
            "@type": "ListItem",
            position: 2,
            name: "Contribute",
            item: `${SITE_URL}/contribute`,
          },
        ],
      },
      {
        "@type": "SoftwareSourceCode",
        name: "Calvik Source Repository",
        description:
          "Open-source Rust Cargo workspace, Next.js 15 Developer Console, and Python Voice AI runtime for AI communications orchestration.",
        url: `${SITE_URL}/contribute`,
        codeRepository: REPO_URL,
        programmingLanguage: ["Rust", "TypeScript", "Python", "SQL"],
        license: "https://www.apache.org/licenses/LICENSE-2.0",
        targetProduct: {
          "@id": `${SITE_URL}/#software`,
        },
      },
    ],
  };
}
