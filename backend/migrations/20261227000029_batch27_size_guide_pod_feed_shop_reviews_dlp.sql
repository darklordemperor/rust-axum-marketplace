-- Batch 27: Size Guides, Proof of Delivery, Shop Feed Posts, Multi-Axis Shop Reviews, and Data Export DLP Logs

CREATE TABLE IF NOT EXISTS product_size_guides (
    product_id UUID PRIMARY KEY REFERENCES products(id) ON DELETE CASCADE,
    unit TEXT NOT NULL DEFAULT 'cm',
    rows_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    notes TEXT NOT NULL DEFAULT '',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS delivery_photo_url TEXT,
    ADD COLUMN IF NOT EXISTS delivered_at TIMESTAMPTZ;

CREATE TABLE IF NOT EXISTS shop_feed_posts (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    image_url TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_shop_feed_posts_shop_time
    ON shop_feed_posts (shop_id, created_at DESC);

CREATE TABLE IF NOT EXISTS shop_reviews (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    buyer_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    shipping_rating SMALLINT NOT NULL CHECK (shipping_rating BETWEEN 1 AND 5),
    service_rating SMALLINT NOT NULL CHECK (service_rating BETWEEN 1 AND 5),
    accuracy_rating SMALLINT NOT NULL CHECK (accuracy_rating BETWEEN 1 AND 5),
    comment TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (shop_id, buyer_id)
);

CREATE TABLE IF NOT EXISTS data_export_logs (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    export_kind TEXT NOT NULL,
    row_count INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_data_export_logs_time
    ON data_export_logs (created_at DESC);
