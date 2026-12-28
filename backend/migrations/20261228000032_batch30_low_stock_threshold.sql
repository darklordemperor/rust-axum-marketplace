-- Batch 30: Custom per-SKU low-stock threshold and partial index for inventory reorder alerts
ALTER TABLE products
    ADD COLUMN IF NOT EXISTS min_stock_threshold INT NOT NULL DEFAULT 5;

CREATE INDEX IF NOT EXISTS idx_products_low_stock
    ON products (shop_id, stock)
    WHERE is_active = TRUE;
