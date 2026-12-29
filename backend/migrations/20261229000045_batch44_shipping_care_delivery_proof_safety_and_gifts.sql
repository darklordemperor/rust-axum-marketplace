-- Batch 44: Product shipping care attributes, order delivery proof, cancellation reason codes,
-- product safety advisories, shop pickup point phone, and buyer saved gift recipients.

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS is_fragile BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS requires_cold_chain BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS max_stack_units INT NOT NULL DEFAULT 10,
    ADD COLUMN IF NOT EXISTS handling_notes TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS order_delivery_proofs (
    order_id UUID PRIMARY KEY REFERENCES orders(id) ON DELETE CASCADE,
    photo_url TEXT NOT NULL,
    recipient_name TEXT NOT NULL DEFAULT '',
    delivered_note TEXT NOT NULL DEFAULT '',
    recorded_by UUID REFERENCES users(id) ON DELETE SET NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS cancel_reason_code TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS product_safety_notices (
    product_id UUID PRIMARY KEY REFERENCES products(id) ON DELETE CASCADE,
    severity TEXT NOT NULL DEFAULT 'info',
    headline TEXT NOT NULL,
    details TEXT NOT NULL DEFAULT '',
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE shop_pickup_points
    ADD COLUMN IF NOT EXISTS contact_phone TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS buyer_gift_recipients (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    recipient_name TEXT NOT NULL,
    relationship TEXT NOT NULL DEFAULT '',
    occasion_label TEXT NOT NULL DEFAULT '',
    default_note TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_buyer_gift_recipients_user
    ON buyer_gift_recipients(user_id, created_at DESC);
