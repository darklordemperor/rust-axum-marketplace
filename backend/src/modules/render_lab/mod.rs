use std::time::{Duration, Instant};

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use futures_util::stream;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    error::AppError,
    state::{AppState, RenderLabConfig},
};

const VALID_MODES: [&str; 6] = [
    "isr",
    "ssr",
    "streaming_ssr",
    "html_fragment",
    "islands",
    "csr",
];

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/render-lab/config",
            get(get_render_lab_config).put(update_render_lab_config),
        )
        .route("/api/v1/render-lab/revalidate", post(revalidate_isr_cache))
        .route("/render/isr/categories", get(render_isr_categories))
        .route("/render/ssr/products/{slug}", get(render_ssr_product))
        .route("/render/ssr/shops/{slug}", get(render_ssr_shop))
        .route("/render/stream/products/{slug}", get(render_stream_product))
        .route("/render/fragments/products", get(render_fragment_products))
        .route("/render/islands/flash-sales", get(render_islands_flash_sales))
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn format_thb(cents: i64) -> String {
    let whole = cents / 100;
    format!("{whole} THB")
}

fn is_valid_mode(m: &str) -> bool {
    VALID_MODES.contains(&m)
}

#[derive(Debug, Serialize)]
pub struct RenderLabConfigResponse {
    pub config: RenderLabConfig,
    pub supported_modes: Vec<&'static str>,
    pub isr_cached_entries: usize,
}

pub async fn get_render_lab_config(
    State(state): State<AppState>,
) -> Json<RenderLabConfigResponse> {
    let cfg = state
        .metrics
        .render_lab_config
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let isr_cached_entries = state
        .metrics
        .isr_html_cache
        .read()
        .map(|g| g.len())
        .unwrap_or(0);
    Json(RenderLabConfigResponse {
        config: cfg,
        supported_modes: VALID_MODES.to_vec(),
        isr_cached_entries,
    })
}

pub async fn update_render_lab_config(
    State(state): State<AppState>,
    Json(mut payload): Json<RenderLabConfig>,
) -> Result<Json<RenderLabConfigResponse>, AppError> {
    for (field, val) in [
        ("categories", payload.categories.as_str()),
        ("product_detail", payload.product_detail.as_str()),
        ("shop_storefront", payload.shop_storefront.as_str()),
        ("catalog_search", payload.catalog_search.as_str()),
        ("flash_sales", payload.flash_sales.as_str()),
        ("orders_console", payload.orders_console.as_str()),
    ] {
        if !is_valid_mode(val) {
            return Err(AppError::BadRequest(format!(
                "invalid render mode '{val}' for {field}; allowed: {}",
                VALID_MODES.join(", ")
            )));
        }
    }
    payload.isr_ttl_secs = payload.isr_ttl_secs.clamp(5, 3600);
    payload.stream_chunk_delay_ms = payload.stream_chunk_delay_ms.min(500);

    if let Ok(mut guard) = state.metrics.render_lab_config.write() {
        *guard = payload.clone();
    }
    let isr_cached_entries = state
        .metrics
        .isr_html_cache
        .read()
        .map(|g| g.len())
        .unwrap_or(0);

    Ok(Json(RenderLabConfigResponse {
        config: payload,
        supported_modes: VALID_MODES.to_vec(),
        isr_cached_entries,
    }))
}

#[derive(Debug, Serialize)]
pub struct RevalidateResponse {
    pub cleared_entries: usize,
}

pub async fn revalidate_isr_cache(State(state): State<AppState>) -> Json<RevalidateResponse> {
    let cleared_entries = state
        .metrics
        .isr_html_cache
        .write()
        .map(|mut map| {
            let n = map.len();
            map.clear();
            n
        })
        .unwrap_or(0);
    Json(RevalidateResponse { cleared_entries })
}

fn html_shell(title: &str, description: &str, mode_badge: &str, extra_head: &str, body: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>{title}</title>
<meta name="description" content="{description}" />
{extra_head}
<style>
  body{{margin:0;font-family:system-ui,-apple-system,sans-serif;background:#020617;color:#e2e8f0;padding:24px;line-height:1.5}}
  .wrap{{max-width:860px;margin:0 auto}}
  .badge{{display:inline-block;padding:2px 10px;border-radius:999px;font-size:12px;font-weight:700;background:#064e3b;color:#6ee7b7;letter-spacing:.04em;text-transform:uppercase}}
  .card{{background:#0f172a;border:1px solid #1e293b;border-radius:14px;padding:18px;margin-top:14px}}
  .grid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(220px,1fr));gap:12px;margin-top:12px}}
  .muted{{color:#94a3b8;font-size:13px}}
  .price{{color:#34d399;font-family:ui-monospace,monospace;font-weight:700;font-size:18px}}
  a{{color:#38bdf8;text-decoration:none}}
  ul{{padding-left:18px}}
</style>
</head>
<body>
<div class="wrap">
  <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap">
    <span class="badge">{mode_badge}</span>
    <span class="muted">Rust Axum Render Sandbox</span>
  </div>
  {body}
</div>
</body>
</html>"#
    )
}

/// 1. ISR (Incremental Static Regeneration) — Cached HTML with ETag + Cache-Control + Revalidate
pub async fn render_isr_categories(
    State(state): State<AppState>,
    req_headers: HeaderMap,
) -> Result<Response, AppError> {
    let ttl_secs = state
        .metrics
        .render_lab_config
        .read()
        .map(|c| c.isr_ttl_secs)
        .unwrap_or(60);

    let cache_key = "isr:categories";
    let cached = state.metrics.isr_html_cache.read().ok().and_then(|map| {
        map.get(cache_key).and_then(|(html, etag, ts)| {
            if ts.elapsed() < Duration::from_secs(ttl_secs) {
                Some((html.clone(), etag.clone()))
            } else {
                None
            }
        })
    });

    let (html, etag, cache_status) = if let Some((h, e)) = cached {
        (h, e, "HIT")
    } else {
        let pool = state
            .read_db()
            .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;
        let rows: Vec<(String, String, i64)> = sqlx::query_as(
            r#"
            SELECT c.name, c.slug, COUNT(p.id)::BIGINT AS product_count
            FROM categories c
            LEFT JOIN products p ON p.category_id = c.id AND p.is_active = TRUE
            GROUP BY c.id, c.name, c.slug
            ORDER BY product_count DESC, c.name ASC
            "#,
        )
        .fetch_all(&pool)
        .await?;

        let mut cards = String::new();
        for (name, slug, count) in &rows {
            cards.push_str(&format!(
                r#"<div class="card"><strong>{}</strong><div class="muted">/{} · {} active products</div></div>"#,
                escape_html(name),
                escape_html(slug),
                count
            ));
        }
        let generated_at = chrono::Utc::now().to_rfc3339();
        let body = format!(
            r#"<h1>Category Directory (ISR)</h1>
            <p class="muted">Pre-rendered on server &amp; cached for {ttl_secs}s · Generated at {generated_at}</p>
            <div class="grid">{cards}</div>"#
        );
        let rendered = html_shell(
            "Categories | Rust Marketplace (ISR)",
            "Incremental Static Regeneration category directory",
            "ISR · Static + Revalidate",
            "",
            &body,
        );
        let mut hasher = Sha256::new();
        hasher.update(rendered.as_bytes());
        let etag = format!("\"isr-{:x}\"", hasher.finalize());

        if let Ok(mut map) = state.metrics.isr_html_cache.write() {
            map.insert(cache_key.to_string(), (rendered.clone(), etag.clone(), Instant::now()));
        }
        (rendered, etag, "MISS")
    };

    if let Some(inm) = req_headers.get(header::IF_NONE_MATCH)
        && inm.to_str().ok() == Some(etag.as_str())
    {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [
                (header::ETAG, HeaderValue::from_str(&etag).unwrap_or_else(|_| HeaderValue::from_static(""))),
                (header::HeaderName::from_static("x-render-mode"), HeaderValue::from_static("isr")),
                (header::HeaderName::from_static("x-cache"), HeaderValue::from_static(cache_status)),
            ],
        )
            .into_response());
    }

    let cc = format!("public, max-age={ttl_secs}, stale-while-revalidate=300");
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
            (header::ETAG, HeaderValue::from_str(&etag).unwrap_or_else(|_| HeaderValue::from_static(""))),
            (header::CACHE_CONTROL, HeaderValue::from_str(&cc).unwrap_or_else(|_| HeaderValue::from_static("public, max-age=60"))),
            (header::HeaderName::from_static("x-render-mode"), HeaderValue::from_static("isr")),
            (header::HeaderName::from_static("x-cache"), HeaderValue::from_static(cache_status)),
        ],
        html,
    )
        .into_response())
}

#[derive(sqlx::FromRow)]
struct SsrProductRow {
    id: Uuid,
    title: String,
    description: String,
    image_url: Option<String>,
    price_cents: i64,
    stock: i32,
    shop_name: String,
    seo_title: String,
    seo_description: String,
    care_instructions: String,
}

/// 2. SSR (Server-Side Rendering) — Full SEO Product Page with OpenGraph & JSON-LD
pub async fn render_ssr_product(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Response, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let row = sqlx::query_as::<_, SsrProductRow>(
        r#"
        SELECT p.id, p.title, p.description, p.image_url, p.price_cents, p.stock,
               s.name AS shop_name, p.seo_title, p.seo_description, p.care_instructions
        FROM products p
        JOIN shops s ON s.id = p.shop_id
        WHERE p.slug = $1 OR p.id::text = $1
        LIMIT 1
        "#,
    )
    .bind(slug.trim())
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    let SsrProductRow {
        id,
        title,
        description: desc,
        image_url: img,
        price_cents,
        stock,
        shop_name,
        seo_title,
        seo_description: seo_desc,
        care_instructions: care,
    } = row;

    let meta_title = if seo_title.trim().is_empty() {
        format!("{title} | {shop_name}")
    } else {
        seo_title
    };
    let meta_desc = if seo_desc.trim().is_empty() {
        desc.clone()
    } else {
        seo_desc
    };
    let og_image = img.as_deref().unwrap_or("");
    let json_ld = serde_json::json!({
        "@context": "https://schema.org",
        "@type": "Product",
        "name": title,
        "description": meta_desc,
        "image": og_image,
        "offers": {
            "@type": "Offer",
            "priceCurrency": "THB",
            "price": (price_cents as f64) / 100.0,
            "availability": if stock > 0 { "https://schema.org/InStock" } else { "https://schema.org/OutOfStock" }
        }
    });
    let extra_head = format!(
        r#"<meta property="og:title" content="{}" />
<meta property="og:description" content="{}" />
<meta property="og:image" content="{}" />
<script type="application/ld+json">{}</script>"#,
        escape_html(&meta_title),
        escape_html(&meta_desc),
        escape_html(og_image),
        json_ld
    );

    let img_html = img
        .as_deref()
        .map(|u| {
            format!(
                r#"<img src="{}" alt="{}" style="width:100%;max-height:260px;object-fit:cover;border-radius:12px;margin-top:12px" />"#,
                escape_html(u),
                escape_html(&title)
            )
        })
        .unwrap_or_default();

    let care_html = if care.trim().is_empty() {
        String::new()
    } else {
        format!(
            r#"<div class="card"><strong>Care &amp; Usage Guide</strong><p class="muted">{}</p></div>"#,
            escape_html(&care)
        )
    };

    let body = format!(
        r#"<h1>{}</h1>
        <p class="muted">Sold by <strong>{}</strong> · Product ID: <code>{}</code></p>
        {img_html}
        <div class="card">
          <div class="price">{}</div>
          <p class="muted">Live stock: {} units · Rendered on server per request (0 KB JS required for first paint)</p>
          <p>{}</p>
        </div>
        {care_html}"#,
        escape_html(&title),
        escape_html(&shop_name),
        id,
        format_thb(price_cents),
        stock,
        escape_html(&desc)
    );

    let html = html_shell(
        &escape_html(&meta_title),
        &escape_html(&meta_desc),
        "SSR · Server-Side Rendered (SEO + JSON-LD)",
        &extra_head,
        &body,
    );

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
            (header::HeaderName::from_static("x-render-mode"), HeaderValue::from_static("ssr")),
        ],
        html,
    )
        .into_response())
}

/// 2b. SSR Shop Storefront
pub async fn render_ssr_shop(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Response, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let shop: Option<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT id, name, description, COALESCE(is_vacation_mode, FALSE) FROM shops WHERE slug = $1 OR id::text = $1 LIMIT 1",
    )
    .bind(slug.trim())
    .fetch_optional(&pool)
    .await?;
    let (shop_id, name, desc, vacation) =
        shop.ok_or_else(|| AppError::NotFound("shop not found".to_string()))?;

    let products: Vec<(String, String, i64, i32)> = sqlx::query_as(
        "SELECT title, slug, price_cents, stock FROM products WHERE shop_id = $1 AND is_active = TRUE ORDER BY created_at DESC LIMIT 8",
    )
    .bind(shop_id)
    .fetch_all(&pool)
    .await?;

    let mut items_html = String::new();
    for (title, pslug, price_cents, stock) in products {
        items_html.push_str(&format!(
            r#"<div class="card"><strong><a href="/render/ssr/products/{}">{}</a></strong><div class="price">{}</div><div class="muted">Stock: {}</div></div>"#,
            escape_html(&pslug),
            escape_html(&title),
            format_thb(price_cents),
            stock
        ));
    }

    let vac_banner = if vacation {
        r#"<div class="card" style="border-color:#f59e0b;color:#fcd34d">Shop is currently in Vacation Mode.</div>"#
    } else {
        ""
    };
    let body = format!(
        r#"<h1>{}</h1>
        <p class="muted">{}</p>
        {vac_banner}
        <div class="grid">{items_html}</div>"#,
        escape_html(&name),
        escape_html(&desc)
    );
    let html = html_shell(
        &format!("{} | Storefront (SSR)", escape_html(&name)),
        &escape_html(&desc),
        "SSR · Shop Storefront",
        "",
        &body,
    );

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
            (header::HeaderName::from_static("x-render-mode"), HeaderValue::from_static("ssr")),
        ],
        html,
    )
        .into_response())
}

#[derive(Debug, Deserialize)]
pub struct StreamQuery {
    pub delay_ms: Option<u64>,
}

/// 3. Streaming SSR (Chunked HTML Stream) — Flushes Hero immediately, then streams Reviews & Related
pub async fn render_stream_product(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    Query(q): Query<StreamQuery>,
) -> Result<Response, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let delay_ms = q
        .delay_ms
        .unwrap_or_else(|| {
            state
                .metrics
                .render_lab_config
                .read()
                .map(|c| c.stream_chunk_delay_ms)
                .unwrap_or(120)
        })
        .min(500);

    let prod: Option<(Uuid, String, String, i64, i32)> = sqlx::query_as(
        "SELECT id, title, description, price_cents, stock FROM products WHERE slug = $1 OR id::text = $1 LIMIT 1",
    )
    .bind(slug.trim())
    .fetch_optional(&pool)
    .await?;
    let (product_id, title, desc, price_cents, stock) =
        prod.ok_or_else(|| AppError::NotFound("product not found".to_string()))?;

    let chunk1 = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8" /><title>{} (Streaming SSR)</title>
<style>body{{margin:0;font-family:system-ui,sans-serif;background:#020617;color:#e2e8f0;padding:24px}}.wrap{{max-width:860px;margin:0 auto}}.card{{background:#0f172a;border:1px solid #1e293b;border-radius:14px;padding:16px;margin-top:12px}}.badge{{display:inline-block;padding:2px 10px;border-radius:999px;font-size:12px;font-weight:700;background:#1e3a8a;color:#93c5fd}}.muted{{color:#94a3b8;font-size:13px}}.price{{color:#34d399;font-family:monospace;font-weight:700;font-size:18px}}</style>
</head><body><div class="wrap">
<span class="badge">STREAMING SSR · CHUNK 1 (INSTANT SHELL)</span>
<h1>{}</h1>
<div class="card"><div class="price">{}</div><p class="muted">Stock: {} · Chunk delay: {}ms</p><p>{}</p></div>"#,
        escape_html(&title),
        escape_html(&title),
        format_thb(price_cents),
        stock,
        delay_ms,
        escape_html(&desc)
    );

    let body_stream = stream::unfold(
        (0u8, pool, product_id, delay_ms, Some(chunk1)),
        |(step, pool, product_id, delay_ms, first_chunk)| async move {
            match step {
                0 => Some((
                    Ok::<String, std::io::Error>(first_chunk.unwrap_or_default()),
                    (1, pool, product_id, delay_ms, None),
                )),
                1 => {
                    if delay_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    }
                    let reviews: Vec<(i32, String)> = sqlx::query_as(
                        "SELECT rating, comment FROM reviews WHERE product_id = $1 ORDER BY created_at DESC LIMIT 5",
                    )
                    .bind(product_id)
                    .fetch_all(&pool)
                    .await
                    .unwrap_or_default();

                    let mut list = String::new();
                    if reviews.is_empty() {
                        list.push_str("<p class=\"muted\">No verified reviews yet.</p>");
                    } else {
                        for (r, c) in reviews {
                            list.push_str(&format!(
                                "<p><strong>{r}/5★</strong> — {}</p>",
                                escape_html(&c)
                            ));
                        }
                    }
                    let chunk2 = format!(
                        r#"<div class="card"><span class="badge">CHUNK 2 · STREAMED REVIEWS</span>{list}</div>"#
                    );
                    Some((Ok(chunk2), (2, pool, product_id, delay_ms, None)))
                }
                2 => {
                    if delay_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    }
                    let related: Vec<(String, i64)> = sqlx::query_as(
                        "SELECT title, price_cents FROM products WHERE is_active = TRUE AND id <> $1 ORDER BY created_at DESC LIMIT 4",
                    )
                    .bind(product_id)
                    .fetch_all(&pool)
                    .await
                    .unwrap_or_default();
                    let mut rel_html = String::from("<ul>");
                    for (t, p) in related {
                        rel_html.push_str(&format!(
                            "<li>{} — <span class=\"price\" style=\"font-size:13px\">{}</span></li>",
                            escape_html(&t),
                            format_thb(p)
                        ));
                    }
                    rel_html.push_str("</ul>");
                    let chunk3 = format!(
                        r#"<div class="card"><span class="badge">CHUNK 3 · STREAMED RELATED</span>{rel_html}</div></div></body></html>"#
                    );
                    Some((Ok(chunk3), (3, pool, product_id, delay_ms, None)))
                }
                _ => None,
            }
        },
    );

    let mut resp = Response::new(Body::from_stream(body_stream));
    let headers = resp.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(
        header::HeaderName::from_static("x-render-mode"),
        HeaderValue::from_static("streaming-ssr"),
    );
    Ok(resp)
}

#[derive(Debug, Deserialize)]
pub struct FragmentQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
}

/// 4. HTML-over-the-Wire / Hypermedia Fragment (HTMX-ready HTML snippet, zero JSON parsing on client)
pub async fn render_fragment_products(
    State(state): State<AppState>,
    Query(query): Query<FragmentQuery>,
) -> Result<Response, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let limit = query.limit.unwrap_or(8).clamp(1, 24);
    let term = query.q.as_deref().map(str::trim).unwrap_or("");
    let pattern = format!("%{term}%");

    let rows: Vec<(String, String, i64, i32)> = sqlx::query_as(
        r#"
        SELECT title, slug, price_cents, stock
        FROM products
        WHERE is_active = TRUE
          AND ($1 = '%%' OR title ILIKE $1 OR description ILIKE $1)
        ORDER BY created_at DESC
        LIMIT $2
        "#,
    )
    .bind(&pattern)
    .bind(limit)
    .fetch_all(&pool)
    .await?;

    let mut html = String::from(
        r#"<ul data-fragment="catalog-products" style="list-style:none;padding:0;margin:0;display:grid;gap:8px">"#,
    );
    for (title, slug, price_cents, stock) in rows {
        html.push_str(&format!(
            r#"<li style="padding:10px 14px;border:1px solid #1e293b;border-radius:10px;background:#0f172a;display:flex;justify-content:space-between;align-items:center"><span><strong>{}</strong> <small style="color:#94a3b8">/{} · stock {}</small></span><strong style="color:#34d399;font-family:monospace">{}</strong></li>"#,
            escape_html(&title),
            escape_html(&slug),
            stock,
            format_thb(price_cents)
        ));
    }
    html.push_str("</ul>");

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
            (
                header::HeaderName::from_static("x-render-mode"),
                HeaderValue::from_static("html-fragment"),
            ),
        ],
        html,
    )
        .into_response())
}

/// 5. Islands Architecture — 90% Static HTML (0 KB framework) + Tiny Targeted JS Islands
pub async fn render_islands_flash_sales(
    State(state): State<AppState>,
) -> Result<Response, AppError> {
    let pool = state
        .read_db()
        .ok_or_else(|| AppError::ServiceUnavailable("Database is not connected".to_string()))?;

    let sales: Vec<(String, i64, i64, i32, i32)> = sqlx::query_as(
        r#"
        SELECT p.title, p.price_cents, f.sale_price_cents, f.stock_limit, f.sold_count
        FROM flash_sales f
        JOIN products p ON p.id = f.product_id
        ORDER BY f.ends_at DESC
        LIMIT 6
        "#,
    )
    .fetch_all(&pool)
    .await
    .unwrap_or_default();

    let mut cards = String::new();
    if sales.is_empty() {
        cards.push_str(
            r#"<div class="card"><strong>No active flash sales right now</strong><p class="muted">Create one in Flash Sales &amp; Wallet tab to see live island hydration.</p></div>"#,
        );
    } else {
        for (title, orig_cents, sale_cents, limit, sold) in sales {
            let remaining = (limit - sold).max(0);
            cards.push_str(&format!(
                r#"<div class="card">
                  <strong>{}</strong>
                  <div class="price">{} <span class="muted" style="text-decoration:line-through;font-size:13px">{}</span></div>
                  <div class="muted">Remaining: <span data-island="stock-badge" data-remaining="{remaining}">{remaining}</span> / {limit}</div>
                </div>"#,
                escape_html(&title),
                format_thb(sale_cents),
                format_thb(orig_cents)
            ));
        }
    }

    let body = format!(
        r#"<h1>Flash Sales Showcase (Islands Architecture)</h1>
        <p class="muted">Static HTML shell = 0 KB framework JS. Only the countdown badge below hydrates via a tiny 400-byte inline module.</p>
        <div class="card" style="display:flex;justify-content:space-between;align-items:center">
          <span><strong>Hydrated Island #1 · Live Countdown</strong></span>
          <span data-island="countdown" data-seconds="3600" style="font-family:monospace;color:#fbbf24;font-weight:700">60:00</span>
        </div>
        <div class="grid">{cards}</div>
        <script type="module">
          document.querySelectorAll('[data-island="countdown"]').forEach((el) => {{
            let s = Number(el.getAttribute('data-seconds') || 3600);
            const tick = () => {{
              const m = String(Math.floor(s / 60)).padStart(2, '0');
              const r = String(s % 60).padStart(2, '0');
              el.textContent = m + ':' + r + ' (hydrated)';
              if (s > 0) s -= 1;
            }};
            tick();
            setInterval(tick, 1000);
          }});
        </script>"#
    );

    let html = html_shell(
        "Flash Sales | Islands Architecture Sandbox",
        "Static HTML with selective client-side island hydration",
        "ISLANDS · Static Shell + Selective Hydration",
        "",
        &body,
    );

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8")),
            (
                header::HeaderName::from_static("x-render-mode"),
                HeaderValue::from_static("islands"),
            ),
        ],
        html,
    )
        .into_response())
}
