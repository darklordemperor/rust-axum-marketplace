-- Batch 28: Gift Registries, Shipment Checkpoints, Shop Policies, Buyer Confirm Receipt, and Password Age

CREATE TABLE IF NOT EXISTS gift_registries (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    occasion TEXT NOT NULL DEFAULT 'general',
    share_code TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS gift_registry_items (
    registry_id UUID NOT NULL REFERENCES gift_registries(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    desired_qty INT NOT NULL DEFAULT 1 CHECK (desired_qty > 0),
    PRIMARY KEY (registry_id, product_id)
);

CREATE TABLE IF NOT EXISTS shipment_checkpoints (
    id UUID PRIMARY KEY,
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    location TEXT NOT NULL,
    status_note TEXT NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_shipment_checkpoints_order_time
    ON shipment_checkpoints (order_id, occurred_at ASC);

ALTER TABLE shops
    ADD COLUMN IF NOT EXISTS return_policy_text TEXT,
    ADD COLUMN IF NOT EXISTS warranty_policy_text TEXT;

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS buyer_confirmed_at TIMESTAMPTZ;

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS password_changed_at TIMESTAMPTZ;
