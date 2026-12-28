-- Batch 31: Saved comparisons, order delivery time-slot preference, and shop holiday calendar
CREATE TABLE IF NOT EXISTS saved_comparisons (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    product_ids UUID[] NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_saved_comparisons_user
    ON saved_comparisons (user_id, created_at DESC);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS delivery_slot TEXT NOT NULL DEFAULT 'anytime';

CREATE TABLE IF NOT EXISTS shop_holidays (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    holiday_date DATE NOT NULL,
    label TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (shop_id, holiday_date)
);

CREATE INDEX IF NOT EXISTS idx_shop_holidays_shop_date
    ON shop_holidays (shop_id, holiday_date ASC);
