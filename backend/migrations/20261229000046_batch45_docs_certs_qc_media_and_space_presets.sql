-- Batch 45: Product documents, certifications, pre-shipment QC media, and buyer room/space presets.

CREATE TABLE IF NOT EXISTS product_documents (
    id UUID PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    doc_type TEXT NOT NULL DEFAULT 'manual',
    title TEXT NOT NULL,
    file_url TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_product_documents_product
    ON product_documents(product_id, created_at DESC);

CREATE TABLE IF NOT EXISTS product_certifications (
    id UUID PRIMARY KEY,
    product_id UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    cert_code TEXT NOT NULL,
    issuer TEXT NOT NULL DEFAULT '',
    certificate_number TEXT NOT NULL DEFAULT '',
    verified_until DATE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_product_certifications_product
    ON product_certifications(product_id);

CREATE TABLE IF NOT EXISTS order_qc_media (
    order_id UUID PRIMARY KEY REFERENCES orders(id) ON DELETE CASCADE,
    media_url TEXT NOT NULL,
    media_kind TEXT NOT NULL DEFAULT 'photo',
    inspector_note TEXT NOT NULL DEFAULT '',
    recorded_by UUID REFERENCES users(id) ON DELETE SET NULL,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS buyer_space_presets (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    width_cm DOUBLE PRECISION NOT NULL DEFAULT 0,
    depth_cm DOUBLE PRECISION NOT NULL DEFAULT 0,
    height_cm DOUBLE PRECISION NOT NULL DEFAULT 0,
    notes TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_buyer_space_presets_user
    ON buyer_space_presets(user_id, created_at DESC);
