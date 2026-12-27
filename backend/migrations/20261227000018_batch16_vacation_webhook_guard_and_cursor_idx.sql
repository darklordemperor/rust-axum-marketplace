-- Batch 16: Shop Vacation Mode & Announcement Banner, Webhook Failure Guard, and Cursor/Velocity Indexes

ALTER TABLE shops
    ADD COLUMN IF NOT EXISTS is_vacation_mode BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS announcement_text TEXT;

ALTER TABLE shop_webhooks
    ADD COLUMN IF NOT EXISTS consecutive_failures INT NOT NULL DEFAULT 0;

-- Keyset (cursor) pagination covering index for active products
CREATE INDEX IF NOT EXISTS idx_products_active_id_desc
    ON products (id DESC)
    WHERE is_active = TRUE;

-- Composite index for Seller Product Velocity & Stockout analytics
CREATE INDEX IF NOT EXISTS idx_order_items_product_order
    ON order_items (product_id, order_id);
