/// Real-time Checkout Anti-Fraud & Risk Scoring Engine (0..=100).
/// Evaluates order amount, short-window velocity, and account age to flag high-risk transactions.
#[derive(Debug, Clone)]
pub struct CheckoutRiskInput {
    pub total_cents: i64,
    pub item_count: i32,
    pub orders_last_10m: i64,
    pub account_age_hours: i64,
}

#[derive(Debug, Clone)]
pub struct CheckoutRiskAssessment {
    pub score: u8,
    pub flagged: bool,
    pub reasons: Vec<&'static str>,
}

pub fn assess_checkout_risk(input: &CheckoutRiskInput) -> CheckoutRiskAssessment {
    let mut score: u16 = 0;
    let mut reasons = Vec::new();

    if input.total_cents >= 5_000_000 {
        score += 45;
        reasons.push("very_high_order_value");
    } else if input.total_cents >= 1_500_000 {
        score += 25;
        reasons.push("elevated_order_value");
    }

    if input.orders_last_10m >= 5 {
        score += 40;
        reasons.push("high_order_velocity_10m");
    } else if input.orders_last_10m >= 3 {
        score += 20;
        reasons.push("moderate_order_velocity_10m");
    }

    if input.account_age_hours < 24 && input.total_cents >= 1_000_000 {
        score += 35;
        reasons.push("new_account_high_value");
    }

    if input.item_count >= 25 {
        score += 15;
        reasons.push("bulk_quantity_spike");
    }

    let capped = score.min(100) as u8;
    CheckoutRiskAssessment {
        score: capped,
        flagged: capped >= 80,
        reasons,
    }
}
