import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useRouter } from 'expo-router';
import { useState } from 'react';
import {
  ActivityIndicator,
  FlatList,
  Pressable,
  RefreshControl,
  StyleSheet,
  TextInput,
  View,
} from 'react-native';

import { Text } from '@/components/Themed';
import {
  API_BASE_URL,
  fetchFlashSales,
  fetchProducts,
  fetchWishlist,
  toggleWishlistItem,
} from '@/src/lib/api';
import { useAuthStore } from '@/src/store/auth';
import { useCartStore } from '@/src/store/cart';

export default function CatalogScreen() {
  const router = useRouter();
  const queryClient = useQueryClient();
  const [search, setSearch] = useState('');
  const [sort, setSort] = useState<'newest' | 'price_asc' | 'price_desc'>('newest');
  const { token } = useAuthStore();
  const addItem = useCartStore((s) => s.addItem);

  const { data, isLoading, isError, error, refetch, isRefetching } = useQuery({
    queryKey: ['products', search, sort],
    queryFn: () => fetchProducts(search, sort),
  });

  const flashSales = useQuery({
    queryKey: ['flash-sales'],
    queryFn: fetchFlashSales,
  });

  const wishlist = useQuery({
    queryKey: ['wishlist', token],
    queryFn: () => fetchWishlist(token!),
    enabled: Boolean(token),
  });

  const wishlistIds = new Set((wishlist.data ?? []).map((w) => w.id));

  const toggleWishlist = useMutation({
    mutationFn: ({ id, saved }: { id: string; saved: boolean }) =>
      toggleWishlistItem(token!, id, saved),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['wishlist'] });
    },
  });

  return (
    <View style={styles.container}>
      <TextInput
        value={search}
        onChangeText={setSearch}
        placeholder="Full-text search products..."
        placeholderTextColor="#94a3b8"
        style={styles.searchInput}
      />

      <View style={styles.sortRow}>
        {[
          { id: 'newest', label: 'Newest' },
          { id: 'price_asc', label: 'Price ↑' },
          { id: 'price_desc', label: 'Price ↓' },
        ].map((opt) => (
          <Pressable
            key={opt.id}
            style={[styles.sortChip, sort === opt.id && styles.sortChipActive]}
            onPress={() => setSort(opt.id as 'newest' | 'price_asc' | 'price_desc')}>
            <Text style={styles.sortChipText}>{opt.label}</Text>
          </Pressable>
        ))}
      </View>

      {flashSales.data && flashSales.data.length > 0 && (
        <View style={styles.flashBanner}>
          <Text style={styles.flashTitle}>
            🔥 Flash Sales ({flashSales.data.length})
          </Text>
          {flashSales.data.slice(0, 2).map((fs) => (
            <Pressable
              key={fs.id}
              style={styles.flashRow}
              onPress={() => router.push(`/product/${fs.product_id}`)}>
              <Text style={styles.flashItemName} numberOfLines={1}>
                {fs.product_title} ({fs.sold_qty}/{fs.max_qty})
              </Text>
              <Text style={styles.flashPrice}>
                {(fs.sale_price_cents / 100).toLocaleString()} THB
              </Text>
            </Pressable>
          ))}
        </View>
      )}

      {isLoading ? (
        <View style={styles.center}>
          <ActivityIndicator size="large" />
          <Text style={styles.muted}>Loading products from {API_BASE_URL}...</Text>
        </View>
      ) : isError ? (
        <View style={styles.center}>
          <Text style={styles.errorText}>
            Could not load products: {(error as Error).message}
          </Text>
          <Text style={styles.muted}>API: {API_BASE_URL}</Text>
        </View>
      ) : (
        <FlatList
          data={data?.items ?? []}
          keyExtractor={(item) => item.id}
          refreshControl={
            <RefreshControl refreshing={isRefetching} onRefresh={() => void refetch()} />
          }
          ListEmptyComponent={
            <View style={styles.center}>
              <Text style={styles.muted}>No products found.</Text>
            </View>
          }
          contentContainerStyle={styles.listContent}
          renderItem={({ item }) => {
            const saved = wishlistIds.has(item.id);
            return (
              <Pressable
                style={styles.card}
                onPress={() => router.push(`/product/${item.id}`)}>
                <View style={styles.row}>
                  <Text style={styles.title}>{item.title}</Text>
                  {token && (
                    <Pressable
                      onPress={() => toggleWishlist.mutate({ id: item.id, saved })}>
                      <Text style={{ fontSize: 18, color: saved ? '#f43f5e' : '#64748b' }}>
                        {saved ? '♥' : '♡'}
                      </Text>
                    </Pressable>
                  )}
                </View>
                {item.description ? (
                  <Text style={styles.description} numberOfLines={2}>
                    {item.description}
                  </Text>
                ) : null}
                <View style={styles.row}>
                  <View>
                    <Text style={styles.price}>
                      {(item.price_cents / 100).toLocaleString()} {item.currency}
                    </Text>
                    <Text style={styles.stock}>In stock: {item.stock}</Text>
                  </View>
                  <Pressable
                    style={[styles.addBtn, item.stock === 0 && styles.disabledBtn]}
                    disabled={item.stock === 0}
                    onPress={() => addItem(item)}>
                    <Text style={styles.addBtnText}>
                      {item.stock === 0 ? 'Sold Out' : '+ Cart'}
                    </Text>
                  </Pressable>
                </View>
              </Pressable>
            );
          }}
        />
      )}
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, padding: 16 },
  searchInput: {
    borderWidth: 1,
    borderColor: '#334155',
    borderRadius: 10,
    paddingHorizontal: 14,
    paddingVertical: 10,
    marginBottom: 10,
    fontSize: 15,
    color: '#f8fafc',
    backgroundColor: '#0f172a',
  },
  sortRow: { flexDirection: 'row', gap: 8, marginBottom: 12 },
  sortChip: {
    borderRadius: 8,
    borderWidth: 1,
    borderColor: '#334155',
    paddingHorizontal: 12,
    paddingVertical: 6,
    backgroundColor: '#0f172a',
  },
  sortChipActive: { borderColor: '#10b981', backgroundColor: '#064e3b' },
  sortChipText: { color: '#e2e8f0', fontSize: 12, fontWeight: '600' },
  flashBanner: {
    borderRadius: 10,
    borderWidth: 1,
    borderColor: '#ea580c',
    backgroundColor: '#431407',
    padding: 10,
    gap: 6,
    marginBottom: 12,
  },
  flashTitle: { color: '#fdba74', fontSize: 13, fontWeight: '700' },
  flashRow: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', gap: 8 },
  flashItemName: { color: '#ffedd5', fontSize: 12, flex: 1 },
  flashPrice: { color: '#fb923c', fontSize: 13, fontWeight: '700' },
  listContent: { gap: 12, paddingBottom: 24 },
  card: {
    borderRadius: 12,
    borderWidth: 1,
    borderColor: '#334155',
    backgroundColor: '#1e293b',
    padding: 14,
    gap: 6,
  },
  title: { fontSize: 16, fontWeight: '600', color: '#f8fafc', flex: 1 },
  description: { fontSize: 13, color: '#94a3b8' },
  row: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    alignItems: 'center',
    gap: 8,
    marginTop: 4,
  },
  price: { fontSize: 15, fontWeight: '700', color: '#34d399' },
  stock: { fontSize: 12, color: '#cbd5e1' },
  addBtn: {
    backgroundColor: '#10b981',
    borderRadius: 8,
    paddingHorizontal: 14,
    paddingVertical: 8,
  },
  disabledBtn: { backgroundColor: '#475569' },
  addBtnText: { color: '#020617', fontWeight: '700', fontSize: 13 },
  center: { flex: 1, alignItems: 'center', justifyContent: 'center', gap: 8, padding: 24 },
  muted: { fontSize: 13, color: '#94a3b8', textAlign: 'center' },
  errorText: { fontSize: 14, color: '#f87171', textAlign: 'center' },
});
