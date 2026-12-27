-- Batch 23: Digital Warranties, Cart Promo Rules, Shop Operating Hours, Saved Searches, Supplier POs, and PDPA Consents

CREATE TABLE IF NOT EXISTS product_warranties (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    serial_number TEXT NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS cart_promo_rules (
    id UUID PRIMARY KEY,
    title TEXT NOT NULL,
    min_subtotal_cents BIGINT NOT NULL CHECK (min_subtotal_cents > 0),
    discount_cents BIGINT NOT NULL CHECK (discount_cents > 0),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO cart_promo_rules (id, title, min_subtotal_cents, discount_cents, is_active)
SELECT
    '01950000-0000-7000-8000-000000000023'::uuid,
    'Spend 2,000 THB, Save 150 THB',
    200000,
    15000,
    TRUE
WHERE NOT EXISTS (SELECT 1 FROM cart_promo_rules);

CREATE TABLE IF NOT EXISTS shop_operating_hours (
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    day_of_week SMALLINT NOT NULL CHECK (day_of_week BETWEEN 0 AND 6),
    open_time TEXT NOT NULL DEFAULT '09:00',
    close_time TEXT NOT NULL DEFAULT '18:00',
    is_closed BOOLEAN NOT NULL DEFAULT FALSE,
    PRIMARY KEY (shop_id, day_of_week)
);

CREATE TABLE IF NOT EXISTS saved_searches (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    query_text TEXT NOT NULL DEFAULT '',
    min_price_cents BIGINT,
    max_price_cents BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS supplier_pos (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    supplier_name TEXT NOT NULL,
    quantity INT NOT NULL CHECK (quantity > 0),
    unit_cost_cents BIGINT NOT NULL CHECK (unit_cost_cents >= 0),
    status TEXT NOT NULL DEFAULT 'ordered' CHECK (status IN ('ordered', 'received', 'cancelled')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    received_at TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS user_consents (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    consent_type TEXT NOT NULL CHECK (consent_type IN ('privacy_policy', 'marketing_email', 'analytics_cookies')),
    policy_version TEXT NOT NULL DEFAULT 'v1.0',
    granted BOOLEAN NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_user_consents_user_type
    ON user_consents (user_id, consent_type, recorded_at DESC);
