-- Batch 24: Flash Polls, Shop Staff Members, and Click & Collect Pickup Points

CREATE TABLE IF NOT EXISTS flash_polls (
    id UUID PRIMARY KEY,
    question TEXT NOT NULL,
    product_id UUID REFERENCES products(id) ON DELETE CASCADE,
    ends_at TIMESTAMPTZ NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS flash_poll_votes (
    poll_id UUID NOT NULL REFERENCES flash_polls(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (poll_id, user_id)
);

CREATE TABLE IF NOT EXISTS shop_staff_members (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    staff_role TEXT NOT NULL CHECK (staff_role IN ('manager', 'fulfillment', 'support')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (shop_id, user_id)
);

CREATE TABLE IF NOT EXISTS shop_pickup_points (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    branch_name TEXT NOT NULL,
    address TEXT NOT NULL,
    opening_hours TEXT NOT NULL DEFAULT '10:00 - 20:00',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
