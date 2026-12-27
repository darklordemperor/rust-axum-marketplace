-- Batch 25: Free Shipping Vouchers, Category Subscriptions, Shop Auto-Reply, and Wallet Withdrawals

CREATE TABLE IF NOT EXISTS shipping_vouchers (
    id UUID PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    max_discount_cents BIGINT NOT NULL DEFAULT 5000 CHECK (max_discount_cents > 0),
    min_order_cents BIGINT NOT NULL DEFAULT 50000 CHECK (min_order_cents >= 0),
    max_claims INT NOT NULL DEFAULT 500 CHECK (max_claims > 0),
    claimed_count INT NOT NULL DEFAULT 0 CHECK (claimed_count >= 0),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO shipping_vouchers (id, code, title, max_discount_cents, min_order_cents, max_claims, expires_at)
SELECT
    '01950000-0000-7000-8000-000000000025'::uuid,
    'FREESHIP50',
    'Free Shipping up to 50 THB (Min 500 THB)',
    5000,
    50000,
    1000,
    NOW() + INTERVAL '90 days'
WHERE NOT EXISTS (SELECT 1 FROM shipping_vouchers);

CREATE TABLE IF NOT EXISTS user_shipping_vouchers (
    voucher_id UUID NOT NULL REFERENCES shipping_vouchers(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    claimed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (voucher_id, user_id)
);

CREATE TABLE IF NOT EXISTS category_subscriptions (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    category_id UUID NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, category_id)
);

ALTER TABLE shops
    ADD COLUMN IF NOT EXISTS auto_reply_message TEXT;

CREATE TABLE IF NOT EXISTS wallet_withdrawals (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    amount_cents BIGINT NOT NULL CHECK (amount_cents >= 10000),
    bank_account TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    admin_note TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    processed_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_wallet_withdrawals_user_status
    ON wallet_withdrawals (user_id, status, created_at DESC);
