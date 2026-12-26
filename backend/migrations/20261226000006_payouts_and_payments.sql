-- Batch 3: Seller payout lifecycle + refund clawback reconciliation,
-- async payment intents + signed webhooks, and outbox trace propagation.

ALTER TABLE settlements
    DROP CONSTRAINT IF EXISTS settlements_order_id_key,
    DROP CONSTRAINT IF EXISTS settlements_gross_cents_check,
    DROP CONSTRAINT IF EXISTS settlements_platform_fee_cents_check,
    DROP CONSTRAINT IF EXISTS settlements_net_payout_cents_check,
    DROP CONSTRAINT IF EXISTS settlements_status_check;

ALTER TABLE settlements
    ADD COLUMN IF NOT EXISTS kind TEXT NOT NULL DEFAULT 'order_payout'
        CHECK (kind IN ('order_payout', 'refund_clawback')),
    ADD COLUMN IF NOT EXISTS approved_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS paid_out_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS payout_reference TEXT;

ALTER TABLE settlements
    ADD CONSTRAINT settlements_status_check
        CHECK (status IN ('pending', 'approved', 'paid', 'paid_out'));

CREATE UNIQUE INDEX IF NOT EXISTS idx_settlements_order_kind
    ON settlements(order_id, kind);

CREATE TABLE IF NOT EXISTS payment_intents (
    id UUID PRIMARY KEY,
    checkout_id UUID NOT NULL UNIQUE REFERENCES checkouts(id) ON DELETE CASCADE,
    buyer_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    provider TEXT NOT NULL DEFAULT 'mock_gateway',
    amount_cents BIGINT NOT NULL CHECK (amount_cents >= 0),
    currency CHAR(3) NOT NULL DEFAULT 'THB',
    status TEXT NOT NULL DEFAULT 'pending_payment'
        CHECK (status IN ('pending_payment', 'succeeded', 'failed', 'expired')),
    client_secret TEXT NOT NULL,
    external_ref TEXT,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_payment_intents_status_expires
    ON payment_intents(status, expires_at);

ALTER TABLE outbox_events
    ADD COLUMN IF NOT EXISTS trace_id TEXT;
