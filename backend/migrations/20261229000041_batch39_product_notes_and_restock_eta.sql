-- Batch 39: Private buyer product notes and seller restock ETA date
CREATE TABLE IF NOT EXISTS user_product_notes (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    note TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, product_id)
);

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS restock_eta_date DATE;
