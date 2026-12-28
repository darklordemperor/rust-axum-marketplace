-- Batch 35: B2B order PO reference number and shop announcement feed
ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS buyer_po_number TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS shop_announcements (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    is_pinned BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_shop_announcements_shop
    ON shop_announcements (shop_id, is_pinned DESC, created_at DESC);
