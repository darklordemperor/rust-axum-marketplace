-- Tasks 1-8: Variant-aware order items, email verification/reset tokens, flash sales,
-- loyalty wallet & ledger, carrier shipments, and seller payout settlements.

ALTER TABLE order_items
    ADD COLUMN IF NOT EXISTS variant_id UUID REFERENCES product_variants(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS variant_label_snapshot TEXT;

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS email_verified BOOLEAN NOT NULL DEFAULT FALSE;

CREATE TABLE IF NOT EXISTS auth_action_tokens (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    purpose TEXT NOT NULL CHECK (purpose IN ('verify_email', 'reset_password')),
    expires_at TIMESTAMPTZ NOT NULL,
    used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_auth_action_tokens_user ON auth_action_tokens(user_id);

CREATE TABLE IF NOT EXISTS flash_sales (
    id UUID PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    sale_price_cents BIGINT NOT NULL CHECK (sale_price_cents >= 0),
    max_qty INTEGER NOT NULL CHECK (max_qty > 0),
    sold_qty INTEGER NOT NULL DEFAULT 0 CHECK (sold_qty >= 0),
    starts_at TIMESTAMPTZ NOT NULL,
    ends_at TIMESTAMPTZ NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_flash_sales_product_active ON flash_sales(product_id, is_active, starts_at, ends_at);

CREATE TABLE IF NOT EXISTS wallet_accounts (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    balance_cents BIGINT NOT NULL DEFAULT 0 CHECK (balance_cents >= 0),
    points INTEGER NOT NULL DEFAULT 0 CHECK (points >= 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS wallet_ledger (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    delta_cents BIGINT NOT NULL DEFAULT 0,
    delta_points INTEGER NOT NULL DEFAULT 0,
    reason TEXT NOT NULL,
    reference_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_wallet_ledger_user ON wallet_ledger(user_id, created_at DESC);

ALTER TABLE checkouts
    ADD COLUMN IF NOT EXISTS wallet_used_cents BIGINT NOT NULL DEFAULT 0 CHECK (wallet_used_cents >= 0);

CREATE TABLE IF NOT EXISTS shipments (
    id UUID PRIMARY KEY,
    order_id UUID NOT NULL UNIQUE REFERENCES orders(id) ON DELETE CASCADE,
    carrier TEXT NOT NULL DEFAULT 'Apirat Express',
    tracking_number TEXT NOT NULL UNIQUE,
    stage TEXT NOT NULL DEFAULT 'packed' CHECK (stage IN ('packed', 'in_transit', 'out_for_delivery', 'delivered')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS settlements (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    order_id UUID NOT NULL UNIQUE REFERENCES orders(id) ON DELETE CASCADE,
    gross_cents BIGINT NOT NULL CHECK (gross_cents >= 0),
    platform_fee_cents BIGINT NOT NULL CHECK (platform_fee_cents >= 0),
    net_payout_cents BIGINT NOT NULL CHECK (net_payout_cents >= 0),
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'paid')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_settlements_shop ON settlements(shop_id, created_at DESC);
