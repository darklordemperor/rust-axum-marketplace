-- Batch 34: User email digest preferences and product SEO metadata
CREATE TABLE IF NOT EXISTS user_digest_prefs (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    weekly_order_summary BOOLEAN NOT NULL DEFAULT TRUE,
    restock_digest BOOLEAN NOT NULL DEFAULT TRUE,
    shop_news_digest BOOLEAN NOT NULL DEFAULT FALSE,
    preferred_hour_utc SMALLINT NOT NULL DEFAULT 2 CHECK (preferred_hour_utc BETWEEN 0 AND 23),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS seo_title TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS seo_description TEXT NOT NULL DEFAULT '';
