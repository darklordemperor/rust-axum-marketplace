import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Stack, useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import {
  ActivityIndicator,
  Pressable,
  ScrollView,
  StyleSheet,
  TextInput,
  View,
} from 'react-native';

import { Text } from '@/components/Themed';
import {
  fetchProduct,
  fetchRelatedProducts,
  fetchReviews,
  fetchVariants,
  submitReview,
} from '@/src/lib/api';
import { useAuthStore } from '@/src/store/auth';
import { useCartStore } from '@/src/store/cart';

export default function ProductDetailScreen() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const queryClient = useQueryClient();
  const { token } = useAuthStore();
  const addItem = useCartStore((s) => s.addItem);
  const [rating, setRating] = useState(5);
  const [comment, setComment] = useState('');
  const [errMsg, setErrMsg] = useState<string | null>(null);
  const [selectedVariantId, setSelectedVariantId] = useState<string | null>(null);

  const product = useQuery({
    queryKey: ['product', id],
    queryFn: () => fetchProduct(id!),
    enabled: Boolean(id),
  });

  const variants = useQuery({
    queryKey: ['variants', id],
    queryFn: () => fetchVariants(id!),
    enabled: Boolean(id),
  });

  const reviews = useQuery({
    queryKey: ['reviews', id],
    queryFn: () => fetchReviews(id!),
    enabled: Boolean(id),
  });

  const related = useQuery({
    queryKey: ['related-products', id],
    queryFn: () => fetchRelatedProducts(id!),
    enabled: Boolean(id),
  });

  const reviewMutation = useMutation({
    mutationFn: () => submitReview(token!, id!, rating, comment),
    onSuccess: () => {
      setComment('');
      setErrMsg(null);
      void queryClient.invalidateQueries({ queryKey: ['reviews', id] });
    },
    onError: (e: Error) => setErrMsg(e.message),
  });

  if (product.isLoading) {
    return (
      <View style={styles.center}>
        <ActivityIndicator size="large" />
      </View>
    );
  }

  if (!product.data) {
    return (
      <View style={styles.center}>
        <Text style={styles.muted}>Product not found.</Text>
      </View>
    );
  }

  const p = product.data;
  const selectedVariant =
    variants.data?.find((v) => v.id === selectedVariantId) ??
    variants.data?.[0] ??
    undefined;
  const activePrice = selectedVariant?.price_cents ?? p.price_cents;
  const activeStock = selectedVariant?.stock ?? p.stock;

  return (
    <>
      <Stack.Screen options={{ title: p.title }} />
      <ScrollView style={styles.container} contentContainerStyle={{ gap: 14, paddingBottom: 32 }}>
        <View style={styles.card}>
          <Text style={styles.title}>{p.title}</Text>
          <Text style={styles.price}>
            {(activePrice / 100).toLocaleString()} {p.currency}
          </Text>
          <Text style={styles.muted}>
            In stock: {activeStock}
            {selectedVariant ? ` · SKU ${selectedVariant.sku}` : ''}
          </Text>
          <Text style={styles.desc}>{p.description || 'No description.'}</Text>
          <Pressable
            style={styles.primaryBtn}
            disabled={activeStock === 0}
            onPress={() => addItem(p, selectedVariant)}>
            <Text style={styles.primaryBtnText}>
              {activeStock === 0
                ? 'Sold Out'
                : selectedVariant
                  ? `Add ${selectedVariant.label} to Cart`
                  : 'Add to Cart'}
            </Text>
          </Pressable>
        </View>

        {variants.data && variants.data.length > 0 && (
          <View style={styles.card}>
            <Text style={styles.sectionTitle}>Select SKU Variant</Text>
            {variants.data.map((v) => {
              const active = selectedVariant?.id === v.id;
              return (
                <Pressable
                  key={v.id}
                  onPress={() => setSelectedVariantId(v.id)}
                  style={[
                    styles.variantRow,
                    active && {
                      backgroundColor: '#064e3b',
                      borderRadius: 8,
                      padding: 8,
                    },
                  ]}>
                  <Text style={styles.variantLabel}>
                    {active ? '✓ ' : ''}
                    {v.label} ({v.sku})
                  </Text>
                  <Text style={styles.price}>
                    {(v.price_cents / 100).toLocaleString()} THB · {v.stock} left
                  </Text>
                </Pressable>
              );
            })}
          </View>
        )}

        <View style={styles.card}>
          <Text style={styles.sectionTitle}>
            Reviews ({reviews.data?.review_count ?? 0}) · Avg{' '}
            {(reviews.data?.average_rating ?? 0).toFixed(1)}★
          </Text>

          {token ? (
            <View style={{ gap: 8 }}>
              <View style={styles.starsRow}>
                {[1, 2, 3, 4, 5].map((s) => (
                  <Pressable
                    key={s}
                    style={[styles.starChip, rating >= s && styles.starChipActive]}
                    onPress={() => setRating(s)}>
                    <Text style={styles.starText}>{s}★</Text>
                  </Pressable>
                ))}
              </View>
              <TextInput
                value={comment}
                onChangeText={setComment}
                placeholder="Write a review..."
                placeholderTextColor="#94a3b8"
                style={styles.input}
              />
              {errMsg ? <Text style={styles.error}>{errMsg}</Text> : null}
              <Pressable
                style={styles.reviewBtn}
                onPress={() => reviewMutation.mutate()}
                disabled={reviewMutation.isPending}>
                <Text style={styles.primaryBtnText}>Submit Review</Text>
              </Pressable>
            </View>
          ) : (
            <Text style={styles.muted}>Sign in on Account tab to submit a review.</Text>
          )}

          {reviews.data?.items.map((rev) => (
            <View key={rev.id} style={styles.reviewItem}>
              <Text style={styles.variantLabel}>
                {rev.buyer_name} · {'★'.repeat(rev.rating)}
              </Text>
              <Text style={styles.muted}>{rev.comment}</Text>
            </View>
          ))}
        </View>

        {related.data && related.data.length > 0 && (
          <View style={styles.card}>
            <Text style={styles.sectionTitle}>Frequently Bought Together</Text>
            {related.data.slice(0, 4).map((rel) => (
              <View key={rel.id} style={styles.variantRow}>
                <Text style={styles.variantLabel}>{rel.title}</Text>
                <Text style={styles.price}>
                  {(rel.price_cents / 100).toLocaleString()} {rel.currency}
                </Text>
              </View>
            ))}
          </View>
        )}
      </ScrollView>
    </>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, padding: 16 },
  center: { flex: 1, alignItems: 'center', justifyContent: 'center' },
  card: {
    borderRadius: 12,
    borderWidth: 1,
    borderColor: '#334155',
    backgroundColor: '#1e293b',
    padding: 16,
    gap: 8,
  },
  title: { fontSize: 18, fontWeight: '700', color: '#f8fafc' },
  sectionTitle: { fontSize: 15, fontWeight: '700', color: '#f8fafc' },
  price: { fontSize: 15, fontWeight: '700', color: '#34d399' },
  desc: { fontSize: 14, color: '#cbd5e1', lineHeight: 20 },
  muted: { fontSize: 13, color: '#94a3b8' },
  primaryBtn: {
    backgroundColor: '#10b981',
    borderRadius: 10,
    paddingVertical: 12,
    alignItems: 'center',
    marginTop: 6,
  },
  reviewBtn: {
    backgroundColor: '#fbbf24',
    borderRadius: 8,
    paddingVertical: 10,
    alignItems: 'center',
  },
  primaryBtnText: { color: '#020617', fontWeight: '700', fontSize: 14 },
  variantRow: {
    borderTopWidth: 1,
    borderColor: '#334155',
    paddingTop: 8,
    gap: 2,
  },
  variantLabel: { fontSize: 13, fontWeight: '600', color: '#e2e8f0' },
  starsRow: { flexDirection: 'row', gap: 6 },
  starChip: {
    borderRadius: 6,
    paddingHorizontal: 10,
    paddingVertical: 4,
    backgroundColor: '#0f172a',
  },
  starChipActive: { backgroundColor: '#78350f' },
  starText: { color: '#fbbf24', fontWeight: '700', fontSize: 12 },
  input: {
    borderWidth: 1,
    borderColor: '#334155',
    borderRadius: 8,
    paddingHorizontal: 12,
    paddingVertical: 8,
    color: '#f8fafc',
    backgroundColor: '#0f172a',
  },
  reviewItem: {
    borderTopWidth: 1,
    borderColor: '#334155',
    paddingTop: 8,
    gap: 2,
  },
  error: { color: '#f87171', fontSize: 12 },
});
