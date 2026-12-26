import { useMutation, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { FlatList, Pressable, StyleSheet, Switch, TextInput, View } from 'react-native';

import { Text } from '@/components/Themed';
import { createCheckoutRequest } from '@/src/lib/api';
import { useAuthStore } from '@/src/store/auth';
import { cartEntryKey, useCartStore } from '@/src/store/cart';

export default function CartScreen() {
  const queryClient = useQueryClient();
  const { items, updateQty, clear } = useCartStore();
  const { token } = useAuthStore();
  const [couponCode, setCouponCode] = useState('WELCOME10');
  const [useWallet, setUseWallet] = useState(false);
  const [resultMsg, setResultMsg] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const subtotalCents = items.reduce(
    (sum, entry) =>
      sum + (entry.variant?.price_cents ?? entry.product.price_cents) * entry.quantity,
    0
  );

  const checkoutMutation = useMutation({
    mutationFn: () => {
      if (!token) throw new Error('Sign in on the Account tab before checking out.');
      return createCheckoutRequest(
        token,
        items.map((e) => ({
          product_id: e.product.id,
          variant_id: e.variant?.id,
          quantity: e.quantity,
        })),
        couponCode,
        useWallet
      );
    },
    onSuccess: (res) => {
      clear();
      setErrorMsg(null);
      setResultMsg(
        `Paid ${(res.total_cents / 100).toLocaleString()} ${res.currency} across ${res.orders.length} shop order(s)!`
      );
      void queryClient.invalidateQueries({ queryKey: ['products'] });
      void queryClient.invalidateQueries({ queryKey: ['my-orders'] });
      void queryClient.invalidateQueries({ queryKey: ['wallet'] });
    },
    onError: (err: Error) => {
      setResultMsg(null);
      setErrorMsg(err.message);
    },
  });

  return (
    <View style={styles.container}>
      {resultMsg ? <Text style={styles.success}>{resultMsg}</Text> : null}
      {errorMsg ? <Text style={styles.error}>{errorMsg}</Text> : null}

      <FlatList
        data={items}
        keyExtractor={(entry) => cartEntryKey(entry.product.id, entry.variant?.id)}
        ListEmptyComponent={
          <View style={styles.center}>
            <Text style={styles.muted}>Your cart is empty. Add items from the Shop tab.</Text>
          </View>
        }
        contentContainerStyle={styles.listContent}
        renderItem={({ item }) => {
          const key = cartEntryKey(item.product.id, item.variant?.id);
          const unitPrice = item.variant?.price_cents ?? item.product.price_cents;
          return (
            <View style={styles.card}>
              <Text style={styles.title}>
                {item.product.title}
                {item.variant ? ` (${item.variant.label})` : ''}
              </Text>
              <View style={styles.row}>
                <Text style={styles.price}>
                  {((unitPrice * item.quantity) / 100).toLocaleString()}{' '}
                  {item.product.currency}
                </Text>
                <View style={styles.qtyRow}>
                  <Pressable
                    style={styles.qtyBtn}
                    onPress={() => updateQty(key, -1)}>
                    <Text style={styles.qtyText}>-</Text>
                  </Pressable>
                  <Text style={styles.qtyValue}>{item.quantity}</Text>
                  <Pressable
                    style={styles.qtyBtn}
                    onPress={() => updateQty(key, 1)}>
                    <Text style={styles.qtyText}>+</Text>
                  </Pressable>
                </View>
              </View>
            </View>
          );
        }}
      />

      {items.length > 0 && (
        <View style={styles.footer}>
          <TextInput
            value={couponCode}
            onChangeText={setCouponCode}
            autoCapitalize="characters"
            placeholder="Promo code (e.g. WELCOME10)"
            placeholderTextColor="#94a3b8"
            style={styles.input}
          />
          <View style={styles.row}>
            <Text style={styles.muted}>Apply Wallet Credits</Text>
            <Switch value={useWallet} onValueChange={setUseWallet} />
          </View>
          <View style={styles.row}>
            <Text style={styles.muted}>Subtotal</Text>
            <Text style={styles.total}>
              {(subtotalCents / 100).toLocaleString()} THB
            </Text>
          </View>
          <Pressable
            style={styles.checkoutBtn}
            disabled={checkoutMutation.isPending}
            onPress={() => checkoutMutation.mutate()}>
            <Text style={styles.checkoutBtnText}>
              {checkoutMutation.isPending ? 'Processing...' : 'Checkout & Split Orders'}
            </Text>
          </Pressable>
        </View>
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, padding: 16, gap: 12 },
  listContent: { gap: 10 },
  card: {
    borderRadius: 12,
    borderWidth: 1,
    borderColor: '#334155',
    backgroundColor: '#1e293b',
    padding: 14,
    gap: 8,
  },
  title: { fontSize: 15, fontWeight: '600', color: '#f8fafc' },
  row: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center' },
  price: { fontSize: 14, fontWeight: '700', color: '#34d399' },
  qtyRow: { flexDirection: 'row', alignItems: 'center', gap: 10 },
  qtyBtn: {
    width: 30,
    height: 30,
    borderRadius: 8,
    backgroundColor: '#334155',
    alignItems: 'center',
    justifyContent: 'center',
  },
  qtyText: { color: '#f8fafc', fontSize: 16, fontWeight: '700' },
  qtyValue: { color: '#f8fafc', fontSize: 15, fontWeight: '600' },
  footer: {
    borderTopWidth: 1,
    borderColor: '#334155',
    paddingTop: 12,
    gap: 10,
  },
  input: {
    borderWidth: 1,
    borderColor: '#334155',
    borderRadius: 10,
    paddingHorizontal: 12,
    paddingVertical: 10,
    color: '#f8fafc',
    backgroundColor: '#0f172a',
  },
  total: { fontSize: 18, fontWeight: '700', color: '#34d399' },
  checkoutBtn: {
    backgroundColor: '#10b981',
    borderRadius: 10,
    paddingVertical: 14,
    alignItems: 'center',
  },
  checkoutBtnText: { color: '#020617', fontWeight: '700', fontSize: 15 },
  center: { padding: 32, alignItems: 'center' },
  muted: { fontSize: 13, color: '#94a3b8', textAlign: 'center' },
  success: {
    color: '#34d399',
    backgroundColor: '#064e3b',
    padding: 10,
    borderRadius: 8,
    fontSize: 13,
  },
  error: {
    color: '#fca5a5',
    backgroundColor: '#7f1d1d',
    padding: 10,
    borderRadius: 8,
    fontSize: 13,
  },
});
