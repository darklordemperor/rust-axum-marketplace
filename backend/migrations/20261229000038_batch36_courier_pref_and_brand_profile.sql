-- Batch 36: Order preferred courier and shop brand profile
ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS preferred_courier TEXT NOT NULL DEFAULT 'standard';

CREATE TABLE IF NOT EXISTS shop_brand_profiles (
    shop_id UUID PRIMARY KEY REFERENCES shops(id) ON DELETE CASCADE,
    tagline TEXT NOT NULL DEFAULT '',
    story TEXT NOT NULL DEFAULT '',
    website_url TEXT NOT NULL DEFAULT '',
    line_oa_handle TEXT NOT NULL DEFAULT '',
    instagram_handle TEXT NOT NULL DEFAULT '',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
