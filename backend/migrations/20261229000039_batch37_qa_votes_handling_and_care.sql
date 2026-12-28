-- Batch 37: Q&A upvotes, order courier handling flags, and product care instructions
ALTER TABLE product_questions
    ADD COLUMN IF NOT EXISTS upvotes INT NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS product_question_votes (
    question_id UUID NOT NULL REFERENCES product_questions(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (question_id, user_id)
);

ALTER TABLE orders
    ADD COLUMN IF NOT EXISTS leave_at_door BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS call_before_delivery BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE products
    ADD COLUMN IF NOT EXISTS care_instructions TEXT NOT NULL DEFAULT '';
