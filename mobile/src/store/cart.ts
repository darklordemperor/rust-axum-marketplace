import { create } from 'zustand';

import type { ProductSummary } from '../lib/api';

export interface CartEntry {
  product: ProductSummary;
  quantity: number;
}

interface CartState {
  items: CartEntry[];
  addItem: (product: ProductSummary) => void;
  updateQty: (productId: string, delta: number) => void;
  clear: () => void;
}

export const useCartStore = create<CartState>((set) => ({
  items: [],
  addItem: (product) =>
    set((state) => {
      const existing = state.items.find((e) => e.product.id === product.id);
      if (existing) {
        return {
          items: state.items.map((e) =>
            e.product.id === product.id
              ? { ...e, quantity: Math.min(e.quantity + 1, product.stock) }
              : e
          ),
        };
      }
      return { items: [...state.items, { product, quantity: 1 }] };
    }),
  updateQty: (productId, delta) =>
    set((state) => ({
      items: state.items
        .map((e) =>
          e.product.id === productId
            ? { ...e, quantity: Math.min(e.quantity + delta, e.product.stock) }
            : e
        )
        .filter((e) => e.quantity > 0),
    })),
  clear: () => set({ items: [] }),
}));
