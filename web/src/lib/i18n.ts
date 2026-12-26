export type Locale = 'en' | 'th'
export type DisplayCurrency = 'THB' | 'USD' | 'JPY' | 'EUR'

export const LABELS: Record<Locale, Record<string, string>> = {
  en: {
    appTitle: 'Rust Axum Modular Monolith Marketplace',
    catalog: 'Catalog',
    wishlist: 'Wishlist',
    cart: 'Cart',
    orders: 'Orders & Addresses',
    commerce: 'Flash Sales & Wallet',
    seller: 'Seller & Admin Console',
    infra: 'Inbox & Infra',
    signIn: 'Sign In / Register',
  },
  th: {
    appTitle: 'ตลาดออนไลน์ Rust Axum Modular Monolith',
    catalog: 'สินค้า',
    wishlist: 'รายการโปรด',
    cart: 'ตะกร้า',
    orders: 'คำสั่งซื้อและที่อยู่',
    commerce: 'แฟลชเซลและวอลเล็ต',
    seller: 'คอนโซลร้านค้า/แอดมิน',
    infra: 'แจ้งเตือนและระบบ',
    signIn: 'เข้าสู่ระบบ / สมัครสมาชิก',
  },
}

export function formatDisplayPrice(
  centsThb: number,
  currency: DisplayCurrency,
  rates: Record<string, number> = { THB: 1, USD: 0.029, JPY: 4.45, EUR: 0.027 },
): string {
  const rate = rates[currency] ?? 1
  const value = (centsThb / 100) * rate
  return `${value.toLocaleString(undefined, { maximumFractionDigits: currency === 'JPY' ? 0 : 2 })} ${currency}`
}
