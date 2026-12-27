-- Batch 18: Order Disputes, Featured Products, Notification Preferences, Search Logs, and Runtime Feature Flags

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS is_featured BOOLEAN NOT NULL DEFAULT FALSE;

CREATE INDEX IF NOT EXISTS idx_products_featured
    ON products (is_featured, id DESC)
    WHERE is_active = TRUE AND is_featured = TRUE;

CREATE TABLE IF NOT EXISTS order_disputes (
    id UUID PRIMARY KEY,
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    buyer_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'refund_buyer', 'release_seller')),
    resolution_note TEXT,
    resolved_by UUID REFERENCES users(id) ON DELETE SET NULL,
    resolved_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (order_id)
);

CREATE TABLE IF NOT EXISTS user_notification_prefs (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    order_updates BOOLEAN NOT NULL DEFAULT TRUE,
    price_drops BOOLEAN NOT NULL DEFAULT TRUE,
    back_in_stock BOOLEAN NOT NULL DEFAULT TRUE,
    promotions BOOLEAN NOT NULL DEFAULT TRUE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS search_logs (
    id UUID PRIMARY KEY,
    query TEXT NOT NULL,
    result_count INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_search_logs_created
    ON search_logs (created_at DESC);

CREATE TABLE IF NOT EXISTS feature_flags (
    key TEXT PRIMARY KEY,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    description TEXT NOT NULL DEFAULT '',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO feature_flags (key, enabled, description) VALUES
    ('bundles_enabled', TRUE, 'Enable discounted product combo bundles'),
    ('gift_cards_enabled', TRUE, 'Enable digital gift card creation and redemption'),
    ('flash_sales_enabled', TRUE, 'Enable timed flash sales campaigns'),
    ('disputes_enabled', TRUE, 'Enable buyer order dispute and escrow workflow')
ON CONFLICT (key) DO NOTHING;
