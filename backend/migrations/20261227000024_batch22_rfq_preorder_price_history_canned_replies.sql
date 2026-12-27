-- Batch 22: B2B RFQ Quotes, Pre-Order Flag, Product Price History, and Seller Canned Replies

CREATE TABLE IF NOT EXISTS rfq_quotes (
    id UUID PRIMARY KEY,
    buyer_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    requested_qty INT NOT NULL CHECK (requested_qty > 0),
    target_unit_price_cents BIGINT NOT NULL CHECK (target_unit_price_cents > 0),
    quoted_unit_price_cents BIGINT,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'quoted', 'rejected')),
    note TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS is_preorder BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS preorder_release_at TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS idx_products_preorder
    ON products (is_preorder, id DESC)
    WHERE is_active = TRUE AND is_preorder = TRUE;

CREATE TABLE IF NOT EXISTS product_price_history (
    id UUID PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    old_price_cents BIGINT NOT NULL,
    new_price_cents BIGINT NOT NULL,
    changed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_product_price_history_prod_time
    ON product_price_history (product_id, changed_at DESC);

CREATE TABLE IF NOT EXISTS seller_canned_replies (
    id UUID PRIMARY KEY,
    seller_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
