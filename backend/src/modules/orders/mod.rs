use std::{collections::BTreeMap, time::Duration};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header::CONTENT_TYPE},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    auth::AuthUser, error::AppError, infra::outbox::enqueue_event,
    modules::commerce::record_audit_log, state::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/cart", get(get_cart).delete(clear_cart))
        .route("/api/v1/cart/items", put(upsert_cart_items))
        .route("/api/v1/cart/items/{product_id}", delete(remove_cart_item))
        .route("/api/v1/cart/share", post(create_shared_cart))
        .route("/api/v1/cart/shared/{code}", get(get_shared_cart))
        .route("/api/v1/checkouts", post(create_checkout))
        .route("/api/v1/webhooks/payments", post(handle_payment_webhook))
        .route(
            "/api/v1/dev/payments/{id}/simulate",
            post(simulate_payment_intent_dev),
        )
        .route(
            "/api/v1/admin/payments/expire-stale",
            post(expire_stale_payment_intents),
        )
        .route("/api/v1/orders", get(list_my_orders))
        .route("/api/v1/orders/summary-stats", get(get_buyer_summary_stats))
        .route("/api/v1/orders/buy-again", get(list_buy_again_products))
        .route("/api/v1/orders/{id}/invoice", get(get_order_invoice))
        .route("/api/v1/orders/{id}/timeline", get(get_order_timeline))
        .route(
            "/api/v1/orders/{id}/tracking-events",
            get(list_tracking_checkpoints).post(add_tracking_checkpoint),
        )
        .route("/api/v1/orders/{id}/confirm-receipt", post(confirm_order_receipt))
        .route("/api/v1/orders/{id}/delivery-slot", patch(update_order_delivery_slot))
        .route("/api/v1/orders/{id}/gift-message", patch(update_order_gift_message))
        .route("/api/v1/orders/{id}/delivery-feedback", post(submit_delivery_feedback))
        .route("/api/v1/orders/{id}/reorder", post(reorder_to_cart))
        .route("/api/v1/orders/{id}/po-number", patch(update_order_po_number))
        .route("/api/v1/orders/{id}/courier-pref", patch(update_order_courier_pref))
        .route("/api/v1/orders/{id}/handling-flags", patch(update_order_handling_flags))
        .route(
            "/api/v1/orders/{id}/invoice-recipient",
            patch(update_order_invoice_recipient),
        )
        .route(
            "/api/v1/orders/{id}/request-invoice-copy",
            post(request_invoice_copy),
        )
        .route("/api/v1/orders/{id}/cancel", post(cancel_my_order))
        .route("/api/v1/orders/{id}/return", post(request_return))
        .route("/api/v1/returns", get(list_returns))
        .route("/api/v1/seller/orders", get(list_seller_orders))
        .route(
            "/api/v1/seller/orders/{id}/packing-slip",
            get(get_seller_packing_slip),
        )
        .route(
            "/api/v1/seller/orders/{id}/status",
            patch(update_seller_order_status),
        )
        .route("/api/v1/seller/orders/{id}/ship", patch(ship_seller_order))
        .route("/api/v1/seller/orders/{id}/deliver", patch(deliver_seller_order))
        .route("/api/v1/seller/orders/{id}/note", patch(update_seller_order_note))
        .route(
            "/api/v1/seller/orders/{id}/packing-check",
            get(get_packing_check).put(upsert_packing_check),
        )
        .route(
            "/api/v1/seller/orders/{id}/delivery-proof",
            post(record_delivery_proof),
        )
        .route(
            "/api/v1/orders/{id}/delivery-proof",
            get(get_order_delivery_proof),
        )
        .route(
            "/api/v1/seller/orders/{id}/qc-media",
            post(record_order_qc_media),
        )
        .route(
            "/api/v1/orders/{id}/qc-media",
            get(get_order_qc_media),
        )
        .route("/api/v1/seller/returns/{id}", patch(resolve_return_request))
}

mod checkout;
mod fulfillment;
mod cart_and_returns;
mod post_purchase;

pub use checkout::*;
pub use fulfillment::*;
pub use cart_and_returns::*;
pub use post_purchase::*;
