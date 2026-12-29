-- Batch 43: Compatible product accessories, shipping weight/dimensions, and review photo gallery
CREATE TABLE IF NOT EXISTS product_accessories (
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    accessory_product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    note TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (product_id, accessory_product_id),
    CHECK (product_id <> accessory_product_id)
);

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS weight_grams INT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS length_cm DOUBLE PRECISION NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS width_cm DOUBLE PRECISION NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS height_cm DOUBLE PRECISION NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS review_photos (
    id UUID PRIMARY KEY,
    review_id UUID NOT NULL REFERENCES reviews(id) ON DELETE CASCADE,
    image_url TEXT NOT NULL,
    caption TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_review_photos_review
    ON review_photos (review_id, created_at DESC);
