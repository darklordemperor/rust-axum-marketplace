-- Batch 15: Buyer Shopping Collections + Order Buyer/Seller Notes.

CREATE TABLE IF NOT EXISTS buyer_collections (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_buyer_collections_user
    ON buyer_collections (user_id, created_at DESC);

CREATE TABLE IF NOT EXISTS buyer_collection_items (
    collection_id UUID NOT NULL REFERENCES buyer_collections(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    added_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (collection_id, product_id)
);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS buyer_note TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS seller_internal_note TEXT NOT NULL DEFAULT '';
