-- Migration 0003: Audit Logs RLS, WhatsApp Read Receipts & Metadata, OTP Fallback Tracking, and Conference Calling

-- 1. Enable & FORCE Row-Level Security on audit_logs
ALTER TABLE audit_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE audit_logs FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation_policy ON audit_logs;
CREATE POLICY tenant_isolation_policy ON audit_logs
    USING (calvik_rls_allows(tenant_id))
    WITH CHECK (calvik_rls_allows(tenant_id));

-- 2. Extend messages for WhatsApp 'read' receipts and template/media metadata
ALTER TABLE messages DROP CONSTRAINT IF EXISTS messages_status_check;
ALTER TABLE messages ADD CONSTRAINT messages_status_check
    CHECK (status IN ('queued', 'dispatching', 'sent', 'delivered', 'read', 'undelivered', 'failed'));

ALTER TABLE messages ADD COLUMN IF NOT EXISTS metadata_json JSONB NOT NULL DEFAULT '{}'::jsonb;

-- 3. Track attempted channels on OTP verifications for WhatsApp -> SMS -> Voice fallback
ALTER TABLE verifications ADD COLUMN IF NOT EXISTS attempted_channels TEXT[] NOT NULL DEFAULT ARRAY[]::TEXT[];

-- 4. Conference Calling Tables
CREATE TABLE IF NOT EXISTS conferences (
    id UUID PRIMARY KEY,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    friendly_name TEXT NOT NULL,
    livekit_room TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'ended')),
    record_audio BOOLEAN NOT NULL DEFAULT false,
    ended_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS idx_conferences_tenant ON conferences(tenant_id, created_at DESC);

CREATE TABLE IF NOT EXISTS conference_participants (
    id UUID PRIMARY KEY,
    conference_id UUID NOT NULL REFERENCES conferences(id) ON DELETE CASCADE,
    tenant_id UUID NOT NULL REFERENCES tenants(id) ON DELETE CASCADE,
    identity TEXT NOT NULL,
    phone_number TEXT,
    call_id UUID REFERENCES calls(id) ON DELETE SET NULL,
    muted BOOLEAN NOT NULL DEFAULT false,
    on_hold BOOLEAN NOT NULL DEFAULT false,
    status TEXT NOT NULL DEFAULT 'joined' CHECK (status IN ('joined', 'left')),
    joined_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    left_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_conf_parts_conf ON conference_participants(conference_id);

GRANT SELECT, INSERT, UPDATE, DELETE ON conferences, conference_participants TO calvik_app;

ALTER TABLE conferences ENABLE ROW LEVEL SECURITY;
ALTER TABLE conferences FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation_policy ON conferences;
CREATE POLICY tenant_isolation_policy ON conferences
    USING (calvik_rls_allows(tenant_id))
    WITH CHECK (calvik_rls_allows(tenant_id));

ALTER TABLE conference_participants ENABLE ROW LEVEL SECURITY;
ALTER TABLE conference_participants FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS tenant_isolation_policy ON conference_participants;
CREATE POLICY tenant_isolation_policy ON conference_participants
    USING (calvik_rls_allows(tenant_id))
    WITH CHECK (calvik_rls_allows(tenant_id));
