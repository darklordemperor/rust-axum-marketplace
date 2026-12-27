-- Batch 17: Product Bundles, Review Helpful Votes & Seller Reply, Recently Viewed Products, and Admin IP Rules

CREATE TABLE IF NOT EXISTS product_bundles (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    discount_percent INT NOT NULL DEFAULT 10 CHECK (discount_percent BETWEEN 1 AND 80),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS bundle_items (
    bundle_id UUID NOT NULL REFERENCES product_bundles(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    quantity INT NOT NULL DEFAULT 1 CHECK (quantity > 0),
    PRIMARY KEY (bundle_id, product_id)
);

CREATE INDEX IF NOT EXISTS idx_product_bundles_shop_active
    ON product_bundles (shop_id, is_active);

ALTER TABLE reviews
    ADD COLUMN IF NOT EXISTS seller_reply TEXT,
    ADD COLUMN IF NOT EXISTS seller_replied_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS helpful_count INT NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS review_votes (
    review_id UUID NOT NULL REFERENCES reviews(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (review_id, user_id)
);

CREATE TABLE IF NOT EXISTS user_recent_views (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    viewed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, product_id)
);

CREATE INDEX IF NOT EXISTS idx_user_recent_views_user_time
    ON user_recent_views (user_id, viewed_at DESC);

CREATE TABLE IF NOT EXISTS ip_rules (
    id UUID PRIMARY KEY,
    ip_address TEXT NOT NULL UNIQUE,
    action TEXT NOT NULL CHECK (action IN ('block', 'allow')),
    reason TEXT NOT NULL DEFAULT '',
    created_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
