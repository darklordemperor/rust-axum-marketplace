-- Batch 9: Outbox scheduled backoff + hot-path composite/partial indexes.

ALTER TABLE outbox_events
    ADD COLUMN IF NOT EXISTS next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT NOW();

CREATE INDEX IF NOT EXISTS idx_outbox_pending_schedule
    ON outbox_events (next_attempt_at ASC, created_at ASC)
    WHERE status = 'pending';

CREATE INDEX IF NOT EXISTS idx_orders_shop_status_created
    ON orders (shop_id, status, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_notifications_user_unread_created
    ON notifications (user_id, created_at DESC)
    WHERE is_read = FALSE;

CREATE INDEX IF NOT EXISTS idx_return_requests_status_created
    ON return_requests (status, created_at DESC);
