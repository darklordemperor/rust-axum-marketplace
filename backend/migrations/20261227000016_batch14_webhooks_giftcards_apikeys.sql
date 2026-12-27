-- Batch 14: Webhook Delivery Logs, Digital Gift Cards, and B2B Merchant API Keys.

CREATE TABLE IF NOT EXISTS webhook_deliveries (
    id UUID PRIMARY KEY,
    webhook_id UUID NOT NULL REFERENCES shop_webhooks(id) ON DELETE CASCADE,
    event_type TEXT NOT NULL,
    status_code INT,
    latency_ms INT NOT NULL DEFAULT 0,
    error_message TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_webhook_deliveries_webhook
    ON webhook_deliveries (webhook_id, created_at DESC);

CREATE TABLE IF NOT EXISTS gift_cards (
    code TEXT PRIMARY KEY,
    initial_cents BIGINT NOT NULL CHECK (initial_cents > 0),
    remaining_cents BIGINT NOT NULL CHECK (remaining_cents >= 0),
    created_by UUID REFERENCES users(id) ON DELETE SET NULL,
    redeemed_by UUID REFERENCES users(id) ON DELETE SET NULL,
    redeemed_at TIMESTAMPTZ,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS api_keys (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    key_prefix TEXT NOT NULL,
    key_hash TEXT NOT NULL UNIQUE,
    scopes TEXT[] NOT NULL DEFAULT ARRAY['read:orders', 'write:products'],
    last_used_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_api_keys_user
    ON api_keys (user_id) WHERE revoked_at IS NULL;
