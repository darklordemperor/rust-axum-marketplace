-- Batch 33: Order delivery feedback, saved billing method metadata, and shop FAQs
CREATE TABLE IF NOT EXISTS delivery_feedback (
    order_id UUID PRIMARY KEY REFERENCES orders(id) ON DELETE CASCADE,
    buyer_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    rating INT NOT NULL CHECK (rating BETWEEN 1 AND 5),
    comment TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_delivery_feedback_shop
    ON delivery_feedback (shop_id, created_at DESC);

CREATE TABLE IF NOT EXISTS user_billing_methods (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('promptpay', 'card', 'bank_transfer')),
    label TEXT NOT NULL,
    masked_last4 TEXT NOT NULL DEFAULT '',
    is_default BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_user_billing_methods_user
    ON user_billing_methods (user_id, created_at DESC);

CREATE TABLE IF NOT EXISTS shop_faqs (
    id UUID PRIMARY KEY,
    shop_id UUID NOT NULL REFERENCES shops(id) ON DELETE CASCADE,
    question TEXT NOT NULL,
    answer TEXT NOT NULL,
    position INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_shop_faqs_shop
    ON shop_faqs (shop_id, position ASC, created_at ASC);
