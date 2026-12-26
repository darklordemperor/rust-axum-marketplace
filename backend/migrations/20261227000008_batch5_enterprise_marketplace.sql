-- Batch 5: Verified reviews + replies, low-stock alerts, shop followers & storefront,
-- dynamic shipping profiles, 2FA TOTP, and advanced fixed/auto-apply promotions.

ALTER TABLE reviews
    ADD COLUMN IF NOT EXISTS verified_purchase BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS image_url TEXT,
    ADD COLUMN IF NOT EXISTS seller_reply TEXT,
    ADD COLUMN IF NOT EXISTS seller_replied_at TIMESTAMPTZ;

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS low_stock_threshold INTEGER NOT NULL DEFAULT 3 CHECK (low_stock_threshold >= 0);

ALTER TABLE shops
    ADD COLUMN IF NOT EXISTS banner_url TEXT;

CREATE TABLE IF NOT EXISTS shop_followers (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, shop_id)
);
CREATE INDEX IF NOT EXISTS idx_shop_followers_shop ON shop_followers(shop_id);

CREATE TABLE IF NOT EXISTS shipping_profiles (
    shop_id UUID PRIMARY KEY REFERENCES shops(id) ON DELETE CASCADE,
    standard_fee_cents BIGINT NOT NULL DEFAULT 5000 CHECK (standard_fee_cents >= 0),
    express_fee_cents BIGINT NOT NULL DEFAULT 12000 CHECK (express_fee_cents >= 0),
    free_shipping_threshold_cents BIGINT NOT NULL DEFAULT 100000 CHECK (free_shipping_threshold_cents >= 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS shipping_cents BIGINT NOT NULL DEFAULT 0 CHECK (shipping_cents >= 0);

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS totp_secret TEXT,
    ADD COLUMN IF NOT EXISTS totp_enabled BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE coupons
    ADD COLUMN IF NOT EXISTS discount_type TEXT NOT NULL DEFAULT 'percent'
        CHECK (discount_type IN ('percent', 'fixed')),
    ADD COLUMN IF NOT EXISTS fixed_discount_cents BIGINT NOT NULL DEFAULT 0
        CHECK (fixed_discount_cents >= 0),
    ADD COLUMN IF NOT EXISTS auto_apply BOOLEAN NOT NULL DEFAULT FALSE;
