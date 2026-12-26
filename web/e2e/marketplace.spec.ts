import { expect, test } from '@playwright/test'

test.describe('Marketplace Web E2E', () => {
  test('loads catalog, signs in as demo buyer, and navigates core tabs', async ({ page }) => {
    await page.goto('/')
    await expect(
      page.getByText('Rust Axum Modular Monolith Marketplace'),
    ).toBeVisible()

    // Open Auth Modal and use Demo Buyer preset
    await page.getByRole('button', { name: /Sign In \/ Register/i }).click()
    await page.getByRole('button', { name: /^Buyer$/i }).click()
    await page.getByRole('button', { name: /^Sign In$/i }).click()

    await expect(page.getByRole('button', { name: /\(buyer\)/i })).toBeVisible()

    // Navigate to Flash Sales & Wallet tab
    await page.getByRole('button', { name: /Flash Sales & Wallet/i }).click()
    await expect(page.getByText(/Loyalty Points & Wallet/i)).toBeVisible()

    // Navigate to Cart tab
    await page.getByRole('button', { name: /Cart \(/i }).click()
    await expect(page.getByText(/Order Summary/i)).toBeVisible()
  })
})
