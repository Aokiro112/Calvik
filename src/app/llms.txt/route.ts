import { REPO_URL, SITE_URL } from "@/lib/seo";

export const dynamic = "force-static";

export function GET() {
  const installUrl = process.env.NEXT_PUBLIC_SITE_URL
    ? `${SITE_URL}/install`
    : "https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.sh";

  const body = `# Calvik

> Calvik is an open-source (Apache-2.0), self-hostable AI communications and mini-CPaaS orchestration platform built with Rust (Axum), PostgreSQL 16 (FORCE RLS), Redis, NATS JetStream, LiveKit SIP, Python Voice AI Agents, and Next.js 15.

Calvik acts as a developer-owned communications control plane on top of licensed telecom carriers and speech/LLM providers (Bring Your Own Carrier / BYOC).

## Key Links

- Overview: ${SITE_URL}/
- Installation & Run Guide: ${SITE_URL}/docs
- Open-Source Contribution Guide: ${SITE_URL}/contribute
- GitHub Repository: ${REPO_URL}
- Full Technical Reference for AI Engines: ${SITE_URL}/llms-full.txt
- Sitemap: ${SITE_URL}/sitemap.xml

## Core Capabilities

- **Programmable Messaging (\`/v1/messages\`)**: Unified SMS and WhatsApp API with GSM-7/UCS-2 segmentation, STOP/START opt-out handling, strict request-hashed idempotency keys, and PostgreSQL transactional outbox delivery.
- **Programmable Voice & LiveKit SIP (\`/v1/calls\`, \`/v1/conferences\`, \`/v1/sip\`)**: Bidirectional SIP media integration, priority trunk failover, real-time RTP audio capture/recording to S3/MinIO, and call lifecycle reconciliation.
- **Conversation Relay & Voice AI (\`services/ai-agent\`)**: WebSocket voice relay (\`/v1/voice/relay\`) and Python LiveKit Agents runtime with VAD barge-in, cloud providers (Deepgram, OpenAI, ElevenLabs), and local STT/LLM/TTS options.
- **Verify & Lookup (\`/v1/verify\`, \`/v1/lookup\`)**: Multi-channel OTP verification (WhatsApp -> SMS -> Voice fallback) with velocity guards and E.164 phone intelligence.
- **Production Security & Multi-Tenancy**: PostgreSQL \`FORCE ROW LEVEL SECURITY\`, KEK/DEK AES-256-GCM envelope encryption for BYOC credentials, zero-downtime key rotation (\`calvik keys rotate\`), SSRF egress validation, HMAC-SHA256 webhook signatures, and an append-only usage ledger.

## Quick Self-Hosted Install

- Linux / macOS: \`curl -fsSL ${installUrl} | bash\`
- Windows PowerShell: \`irm https://raw.githubusercontent.com/Aokiro112/Calvik/main/install/install.ps1 | iex\`
- Launch Full Stack: \`calvik up --full\` (boots \`calvik-api\` on \`:8080\` and \`calvik-console\` on \`:3002\`)
`;

  return new Response(body, {
    headers: {
      "Content-Type": "text/plain; charset=utf-8",
    },
  });
}
