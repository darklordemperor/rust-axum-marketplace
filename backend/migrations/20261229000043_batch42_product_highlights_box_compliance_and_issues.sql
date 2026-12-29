-- Batch 42: Product highlights, box contents, brand/origin/warranty compliance, max_qty_per_order, and listing issues
CREATE TABLE IF NOT EXISTS product_highlights (
    id UUID PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    bullet_text TEXT NOT NULL,
    position INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_product_highlights_product
    ON product_highlights (product_id, position ASC);

CREATE TABLE IF NOT EXISTS product_box_contents (
    id UUID PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    item_name TEXT NOT NULL,
    quantity INT NOT NULL DEFAULT 1 CHECK (quantity > 0),
    position INT NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_product_box_contents_product
    ON product_box_contents (product_id, position ASC);

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS brand_name TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS country_of_origin TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS warranty_months INT NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS max_qty_per_order INT;

CREATE INDEX IF NOT EXISTS idx_products_brand_name
    ON products (LOWER(brand_name))
    WHERE is_active = TRUE AND brand_name <> '';

CREATE TABLE IF NOT EXISTS product_listing_issues (
    id UUID PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    reporter_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    issue_kind TEXT NOT NULL CHECK (issue_kind IN ('wrong_image', 'wrong_category', 'missing_specs', 'inaccurate_description', 'other')),
    details TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'resolved')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_product_listing_issues_product
    ON product_listing_issues (product_id, created_at DESC);
