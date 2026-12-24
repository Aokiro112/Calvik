-- Calvik Core Schema (PostgreSQL 16 + SQLx)
-- Enforces UUIDv7 locality, monotonic FSM guards, duplicate-proof ledger, and envelope KEK/DEK vaulting.

CREATE TABLE IF NOT EXISTS users (
    id UUID PRIMARY KEY,
    email TEXT NOT NULL UNIQUE,
    full_name TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'owner',
    mfa_enabled BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS organizations (
    id UUID PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    created_by UUID NOT NULL REFERENCES users(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS org_members (
    org_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role TEXT NOT NULL DEFAULT 'owner',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (org_id, user_id)
);

-- Projects / Subaccounts (the tenant isolation unit)
CREATE TABLE IF NOT EXISTS tenants (
    id UUID PRIMARY KEY,
    org_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    mode TEXT NOT NULL DEFAULT 'sandbox' CHECK (mode IN ('sandbox', 'live')),
    spend_cap_micros BIGINT NOT NULL DEFAULT 50000000,
    active_dek_version INT NOT NULL DEFAULT 1,
    rate_limit_rpm INT NOT NULL DEFAULT 600,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'suspended')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS tenant_balances (
    tenant_id UUID PRIMARY KEY REFERENCES tenants(id) ON DELETE CASCADE,
    available_micros BIGINT NOT NULL DEFAULT 10000000,
    reserved_micros BIGINT NOT NULL DEFAULT 0,
    version BIGINT NOT NULL DEFAULT 1,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (available_micros >= 0),
    CHECK (reserved_micros >= 0)
);

CREATE TABLE IF NOT EXISTS tenant_data_keys (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    dek_version INT NOT NULL,
    kek_id TEXT NOT NULL,
    wrapped_dek BYTEA NOT NULL,
    nonce BYTEA NOT NULL,
    state TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'decrypt_only', 'retired')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    rotated_at TIMESTAMPTZ,
    UNIQUE (tenant_id, dek_version)
);

CREATE TABLE IF NOT EXISTS api_keys (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    key_prefix TEXT NOT NULL,
    key_hash TEXT NOT NULL UNIQUE,
    scopes TEXT[] NOT NULL DEFAULT ARRAY['messages:write','calls:write','verify:write','webhooks:write','ledger:read'],
    expires_at TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_api_keys_tenant ON api_keys(tenant_id);

CREATE TABLE IF NOT EXISTS provider_credentials (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    provider TEXT NOT NULL,
    channel TEXT NOT NULL,
    display_name TEXT NOT NULL,
    dek_version INT NOT NULL,
    encrypted_blob BYTEA NOT NULL,
    nonce BYTEA NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_provider_creds_tenant ON provider_credentials(tenant_id);

CREATE TABLE IF NOT EXISTS sip_trunks (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    pool_name TEXT NOT NULL DEFAULT 'default',
    provider TEXT NOT NULL,
    priority INT NOT NULL DEFAULT 10,
    weight INT NOT NULL DEFAULT 100,
    sip_uri TEXT NOT NULL,
    region TEXT NOT NULL DEFAULT 'us-east',
    max_cps INT NOT NULL DEFAULT 10,
    health_state TEXT NOT NULL DEFAULT 'closed' CHECK (health_state IN ('closed', 'open', 'half_open')),
    consecutive_failures INT NOT NULL DEFAULT 0,
    last_error TEXT,
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_sip_trunks_tenant ON sip_trunks(tenant_id, pool_name, priority);

CREATE TABLE IF NOT EXISTS voice_agents (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    system_prompt TEXT NOT NULL,
    stt_provider TEXT NOT NULL DEFAULT 'sandbox-stt',
    llm_provider TEXT NOT NULL DEFAULT 'sandbox-llm',
    llm_model TEXT NOT NULL DEFAULT 'calvik-echo-v1',
    tts_provider TEXT NOT NULL DEFAULT 'sandbox-tts',
    vad_threshold REAL NOT NULL DEFAULT 0.5,
    barge_in_enabled BOOLEAN NOT NULL DEFAULT true,
    tools_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_voice_agents_tenant ON voice_agents(tenant_id);

CREATE TABLE IF NOT EXISTS phone_numbers (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    e164_number TEXT NOT NULL UNIQUE,
    friendly_name TEXT NOT NULL,
    capabilities TEXT[] NOT NULL DEFAULT ARRAY['sms','voice'],
    sip_trunk_id UUID REFERENCES sip_trunks(id) ON DELETE SET NULL,
    voice_agent_id UUID REFERENCES voice_agents(id) ON DELETE SET NULL,
    webhook_url TEXT,
    monthly_cost_micros BIGINT NOT NULL DEFAULT 1150000,
    is_verified_sandbox BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_phone_numbers_tenant ON phone_numbers(tenant_id);

CREATE TABLE IF NOT EXISTS idempotency_keys (
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    scope TEXT NOT NULL,
    client_key TEXT NOT NULL,
    request_hash TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('in_progress', 'completed')),
    http_status INT,
    response_json JSONB,
    expires_at TIMESTAMPTZ NOT NULL DEFAULT (now() + interval '24 hours'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, scope, client_key)
);

CREATE TABLE IF NOT EXISTS opt_outs (
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    phone_number TEXT NOT NULL,
    channel TEXT NOT NULL DEFAULT 'sms',
    reason TEXT NOT NULL DEFAULT 'STOP',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, phone_number, channel)
);

CREATE TABLE IF NOT EXISTS messages (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    idempotency_key TEXT,
    channel TEXT NOT NULL CHECK (channel IN ('sms', 'whatsapp')),
    direction TEXT NOT NULL CHECK (direction IN ('outbound', 'inbound')),
    from_addr TEXT NOT NULL,
    to_addr TEXT NOT NULL,
    body TEXT NOT NULL,
    encoding TEXT NOT NULL DEFAULT 'GSM-7',
    segments INT NOT NULL DEFAULT 1,
    status TEXT NOT NULL CHECK (status IN ('queued', 'dispatching', 'sent', 'delivered', 'undelivered', 'failed')),
    adapter_used TEXT NOT NULL DEFAULT 'sandbox',
    delivery_mode TEXT NOT NULL DEFAULT 'simulated',
    provider_sid TEXT,
    error_code TEXT,
    error_message TEXT,
    status_callback_url TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_messages_tenant_created ON messages(tenant_id, created_at DESC);

CREATE TABLE IF NOT EXISTS outbox_events (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    subject TEXT NOT NULL,
    payload_json JSONB NOT NULL,
    traceparent TEXT,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'published', 'failed')),
    locked_until TIMESTAMPTZ,
    attempts INT NOT NULL DEFAULT 0,
    published_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_outbox_pending ON outbox_events(status, created_at) WHERE status = 'pending';

CREATE TABLE IF NOT EXISTS inbound_webhook_dedup (
    provider TEXT NOT NULL,
    provider_event_id TEXT NOT NULL,
    tenant_id UUID REFERENCES tenants(id) ON DELETE CASCADE,
    received_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (provider, provider_event_id)
);

CREATE TABLE IF NOT EXISTS calls (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    idempotency_key TEXT,
    direction TEXT NOT NULL CHECK (direction IN ('outbound', 'inbound')),
    from_addr TEXT NOT NULL,
    to_addr TEXT NOT NULL,
    livekit_room TEXT NOT NULL,
    voice_agent_id UUID REFERENCES voice_agents(id) ON DELETE SET NULL,
    active_trunk_id UUID REFERENCES sip_trunks(id) ON DELETE SET NULL,
    sip_call_id TEXT,
    status TEXT NOT NULL CHECK (status IN (
        'initiated', 'dialing', 'ringing', 'early_media', 'in_progress',
        'transferring', 'terminating', 'completed', 'busy', 'no_answer', 'failed', 'canceled'
    )),
    muted BOOLEAN NOT NULL DEFAULT false,
    on_hold BOOLEAN NOT NULL DEFAULT false,
    last_dtmf TEXT,
    max_duration_sec INT NOT NULL DEFAULT 3600,
    last_heartbeat_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    answered_at TIMESTAMPTZ,
    ended_at TIMESTAMPTZ,
    terminal_source TEXT,
    duration_sec INT NOT NULL DEFAULT 0,
    recording_s3_key TEXT,
    summary TEXT,
    adapter_used TEXT NOT NULL DEFAULT 'sandbox',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_calls_tenant_created ON calls(tenant_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_calls_active_heartbeat ON calls(status, last_heartbeat_at);

CREATE TABLE IF NOT EXISTS call_leg_attempts (
    id UUID PRIMARY KEY,
    call_id UUID NOT NULL REFERENCES calls(id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    attempt_no INT NOT NULL,
    trunk_id UUID REFERENCES sip_trunks(id) ON DELETE SET NULL,
    provider TEXT NOT NULL,
    sip_status INT NOT NULL,
    q850_cause TEXT,
    failover_reason TEXT,
    setup_latency_ms INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_call_legs_call ON call_leg_attempts(call_id, attempt_no);

CREATE TABLE IF NOT EXISTS call_transcripts (
    id UUID PRIMARY KEY,
    call_id UUID NOT NULL REFERENCES calls(id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    speaker TEXT NOT NULL CHECK (speaker IN ('caller', 'agent', 'system', 'tool')),
    text TEXT NOT NULL,
    stt_ms INT NOT NULL DEFAULT 0,
    llm_ttft_ms INT NOT NULL DEFAULT 0,
    tts_ms INT NOT NULL DEFAULT 0,
    seq_no INT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_call_transcripts_call ON call_transcripts(call_id, seq_no);

CREATE TABLE IF NOT EXISTS webhook_endpoints (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    url TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    events TEXT[] NOT NULL DEFAULT ARRAY['*'],
    dek_version INT NOT NULL,
    secret_enc BYTEA NOT NULL,
    secret_nonce BYTEA NOT NULL,
    prev_secret_enc BYTEA,
    prev_secret_nonce BYTEA,
    prev_secret_expires_at TIMESTAMPTZ,
    circuit_state TEXT NOT NULL DEFAULT 'closed' CHECK (circuit_state IN ('closed', 'open', 'half_open')),
    consecutive_failures INT NOT NULL DEFAULT 0,
    circuit_opened_until TIMESTAMPTZ,
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_webhook_endpoints_tenant ON webhook_endpoints(tenant_id);

CREATE TABLE IF NOT EXISTS webhook_deliveries (
    id UUID PRIMARY KEY,
    event_id UUID NOT NULL,
    endpoint_id UUID NOT NULL REFERENCES webhook_endpoints(id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    event_type TEXT NOT NULL,
    payload_json JSONB NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'retry_scheduled', 'delivered', 'dead_lettered')),
    attempt INT NOT NULL DEFAULT 0,
    max_attempts INT NOT NULL DEFAULT 6,
    locked_until TIMESTAMPTZ,
    lease_owner TEXT,
    http_status INT,
    response_excerpt TEXT,
    last_error TEXT,
    next_retry_at TIMESTAMPTZ,
    in_dlq BOOLEAN NOT NULL DEFAULT false,
    delivered_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_wh_deliveries_tenant ON webhook_deliveries(tenant_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_wh_deliveries_dlq ON webhook_deliveries(tenant_id, in_dlq) WHERE in_dlq = true;

CREATE TABLE IF NOT EXISTS ledger_entries (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    idempotency_key TEXT NOT NULL,
    reverses_entry_id UUID UNIQUE REFERENCES ledger_entries(id),
    entry_kind TEXT NOT NULL CHECK (entry_kind IN ('charge', 'credit', 'adjustment')),
    resource_type TEXT NOT NULL,
    resource_id TEXT NOT NULL,
    unit_type TEXT NOT NULL,
    units INT NOT NULL DEFAULT 1,
    carrier_cost_micros BIGINT NOT NULL DEFAULT 0,
    fee_micros BIGINT NOT NULL DEFAULT 0,
    amount_signed_micros BIGINT NOT NULL,
    balance_after_micros BIGINT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (tenant_id, idempotency_key)
);
CREATE INDEX IF NOT EXISTS idx_ledger_tenant_created ON ledger_entries(tenant_id, created_at DESC);

CREATE TABLE IF NOT EXISTS ledger_holds (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    resource_type TEXT NOT NULL,
    resource_id TEXT NOT NULL,
    held_micros BIGINT NOT NULL CHECK (held_micros >= 0),
    state TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'settled', 'released')),
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    settled_at TIMESTAMPTZ,
    UNIQUE (tenant_id, resource_type, resource_id)
);

CREATE TABLE IF NOT EXISTS verifications (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    target_addr TEXT NOT NULL,
    channel TEXT NOT NULL CHECK (channel IN ('sms', 'whatsapp', 'voice')),
    code_hash TEXT NOT NULL,
    attempts INT NOT NULL DEFAULT 0,
    max_attempts INT NOT NULL DEFAULT 5,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'expired', 'failed')),
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_verifications_tenant ON verifications(tenant_id, created_at DESC);

CREATE TABLE IF NOT EXISTS lookup_cache (
    e164_number TEXT PRIMARY KEY,
    country_code TEXT NOT NULL,
    carrier_name TEXT NOT NULL,
    line_type TEXT NOT NULL,
    is_valid BOOLEAN NOT NULL DEFAULT true,
    risk_level TEXT NOT NULL DEFAULT 'low',
    checked_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS invoices (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    period_start TIMESTAMPTZ NOT NULL,
    period_end TIMESTAMPTZ NOT NULL,
    total_units INT NOT NULL DEFAULT 0,
    total_carrier_micros BIGINT NOT NULL DEFAULT 0,
    total_fee_micros BIGINT NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'issued' CHECK (status IN ('draft', 'issued', 'paid')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS audit_logs (
    id UUID PRIMARY KEY,
    tenant_id UUID REFERENCES tenants(id) ON DELETE CASCADE,
    actor_type TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    action TEXT NOT NULL,
    target_type TEXT NOT NULL,
    target_id TEXT NOT NULL,
    diff_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    ip_addr TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_audit_logs_tenant_created ON audit_logs(tenant_id, created_at DESC);
