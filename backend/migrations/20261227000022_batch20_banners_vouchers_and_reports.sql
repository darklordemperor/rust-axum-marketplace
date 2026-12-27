-- Batch 20: Storefront Hero Banners, Private Vouchers, and Content Moderation Reports

CREATE TABLE IF NOT EXISTS storefront_banners (
    id UUID PRIMARY KEY,
    title TEXT NOT NULL,
    subtitle TEXT NOT NULL DEFAULT '',
    cta_label TEXT NOT NULL DEFAULT 'Shop Now',
    cta_url TEXT NOT NULL DEFAULT '/',
    position INT NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

INSERT INTO storefront_banners (id, title, subtitle, cta_label, cta_url, position, is_active)
SELECT
    '01950000-0000-7000-8000-000000000001'::uuid,
    'Year-End Craft & Tech Showcase',
    'Up to 20% off verified desk setups, specialty coffee gear, and combo bundles',
    'Explore Deals',
    '/',
    1,
    TRUE
WHERE NOT EXISTS (SELECT 1 FROM storefront_banners);

ALTER TABLE coupons
    ADD COLUMN IF NOT EXISTS assigned_user_id UUID REFERENCES users(id) ON DELETE SET NULL;

CREATE TABLE IF NOT EXISTS content_reports (
    id UUID PRIMARY KEY,
    reporter_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    target_type TEXT NOT NULL CHECK (target_type IN ('product', 'review')),
    target_id UUID NOT NULL,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'dismissed', 'action_taken')),
    resolution_note TEXT,
    resolved_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    resolved_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_content_reports_status
    ON content_reports (status, created_at DESC);
