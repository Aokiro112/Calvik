-- Migration 0002: Database-enforced Tenant Isolation (RLS) & Immutable Append-Only Billing Triggers

-- 1. Ledger Immutability Trigger: block UPDATE or DELETE on ledger_entries completely
CREATE OR REPLACE FUNCTION calvik_forbid_ledger_mutation()
RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'ledger_entries is append-only; UPDATE and DELETE are forbidden (use compensating adjustment entries)';
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_ledger_no_update_delete ON ledger_entries;
CREATE TRIGGER trg_ledger_no_update_delete
BEFORE UPDATE OR DELETE ON ledger_entries
FOR EACH ROW EXECUTE FUNCTION calvik_forbid_ledger_mutation();

-- 2. Application DB Role for Tenant-Scoped Queries (never bypasses RLS; system migrations run as table owner)
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'calvik_app') THEN
        CREATE ROLE calvik_app NOLOGIN;
    END IF;
END
$$;

GRANT USAGE ON SCHEMA public TO calvik_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO calvik_app;

-- 3. Strict Row-Level Security on every tenant-owned table
-- Policy allows matching app.current_tenant_id, OR empty when system worker explicitly sets app.system_bypass = 'on'
CREATE OR REPLACE FUNCTION calvik_rls_allows(row_tenant_id UUID)
RETURNS BOOLEAN AS $$
DECLARE
    bypass TEXT := current_setting('app.system_bypass', true);
    cur TEXT := current_setting('app.current_tenant_id', true);
BEGIN
    IF bypass = 'on' THEN
        RETURN TRUE;
    END IF;
    IF cur IS NULL OR cur = '' THEN
        RETURN FALSE;
    END IF;
    RETURN row_tenant_id = cur::uuid;
END;
$$ LANGUAGE plpgsql STABLE;

DO $$
DECLARE
    t TEXT;
    tables TEXT[] := ARRAY[
        'tenant_balances',
        'tenant_data_keys',
        'api_keys',
        'provider_credentials',
        'sip_trunks',
        'voice_agents',
        'phone_numbers',
        'idempotency_keys',
        'opt_outs',
        'messages',
        'outbox_events',
        'calls',
        'call_leg_attempts',
        'call_transcripts',
        'webhook_endpoints',
        'webhook_deliveries',
        'ledger_entries',
        'ledger_holds',
        'verifications',
        'invoices'
    ];
BEGIN
    FOREACH t IN ARRAY tables LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY;', t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY;', t);
        EXECUTE format('DROP POLICY IF EXISTS tenant_isolation_policy ON %I;', t);
        EXECUTE format(
            'CREATE POLICY tenant_isolation_policy ON %I USING (calvik_rls_allows(tenant_id)) WITH CHECK (calvik_rls_allows(tenant_id));',
            t
        );
    END LOOP;
END
$$;
