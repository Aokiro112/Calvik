const STACK_LAYERS = [
  { layer: "Core backend", tools: "Rust · Axum · Tokio · SQLx" },
  { layer: "Infrastructure", tools: "PostgreSQL · Redis · NATS JetStream · S3" },
  { layer: "Communication", tools: "LiveKit SIP · External telecom providers" },
  { layer: "Frontend", tools: "Next.js · TypeScript · Tailwind" },
  { layer: "AI runtime", tools: "Python · LiveKit Agents · Speech/LLM APIs" },
  { layer: "Deployment", tools: "Docker · Linux VPS · OpenTelemetry" },
];

const STACK_DIAGRAM = JSON.stringify({
  layout: "hub",
  ground: "none",
  alt: "Calvik connects Rust, PostgreSQL, NATS JetStream, LiveKit SIP, Python, Next.js, Docker, and OpenTelemetry.",
  center: { label: "Calvik", icon: "ui:layers" },
  spokes: [
    { label: "Axum", icon: "rust" },
    { label: "PostgreSQL", icon: "postgres" },
    { label: "NATS", icon: "nats" },
    { label: "LiveKit SIP", icon: "livekit" },
    { label: "Python", icon: "python" },
    { label: "Next.js", icon: "nextjs" },
    { label: "Docker", icon: "docker" },
    { label: "OTel", icon: "opentelemetry" },
  ],
});

export function StackIntegrations() {
  return (
    <section className="section" id="stack" aria-labelledby="stack-h">
      <div className="wrap">
        <div className="grid">
          <div className="span-5 stack-5">
            <h2 id="stack-h">Calvik voice and messaging stack</h2>
            <p className="t-lead">
              Six modular layers package into Docker containers for single-node
              or clustered Linux VPS deployments.
            </p>
            <ul className="rows">
              {STACK_LAYERS.map((row) => (
                <li key={row.layer}>
                  <span className="rows__name">{row.layer}</span>
                  <span className="rows__value">{row.tools}</span>
                </li>
              ))}
            </ul>
          </div>

          <div className="frame frame--split span-6 start-7" data-visual="">
            <div className="dg" data-diagram={STACK_DIAGRAM} data-dg-still="" />
          </div>
        </div>
      </div>
    </section>
  );
}
