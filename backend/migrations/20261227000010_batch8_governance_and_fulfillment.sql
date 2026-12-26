-- Batch 8: Admin user suspension and verified shop badge.

ALTER TABLE users
    ADD COLUMN IF NOT EXISTS is_suspended BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE shops
    ADD COLUMN IF NOT EXISTS is_verified BOOLEAN NOT NULL DEFAULT FALSE;

CREATE INDEX IF NOT EXISTS idx_users_is_suspended ON users(is_suspended) WHERE is_suspended = TRUE;
CREATE INDEX IF NOT EXISTS idx_shops_is_verified ON shops(is_verified) WHERE is_verified = TRUE;
