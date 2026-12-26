use marketplace_api::{auth::hash_password, config::AppConfig};
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    dotenvy::dotenv().ok();
    let config = AppConfig::from_env();

    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&config.database_url)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;

    let demo_hash = hash_password("Password123!")?;

    let users = [
        ("buyer@demo.local", "Demo Buyer", "buyer"),
        ("seller@demo.local", "Apirat Gear Seller", "seller"),
        ("admin@demo.local", "Marketplace Admin", "admin"),
    ];

    for (email, name, role) in users {
        sqlx::query(
            r#"
            INSERT INTO users (id, email, password_hash, display_name, role)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (email) DO NOTHING
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(email)
        .bind(&demo_hash)
        .bind(name)
        .bind(role)
        .execute(&pool)
        .await?;
    }

    let buyer_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind("buyer@demo.local")
        .fetch_one(&pool)
        .await?;
    let seller_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind("seller@demo.local")
        .fetch_one(&pool)
        .await?;

    let shops = [
        (
            "Bangkok Tech Hub",
            "bangkok-tech-hub",
            "Mechanical keyboards, USB-C docks, and audio gear.",
        ),
        (
            "Chiang Mai Craft Roasters",
            "chiang-mai-craft-roasters",
            "Single-origin Thai specialty coffee and pour-over kits.",
        ),
    ];

    for (name, slug, desc) in shops {
        sqlx::query(
            r#"
            INSERT INTO shops (id, owner_id, name, slug, description, status)
            VALUES ($1, $2, $3, $4, $5, 'active')
            ON CONFLICT (slug) DO NOTHING
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(seller_id)
        .bind(name)
        .bind(slug)
        .bind(desc)
        .execute(&pool)
        .await?;
    }

    let tech_shop_id: Uuid = sqlx::query_scalar("SELECT id FROM shops WHERE slug = $1")
        .bind("bangkok-tech-hub")
        .fetch_one(&pool)
        .await?;
    let coffee_shop_id: Uuid = sqlx::query_scalar("SELECT id FROM shops WHERE slug = $1")
        .bind("chiang-mai-craft-roasters")
        .fetch_one(&pool)
        .await?;

    let categories = [
        ("Electronics", "electronics"),
        ("Coffee & Tea", "coffee-tea"),
        ("Desk Accessories", "desk-accessories"),
    ];
    for (name, slug) in categories {
        sqlx::query(
            r#"
            INSERT INTO categories (id, name, slug)
            VALUES ($1, $2, $3)
            ON CONFLICT (slug) DO NOTHING
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(name)
        .bind(slug)
        .execute(&pool)
        .await?;
    }

    let elec_cat: Uuid = sqlx::query_scalar("SELECT id FROM categories WHERE slug = 'electronics'")
        .fetch_one(&pool)
        .await?;
    let coffee_cat: Uuid =
        sqlx::query_scalar("SELECT id FROM categories WHERE slug = 'coffee-tea'")
            .fetch_one(&pool)
            .await?;

    let products = [
        (
            tech_shop_id,
            elec_cat,
            "Keychron Q1 Pro Mechanical Keyboard",
            "keychron-q1-pro",
            "Wireless QMK/VIA aluminum 75% mechanical keyboard.",
            649_000_i64,
            15_i32,
        ),
        (
            tech_shop_id,
            elec_cat,
            "Anker 7-in-1 USB-C Hub",
            "anker-7-in-1-usbc-hub",
            "4K HDMI, 100W PD pass-through, SD/microSD reader.",
            159_000_i64,
            40_i32,
        ),
        (
            tech_shop_id,
            elec_cat,
            "Sony WH-1000XM5 Headphones",
            "sony-wh-1000xm5",
            "Flagship active noise-canceling wireless headphones.",
            1_299_000_i64,
            8_i32,
        ),
        (
            coffee_shop_id,
            coffee_cat,
            "Doi Pangkhon Washed Arabica 250g",
            "doi-pangkhon-washed-250g",
            "Light-medium roast with citrus, jasmine, and honey notes.",
            32_000_i64,
            60_i32,
        ),
        (
            coffee_shop_id,
            coffee_cat,
            "V60 Ceramic Pour-Over Dripper Set",
            "v60-ceramic-dripper-set",
            "Size 02 ceramic dripper with 100 unbleached paper filters.",
            79_000_i64,
            25_i32,
        ),
    ];

    for (shop_id, cat_id, title, slug, desc, price_cents, stock) in products {
        sqlx::query(
            r#"
            INSERT INTO products (id, shop_id, category_id, title, slug, description, price_cents, currency, stock)
            VALUES ($1, $2, $3, $4, $5, $6, $7, 'THB', $8)
            ON CONFLICT (shop_id, slug) DO NOTHING
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(shop_id)
        .bind(cat_id)
        .bind(title)
        .bind(slug)
        .bind(desc)
        .bind(price_cents)
        .bind(stock)
        .execute(&pool)
        .await?;
    }

    // Seed Phase 3 promo coupons
    sqlx::query(
        r#"
        INSERT INTO coupons (id, shop_id, code, discount_percent, min_subtotal_cents, max_uses)
        VALUES ($1, NULL, 'WELCOME10', 10, 0, 500)
        ON CONFLICT (code) DO NOTHING
        "#,
    )
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO coupons (id, shop_id, code, discount_percent, min_subtotal_cents, max_uses)
        VALUES ($1, $2, 'TECH15', 15, 100000, 200)
        ON CONFLICT (code) DO NOTHING
        "#,
    )
    .bind(Uuid::now_v7())
    .bind(tech_shop_id)
    .execute(&pool)
    .await?;

    // Seed an initial review and SKU variants on the keyboard
    if let Some(kb_id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM products WHERE slug = 'keychron-q1-pro' LIMIT 1",
    )
    .fetch_optional(&pool)
    .await?
    {
        sqlx::query(
            r#"
            INSERT INTO reviews (id, product_id, buyer_id, rating, comment)
            VALUES ($1, $2, $3, 5, 'Solid aluminum build and smooth wireless switching.')
            ON CONFLICT (product_id, buyer_id) DO NOTHING
            "#,
        )
        .bind(Uuid::now_v7())
        .bind(kb_id)
        .bind(buyer_id)
        .execute(&pool)
        .await?;

        for (sku, label, price, stock) in [
            (
                "KEY-Q1-BLK",
                "Carbon Black / Banana Switch",
                649_000_i64,
                10_i32,
            ),
            ("KEY-Q1-SLV", "Silver Grey / Red Switch", 669_000_i64, 5_i32),
        ] {
            sqlx::query(
                r#"
                INSERT INTO product_variants (id, product_id, sku, label, price_cents, stock)
                VALUES ($1, $2, $3, $4, $5, $6)
                ON CONFLICT (sku) DO NOTHING
                "#,
            )
            .bind(Uuid::now_v7())
            .bind(kb_id)
            .bind(sku)
            .bind(label)
            .bind(price)
            .bind(stock)
            .execute(&pool)
            .await?;
        }
    }

    // Seed demo buyer wallet credit (500 THB) and a 24h flash sale on Sony headphones
    sqlx::query(
        "INSERT INTO wallet_accounts (user_id, balance_cents, points) VALUES ($1, 50000, 120) ON CONFLICT DO NOTHING",
    )
    .bind(buyer_id)
    .execute(&pool)
    .await?;

    if let Some(sony_id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM products WHERE slug = 'sony-wh-1000xm5' LIMIT 1",
    )
    .fetch_optional(&pool)
    .await?
    {
        let existing_fs: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM flash_sales WHERE product_id = $1 AND is_active = TRUE LIMIT 1",
        )
        .bind(sony_id)
        .fetch_optional(&pool)
        .await?;

        if existing_fs.is_none() {
            sqlx::query(
                "INSERT INTO flash_sales (id, product_id, sale_price_cents, max_qty, starts_at, ends_at) VALUES ($1, $2, 999000, 5, NOW(), NOW() + INTERVAL '24 hours')",
            )
            .bind(Uuid::now_v7())
            .bind(sony_id)
            .execute(&pool)
            .await?;
        }
    }

    println!("Seed complete! Demo accounts (password: Password123!):");
    println!("  buyer@demo.local  (buyer)");
    println!("  seller@demo.local (seller)");
    println!("  admin@demo.local  (admin)");
    println!("Demo coupons: WELCOME10 (10% sitewide), TECH15 (15% Bangkok Tech Hub)");
    Ok(())
}
