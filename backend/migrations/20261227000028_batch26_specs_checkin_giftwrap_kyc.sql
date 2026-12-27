-- Batch 26: Structured Product Specifications, Daily Check-In Streaks, Gift Wrap, and Seller KYC

CREATE TABLE IF NOT EXISTS product_specs (
    id UUID PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    spec_key TEXT NOT NULL,
    spec_value TEXT NOT NULL,
    position INT NOT NULL DEFAULT 0,
    UNIQUE (product_id, spec_key)
);

CREATE INDEX IF NOT EXISTS idx_product_specs_product
    ON product_specs (product_id, position ASC);

CREATE TABLE IF NOT EXISTS daily_checkins (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    checkin_date DATE NOT NULL,
    streak_days INT NOT NULL DEFAULT 1,
    points_awarded INT NOT NULL DEFAULT 10,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, checkin_date)
);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS gift_wrap BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS gift_wrap_fee_cents BIGINT NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS shop_kyc_submissions (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    registration_number TEXT NOT NULL,
    document_url TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    reviewer_note TEXT,
    reviewed_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    reviewed_at TIMESTAMPTZ
);
