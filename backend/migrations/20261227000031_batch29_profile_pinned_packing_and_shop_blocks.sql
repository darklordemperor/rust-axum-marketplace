-- Batch 29: User Profile Fields, Pinned Reviews, Order Packing Checklist, and Shop Anti-Spam Blocklist

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS avatar_url TEXT,
    ADD COLUMN IF NOT EXISTS bio TEXT;

ALTER TABLE reviews
    ADD COLUMN IF NOT EXISTS is_pinned BOOLEAN NOT NULL DEFAULT FALSE;

CREATE TABLE IF NOT EXISTS order_packing_checks (
    order_id UUID PRIMARY KEY REFERENCES orders(id) ON DELETE CASCADE,
    items_verified BOOLEAN NOT NULL DEFAULT FALSE,
    bubble_wrapped BOOLEAN NOT NULL DEFAULT FALSE,
    label_attached BOOLEAN NOT NULL DEFAULT FALSE,
    checked_by TEXT NOT NULL DEFAULT '',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS shop_blocked_users (
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    reason TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (shop_id, user_id)
);
