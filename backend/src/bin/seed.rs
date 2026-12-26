use marketplace_api::{auth::hash_password, config::AppConfig};
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

const TOTAL_USERS: usize = 500;
const TOTAL_ADMINS: usize = 3;
const TOTAL_SELLERS: usize = 47;
// Remaining 450 users are buyers (3 + 47 + 450 = 500)
const TOTAL_PRODUCTS: usize = 2000;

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

    // 1. Seed 500 users: 3 admins, 47 sellers, 450 buyers (customers)
    let mut user_ids = Vec::with_capacity(TOTAL_USERS);
    let mut user_emails = Vec::with_capacity(TOTAL_USERS);
    let mut user_hashes = Vec::with_capacity(TOTAL_USERS);
    let mut user_names = Vec::with_capacity(TOTAL_USERS);
    let mut user_roles = Vec::with_capacity(TOTAL_USERS);

    // Core demo accounts (1 admin, 1 seller, 1 buyer)
    let core_users = [
        ("admin@demo.local", "Marketplace Admin", "admin"),
        ("admin2@demo.local", "Operations Admin 2", "admin"),
        ("admin3@demo.local", "Trust & Safety Admin 3", "admin"),
        ("seller@demo.local", "Apirat Gear Seller", "seller"),
        ("buyer@demo.local", "Demo Buyer", "buyer"),
    ];
    for (email, name, role) in core_users {
        user_ids.push(Uuid::now_v7());
        user_emails.push(email.to_string());
        user_hashes.push(demo_hash.clone());
        user_names.push(name.to_string());
        user_roles.push(role.to_string());
    }

    // Remaining 46 sellers (total sellers = 47)
    for i in 2..=TOTAL_SELLERS {
        user_ids.push(Uuid::now_v7());
        user_emails.push(format!("seller{i:03}@demo.local"));
        user_hashes.push(demo_hash.clone());
        user_names.push(format!("Merchant Seller #{i:03}"));
        user_roles.push("seller".to_string());
    }

    // Remaining 449 buyers (total buyers = 450; grand total = 500 users)
    let total_buyers = TOTAL_USERS - TOTAL_ADMINS - TOTAL_SELLERS;
    for i in 2..=total_buyers {
        user_ids.push(Uuid::now_v7());
        user_emails.push(format!("buyer{i:03}@demo.local"));
        user_hashes.push(demo_hash.clone());
        user_names.push(format!("Customer #{i:03}"));
        user_roles.push("buyer".to_string());
    }

    sqlx::query(
        r#"
        INSERT INTO users (id, email, password_hash, display_name, role)
        SELECT * FROM UNNEST($1::uuid[], $2::text[], $3::text[], $4::text[], $5::text[])
        ON CONFLICT (email) DO NOTHING
        "#,
    )
    .bind(&user_ids)
    .bind(&user_emails)
    .bind(&user_hashes)
    .bind(&user_names)
    .bind(&user_roles)
    .execute(&pool)
    .await?;

    let buyer_id: Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'buyer@demo.local'")
            .fetch_one(&pool)
            .await?;
    let seller_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE role = 'seller' ORDER BY email ASC")
            .fetch_all(&pool)
            .await?;
    let primary_seller_id = seller_ids[0];

    // 2. Seed 50 active multi-vendor shops across the 47 sellers
    let mut shop_ids = Vec::with_capacity(50);
    let mut shop_owners = Vec::with_capacity(50);
    let mut shop_names = Vec::with_capacity(50);
    let mut shop_slugs = Vec::with_capacity(50);
    let mut shop_descs = Vec::with_capacity(50);

    let flagship_shops = [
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
    for (name, slug, desc) in flagship_shops {
        shop_ids.push(Uuid::now_v7());
        shop_owners.push(primary_seller_id);
        shop_names.push(name.to_string());
        shop_slugs.push(slug.to_string());
        shop_descs.push(desc.to_string());
    }

    let regions = ["Bangkok", "Chiang Mai", "Phuket", "Khon Kaen", "Chonburi"];
    let verticals = ["Tech", "Roastery", "Studio", "Outdoors", "Living", "Audio"];
    for i in 3..=50 {
        let owner = seller_ids[(i - 2) % seller_ids.len()];
        let reg = regions[i % regions.len()];
        let vert = verticals[i % verticals.len()];
        shop_ids.push(Uuid::now_v7());
        shop_owners.push(owner);
        shop_names.push(format!("{reg} {vert} Mart #{i:02}"));
        shop_slugs.push(format!("shop-{i:02}-{}", vert.to_lowercase()));
        shop_descs.push(format!("Verified {reg} specialty {vert} store #{i:02}."));
    }

    sqlx::query(
        r#"
        INSERT INTO shops (id, owner_id, name, slug, description, status)
        SELECT id, owner_id, name, slug, description, 'active'
        FROM UNNEST($1::uuid[], $2::uuid[], $3::text[], $4::text[], $5::text[])
            AS t(id, owner_id, name, slug, description)
        ON CONFLICT (slug) DO NOTHING
        "#,
    )
    .bind(&shop_ids)
    .bind(&shop_owners)
    .bind(&shop_names)
    .bind(&shop_slugs)
    .bind(&shop_descs)
    .execute(&pool)
    .await?;

    let all_shop_ids: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM shops WHERE status = 'active' ORDER BY slug ASC")
            .fetch_all(&pool)
            .await?;
    let tech_shop_id: Uuid =
        sqlx::query_scalar("SELECT id FROM shops WHERE slug = 'bangkok-tech-hub'")
            .fetch_one(&pool)
            .await?;
    let coffee_shop_id: Uuid =
        sqlx::query_scalar("SELECT id FROM shops WHERE slug = 'chiang-mai-craft-roasters'")
            .fetch_one(&pool)
            .await?;

    // 3. Seed 6 categories
    let categories = [
        ("Electronics", "electronics"),
        ("Coffee & Tea", "coffee-tea"),
        ("Desk Accessories", "desk-accessories"),
        ("Audio & Studio", "audio-studio"),
        ("Home & Living", "home-living"),
        ("Outdoor Gear", "outdoor-gear"),
    ];
    for (name, slug) in categories {
        sqlx::query(
            "INSERT INTO categories (id, name, slug) VALUES ($1, $2, $3) ON CONFLICT (slug) DO NOTHING",
        )
        .bind(Uuid::now_v7())
        .bind(name)
        .bind(slug)
        .execute(&pool)
        .await?;
    }

    let all_cat_ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM categories ORDER BY slug ASC")
        .fetch_all(&pool)
        .await?;
    let elec_cat: Uuid = sqlx::query_scalar("SELECT id FROM categories WHERE slug = 'electronics'")
        .fetch_one(&pool)
        .await?;
    let coffee_cat: Uuid =
        sqlx::query_scalar("SELECT id FROM categories WHERE slug = 'coffee-tea'")
            .fetch_one(&pool)
            .await?;

    // 4. Seed 2,000 products (5 flagship + 1,995 catalog items across all 50 shops & 6 categories)
    let img_base = format!(
        "{}/{}/seed",
        config.s3_endpoint.trim_end_matches('/'),
        config.s3_bucket
    );
    let mut p_ids = Vec::with_capacity(TOTAL_PRODUCTS);
    let mut p_shops = Vec::with_capacity(TOTAL_PRODUCTS);
    let mut p_cats = Vec::with_capacity(TOTAL_PRODUCTS);
    let mut p_titles = Vec::with_capacity(TOTAL_PRODUCTS);
    let mut p_slugs = Vec::with_capacity(TOTAL_PRODUCTS);
    let mut p_descs = Vec::with_capacity(TOTAL_PRODUCTS);
    let mut p_images = Vec::with_capacity(TOTAL_PRODUCTS);
    let mut p_prices = Vec::with_capacity(TOTAL_PRODUCTS);
    let mut p_stocks = Vec::with_capacity(TOTAL_PRODUCTS);

    let flagship_products = [
        (
            tech_shop_id,
            elec_cat,
            "Keychron Q1 Pro Mechanical Keyboard",
            "keychron-q1-pro",
            "Wireless QMK/VIA aluminum 75% mechanical keyboard.",
            "keyboard.jpg",
            649_000_i64,
            15_i32,
        ),
        (
            tech_shop_id,
            elec_cat,
            "Anker 7-in-1 USB-C Hub",
            "anker-7-in-1-usbc-hub",
            "4K HDMI, 100W PD pass-through, SD/microSD reader.",
            "usbc-dock.jpg",
            159_000_i64,
            40_i32,
        ),
        (
            tech_shop_id,
            elec_cat,
            "Sony WH-1000XM5 Headphones",
            "sony-wh-1000xm5",
            "Flagship active noise-canceling wireless headphones.",
            "headphones.jpg",
            1_299_000_i64,
            8_i32,
        ),
        (
            coffee_shop_id,
            coffee_cat,
            "Doi Pangkhon Washed Arabica 250g",
            "doi-pangkhon-washed-250g",
            "Light-medium roast with citrus, jasmine, and honey notes.",
            "coffee-beans.jpg",
            32_000_i64,
            60_i32,
        ),
        (
            coffee_shop_id,
            coffee_cat,
            "V60 Ceramic Pour-Over Dripper Set",
            "v60-ceramic-dripper-set",
            "Size 02 ceramic dripper with 100 unbleached paper filters.",
            "pour-over.jpg",
            79_000_i64,
            25_i32,
        ),
    ];

    for (sid, cid, title, slug, desc, img_file, price, stock) in flagship_products {
        p_ids.push(Uuid::now_v7());
        p_shops.push(sid);
        p_cats.push(cid);
        p_titles.push(title.to_string());
        p_slugs.push(slug.to_string());
        p_descs.push(desc.to_string());
        p_images.push(format!("{img_base}/{img_file}"));
        p_prices.push(price);
        p_stocks.push(stock);
    }

    let adjectives = [
        "Pro", "Ultra", "Compact", "Studio", "Artisan", "Wireless", "Ergo", "Craft", "Classic",
        "Titanium",
    ];
    let nouns = [
        ("Mechanical Keyboard", "keyboard.jpg"),
        ("USB-C Dock", "usbc-dock.jpg"),
        ("Noise-Canceling Headset", "headphones.jpg"),
        ("Arabica Coffee Beans", "coffee-beans.jpg"),
        ("Pour-Over Kettle", "pour-over.jpg"),
        ("Desk Mat XL", "desk-mat.jpg"),
        ("Monitor Light Bar", "light-bar.jpg"),
        ("Condenser Microphone", "microphone.jpg"),
        ("Espresso Tamper", "espresso-tamper.jpg"),
        ("Travel Backpack", "backpack.jpg"),
    ];

    for i in 6..=TOTAL_PRODUCTS {
        let sid = all_shop_ids[i % all_shop_ids.len()];
        let cid = all_cat_ids[i % all_cat_ids.len()];
        let adj = adjectives[i % adjectives.len()];
        let (noun, img_file) = nouns[(i / 3) % nouns.len()];
        let price_cents = (19_000 + ((i as i64 * 7_300) % 1_450_000)) / 100 * 100;
        let stock = 5 + ((i * 7) % 80) as i32;

        p_ids.push(Uuid::now_v7());
        p_shops.push(sid);
        p_cats.push(cid);
        p_titles.push(format!("{adj} {noun} #{i:04}"));
        p_slugs.push(format!("catalog-item-{i:04}"));
        p_descs.push(format!(
            "High-quality {adj} {noun} (SKU #{i:04}) backed by verified merchant warranty."
        ));
        p_images.push(format!("{img_base}/{img_file}"));
        p_prices.push(price_cents);
        p_stocks.push(stock);
    }

    // Batch insert products in chunks of 500 for fast execution
    for chunk_start in (0..p_ids.len()).step_by(500) {
        let end = (chunk_start + 500).min(p_ids.len());
        sqlx::query(
            r#"
            INSERT INTO products (id, shop_id, category_id, title, slug, description, image_url, price_cents, currency, stock)
            SELECT id, shop_id, category_id, title, slug, description, image_url, price_cents, 'THB', stock
            FROM UNNEST($1::uuid[], $2::uuid[], $3::uuid[], $4::text[], $5::text[], $6::text[], $7::text[], $8::bigint[], $9::int[])
                AS t(id, shop_id, category_id, title, slug, description, image_url, price_cents, stock)
            ON CONFLICT (shop_id, slug) DO UPDATE SET image_url = COALESCE(products.image_url, EXCLUDED.image_url)
            "#,
        )
        .bind(&p_ids[chunk_start..end])
        .bind(&p_shops[chunk_start..end])
        .bind(&p_cats[chunk_start..end])
        .bind(&p_titles[chunk_start..end])
        .bind(&p_slugs[chunk_start..end])
        .bind(&p_descs[chunk_start..end])
        .bind(&p_images[chunk_start..end])
        .bind(&p_prices[chunk_start..end])
        .bind(&p_stocks[chunk_start..end])
        .execute(&pool)
        .await?;
    }

    // 5. Seed promo coupons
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

    // 6. Seed verified review & SKU variants on Keychron Q1 Pro
    if let Some(kb_id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM products WHERE slug = 'keychron-q1-pro' LIMIT 1",
    )
    .fetch_optional(&pool)
    .await?
    {
        sqlx::query(
            r#"
            INSERT INTO reviews (id, product_id, buyer_id, rating, comment, verified_purchase)
            VALUES ($1, $2, $3, 5, 'Solid aluminum build and smooth wireless switching.', TRUE)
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

    // 7. Seed an active 24h flash sale on Sony WH-1000XM5
    if let Some(sony_id) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM products WHERE slug = 'sony-wh-1000xm5' LIMIT 1",
    )
    .fetch_optional(&pool)
    .await?
    {
        let existing_fs: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM flash_sales WHERE product_id = $1 AND is_active = TRUE AND ends_at > NOW()",
        )
        .bind(sony_id)
        .fetch_one(&pool)
        .await?;

        if existing_fs == 0 {
            sqlx::query(
                r#"
                INSERT INTO flash_sales (id, product_id, sale_price_cents, max_qty, starts_at, ends_at)
                VALUES ($1, $2, 999000, 5, NOW() - INTERVAL '5 minutes', NOW() + INTERVAL '24 hours')
                "#,
            )
            .bind(Uuid::now_v7())
            .bind(sony_id)
            .execute(&pool)
            .await?;
        }
    }

    let (u_total, u_admins, u_sellers, u_buyers): (i64, i64, i64, i64) = sqlx::query_as(
        r#"
        SELECT
            COUNT(*),
            COUNT(*) FILTER (WHERE role = 'admin'),
            COUNT(*) FILTER (WHERE role = 'seller'),
            COUNT(*) FILTER (WHERE role = 'buyer')
        FROM users
        "#,
    )
    .fetch_one(&pool)
    .await?;
    let p_total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM products WHERE is_active = TRUE")
        .fetch_one(&pool)
        .await?;

    println!(
        "Seed complete: {u_total} users ({u_admins} admins, {u_sellers} sellers, {u_buyers} buyers), {p_total} active products. Demo password: Password123!"
    );

    Ok(())
}
