-- Batch 13: Referral Program, Price-Drop Watchlist Alerts, and Merchant Outbound Webhooks.

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS referral_code TEXT;

UPDATE users
SET referral_code = UPPER(RIGHT(REPLACE(id::text, '-', ''), 10))
WHERE referral_code IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS idx_users_referral_code
    ON users (referral_code) WHERE referral_code IS NOT NULL;

CREATE TABLE IF NOT EXISTS referral_redemptions (
    id UUID PRIMARY KEY,
    referrer_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    referee_id UUID NOT NULL UNIQUE REFERENCES users(id) ON DELETE CASCADE,
    reward_cents BIGINT NOT NULL DEFAULT 10000,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (referrer_id <> referee_id)
);

CREATE TABLE IF NOT EXISTS price_alerts (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    target_price_cents BIGINT NOT NULL CHECK (target_price_cents > 0),
    notified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, product_id)
);
CREATE INDEX IF NOT EXISTS idx_price_alerts_product_pending
    ON price_alerts (product_id, target_price_cents) WHERE notified_at IS NULL;

CREATE TABLE IF NOT EXISTS shop_webhooks (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    target_url TEXT NOT NULL,
    signing_secret TEXT NOT NULL,
    events TEXT[] NOT NULL DEFAULT ARRAY['order.created', 'order.shipped'],
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_shop_webhooks_shop
    ON shop_webhooks (shop_id) WHERE is_active = TRUE;
