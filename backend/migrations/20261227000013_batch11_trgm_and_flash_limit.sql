-- Batch 11: PostgreSQL pg_trgm fuzzy typo-tolerant search + Flash Sale per-user limit.

CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE INDEX IF NOT EXISTS idx_products_title_trgm
    ON products USING gin (title gin_trgm_ops);

ALTER TABLE flash_sales
    ADD COLUMN IF NOT EXISTS max_per_user INT NOT NULL DEFAULT 3;
