-- Batch 32: Digital warranty claims, order gift message, and product archive lifecycle
CREATE TABLE IF NOT EXISTS warranty_claims (
    id UUID PRIMARY KEY,
    warranty_id UUID NOT NULL REFERENCES product_warranties(id) ON DELETE CASCADE,
    buyer_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    issue_description TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open',
    resolution_note TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_warranty_claims_warranty
    ON warranty_claims (warranty_id, created_at DESC);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS gift_message TEXT;

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS archived_at TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS idx_products_archived
    ON products (shop_id, archived_at DESC)
    WHERE archived_at IS NOT NULL;
