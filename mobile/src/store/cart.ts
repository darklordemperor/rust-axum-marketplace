import { create } from 'zustand';

import type { ProductSummary, ProductVariantDto } from '../lib/api';

export interface CartEntry {
  product: ProductSummary;
  variant?: ProductVariantDto;
  quantity: number;
}

export function cartEntryKey(productId: string, variantId?: string): string {
  return variantId ? `${productId}:${variantId}` : productId;
}

interface CartState {
  items: CartEntry[];
  addItem: (product: ProductSummary, variant?: ProductVariantDto) => void;
  updateQty: (lineKey: string, delta: number) => void;
  clear: () => void;
}

export const useCartStore = create<CartState>((set) => ({
  items: [],
  addItem: (product, variant) =>
    set((state) => {
      const key = cartEntryKey(product.id, variant?.id);
      const maxStock = variant?.stock ?? product.stock;
      const existing = state.items.find(
        (e) => cartEntryKey(e.product.id, e.variant?.id) === key
      );
      if (existing) {
        return {
          items: state.items.map((e) =>
            cartEntryKey(e.product.id, e.variant?.id) === key
              ? { ...e, quantity: Math.min(e.quantity + 1, maxStock) }
              : e
          ),
        };
      }
      return { items: [...state.items, { product, variant, quantity: 1 }] };
    }),
  updateQty: (lineKey, delta) =>
    set((state) => ({
      items: state.items
        .map((e) => {
          if (cartEntryKey(e.product.id, e.variant?.id) !== lineKey) return e;
          const maxStock = e.variant?.stock ?? e.product.stock;
          return { ...e, quantity: Math.min(e.quantity + delta, maxStock) };
        })
        .filter((e) => e.quantity > 0),
    })),
  clear: () => set({ items: [] }),
}));
