-- Batch 12: Wholesale / Tiered Pricing + Shareable Cart Snapshots.

CREATE TABLE IF NOT EXISTS product_price_tiers (
    id UUID PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    min_qty INT NOT NULL CHECK (min_qty >= 2),
    unit_price_cents BIGINT NOT NULL CHECK (unit_price_cents >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (product_id, min_qty)
);
CREATE INDEX IF NOT EXISTS idx_product_price_tiers_product
    ON product_price_tiers (product_id, min_qty DESC);

CREATE TABLE IF NOT EXISTS shared_carts (
    code TEXT PRIMARY KEY,
    creator_id UUID REFERENCES users(id) ON DELETE SET NULL,
    items JSONB NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_shared_carts_expires
    ON shared_carts (expires_at);
