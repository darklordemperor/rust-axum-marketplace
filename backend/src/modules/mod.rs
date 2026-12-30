pub mod auth;
pub mod catalog;
pub mod chat;
pub mod commerce;
pub mod coupons;
pub mod guards;
pub mod notifications;
pub mod orders;
pub mod render_lab;
pub mod reviews;
pub mod shops;
pub mod system;

use axum::Router;

use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(system::router())
        .merge(auth::router())
        .merge(shops::router())
        .merge(catalog::router())
        .merge(orders::router())
        .merge(reviews::router())
        .merge(coupons::router())
        .merge(notifications::router())
        .merge(chat::router())
        .merge(commerce::router())
        .merge(render_lab::router())
}
