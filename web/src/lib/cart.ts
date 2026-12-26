import type { ProductSummary, ProductVariantDto } from './api'

export interface CartItem {
  product: ProductSummary
  variant?: ProductVariantDto
  quantity: number
}

export function cartLineKey(productId: string, variantId?: string): string {
  return variantId ? `${productId}:${variantId}` : productId
}
