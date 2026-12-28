-- Batch 40: Saved buyer size profile and dedicated shop RMA return warehouse address
CREATE TABLE IF NOT EXISTS user_size_profiles (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    height_cm SMALLINT,
    weight_kg SMALLINT,
    shirt_size TEXT NOT NULL DEFAULT '',
    shoe_size_eu TEXT NOT NULL DEFAULT '',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE shops
    ADD COLUMN IF NOT EXISTS return_address_line TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS return_contact_phone TEXT NOT NULL DEFAULT '';
