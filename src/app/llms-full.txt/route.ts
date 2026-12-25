import { REPO_URL, SITE_URL } from "@/lib/seo";

export const dynamic = "force-static";

export function GET() {
  const body = `# Calvik: Technical Reference

> Calvik is an open-source (Apache-2.0), self-hostable AI communications and mini-CPaaS platform engineered for AI products, voice bots, and multi-tenant developer workloads.

- Canonical Site: ${SITE_URL}/
- GitHub Repository: ${REPO_URL}
- Docs: ${SITE_URL}/docs
- Contribute: ${SITE_URL}/contribute

## Positioning & Carrier Model

Calvik does **not** operate its own PSTN telecom carrier network. It provides the programmable control plane, provider adapter traits (\`MessagingProvider\`, \`SipTrunkProvider\`, \`LookupProvider\`), transactional outbox, HMAC-signed webhook delivery engine, LiveKit SIP bridge, and billing ledger layered over licensed carriers (Twilio, Telnyx, Meta WhatsApp, or generic SIP trunks).

## Workspace Architecture

- \`crates/calvik-core\`: Cryptography (KEK/DEK AES-256-GCM envelope encryption, JWT, HMAC-SHA256), E.164 and GSM-7/UCS-2 telecom utilities, DNS/private-IP SSRF guards.
- \`crates/calvik-db\`: SQLx PostgreSQL 16 migrations with \`FORCE ROW LEVEL SECURITY\`, transactional \`outbox_events\`, deduplicated \`inbound_webhook_dedup\`, and immutable \`ledger_entries\` + \`tenant_balances\`.
- \`crates/calvik-adapters\`: Pluggable carrier adapters (\`Twilio\`, \`Telnyx\`, \`Meta WhatsApp\`, and local SIP/RTP simulator).
- \`crates/calvik-api\`: Axum REST gateway and \`/v1/voice/relay\` WebSocket server (default \`:8080\`), serving \`/readyz\`, \`/v1/messages\`, \`/v1/calls\`, \`/v1/conferences\`, \`/v1/verify\`, \`/v1/sip\`, \`/v1/webhooks/dlq\`, \`/v1/ledger\`, and credential vault APIs.
- \`crates/calvik-worker\`: Background outbox poller (\`SKIP LOCKED\`), NATS JetStream consumers, fenced claim-lease webhook delivery workers with exponential backoff & circuit breakers, and call reconciler.
- \`crates/calvik-cli\`: Cross-platform \`calvik\` binary (\`init\`, \`up\`, \`down\`, \`status\`, \`logs\`, \`doctor\`, \`webhook listen\`, \`dlq replay\`, \`keys rotate\`, \`update\`, \`uninstall\`).
- \`services/ai-agent\`: Python 3.11+ LiveKit Agents runtime supporting Silero VAD barge-in, cloud STT/LLM/TTS providers, and local inference fallbacks.
- \`apps/console\`: Next.js 15 Developer Console (default \`:3002\`) with API playground, webhook/DLQ inspector, live call & transcript views, and tenant key vault management.

## Default Self-Hosted Ports

| Component | Default Local Address | Purpose |
| --- | --- | --- |
| \`calvik-api\` | \`http://127.0.0.1:8080\` | REST API, Conversation Relay WS, \`/readyz\` |
| \`calvik-console\` | \`http://127.0.0.1:3002\` | Next.js Developer Console & API Playground |
| \`postgres\` | \`127.0.0.1:55432\` | PostgreSQL 16 with FORCE RLS |
| \`redis\` | \`127.0.0.1:56379\` | Sliding-window rate limits, OTP state, active call cache |
| \`nats\` | \`127.0.0.1:54222\` (\`:58222\` HTTP) | NATS JetStream durable queues & DLQ |
| \`minio\` | \`127.0.0.1:59000\` (\`:59001\` UI) | S3-compatible call audio recordings |
| \`livekit\` | \`127.0.0.1:57880\` / \`:57881\` | LiveKit WebRTC & SIP media server |

## Frequently Asked Questions

- **Does Calvik operate its own telecom carrier network?** No. Calvik is a BYOC orchestration layer connecting licensed SMS, WhatsApp, and SIP providers per tenant.
- **How do AI voice agents connect to phone calls?** LiveKit SIP bridges inbound or outbound carrier audio to the Python LiveKit Agents runtime and WebSocket relay, managing STT, LLM turns, TTS, and barge-in interruptions.
- **How does Calvik handle failed webhook deliveries?** Accepted writes record into PostgreSQL \`outbox_events\` and publish to NATS JetStream; failed deliveries retry with exponential backoff, land in a dead-letter queue, and replay via Console or \`calvik dlq replay\`.
- **Can Calvik be self-hosted on a Linux VPS?** Yes. All services package into Docker Compose containers managed by the \`calvik\` CLI.
`;

  return new Response(body, {
    headers: {
      "Content-Type": "text/plain; charset=utf-8",
    },
  });
}
