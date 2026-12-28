-- Batch 38: Shop bookmarks, per-order invoice recipient override, and shop dispatch SLA
CREATE TABLE IF NOT EXISTS user_shop_bookmarks (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, shop_id)
);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS invoice_recipient_name TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS invoice_tax_id TEXT NOT NULL DEFAULT '';

ALTER TABLE shops
    ADD COLUMN IF NOT EXISTS dispatch_sla_hours INT NOT NULL DEFAULT 24,
    ADD COLUMN IF NOT EXISTS cutoff_hour_local SMALLINT NOT NULL DEFAULT 14 CHECK (cutoff_hour_local BETWEEN 0 AND 23);
