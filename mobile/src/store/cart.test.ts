import assert from 'node:assert/strict';
import test from 'node:test';

import { cartEntryKey, useCartStore } from './cart.ts';

const baseProduct = {
  id: 'prod-1',
  shop_id: 'shop-1',
  category_id: null,
  title: 'Mechanical Keyboard',
  slug: 'mech-kb',
  description: '',
  image_url: null,
  price_cents: 100_000,
  currency: 'THB',
  stock: 5,
  is_active: true,
  created_at: new Date().toISOString(),
};

test('cartEntryKey differentiates base product and variants', () => {
  assert.equal(cartEntryKey('p1'), 'p1');
  assert.equal(cartEntryKey('p1', 'v1'), 'p1:v1');
  assert.notEqual(cartEntryKey('p1', 'v1'), cartEntryKey('p1', 'v2'));
});

test('useCartStore adds, increments, clamps to variant stock, and removes items', () => {
  const store = useCartStore.getState();
  store.clear();

  const redSwitch = {
    id: 'var-red',
    product_id: 'prod-1',
    sku: 'KB-RED',
    label: 'Red Switch',
    price_cents: 120_000,
    stock: 2,
  };

  store.addItem(baseProduct, redSwitch);
  store.addItem(baseProduct, redSwitch);
  store.addItem(baseProduct, redSwitch); // clamped to stock=2
  store.addItem(baseProduct); // separate line without variant

  const items = useCartStore.getState().items;
  assert.equal(items.length, 2);
  assert.equal(items[0].quantity, 2);
  assert.equal(items[1].quantity, 1);

  store.updateQty(cartEntryKey('prod-1', 'var-red'), -2);
  assert.equal(useCartStore.getState().items.length, 1);
  store.clear();
  assert.equal(useCartStore.getState().items.length, 0);
});
