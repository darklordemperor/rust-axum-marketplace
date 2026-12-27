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
  askProductQuestion,
  fetchProduct,
  fetchProductPriceTiers,
  fetchProductQuestions,
  fetchRelatedProducts,
  fetchReviews,
  fetchVariants,
  submitReview,
  subscribeBackInStock,
  subscribePriceAlert,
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
  const [questionDraft, setQuestionDraft] = useState('');
  const [waitlistMsg, setWaitlistMsg] = useState<string | null>(null);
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

  const questions = useQuery({
    queryKey: ['product-questions', id],
    queryFn: () => fetchProductQuestions(id!),
    enabled: Boolean(id),
  });

  const priceTiers = useQuery({
    queryKey: ['product-price-tiers', id],
    queryFn: () => fetchProductPriceTiers(id!),
    enabled: Boolean(id),
  });

  const askMutation = useMutation({
    mutationFn: () => askProductQuestion(token!, id!, questionDraft),
    onSuccess: () => {
      setQuestionDraft('');
      setErrMsg(null);
      void queryClient.invalidateQueries({ queryKey: ['product-questions', id] });
    },
    onError: (e: Error) => setErrMsg(e.message),
  });

  const waitlistMutation = useMutation({
    mutationFn: () => subscribeBackInStock(token!, id!),
    onSuccess: () => setWaitlistMsg('Subscribed! We will alert you when back in stock.'),
    onError: (e: Error) => setErrMsg(e.message),
  });

  const priceAlertMutation = useMutation({
    mutationFn: (targetCents: number) => subscribePriceAlert(token!, id!, targetCents),
    onSuccess: () => setWaitlistMsg('Price-drop alert armed! We will notify you on discount.'),
    onError: (e: Error) => setErrMsg(e.message),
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
          {priceTiers.data && priceTiers.data.length > 0 && (
            <View style={{ gap: 4, marginTop: 4 }}>
              <Text style={styles.variantLabel}>Wholesale Tier Pricing:</Text>
              {priceTiers.data.map((tier) => (
                <Text key={tier.id} style={styles.price}>
                  • {tier.min_qty}+ units → {(tier.unit_price_cents / 100).toLocaleString()}{' '}
                  {p.currency}/ea
                </Text>
              ))}
            </View>
          )}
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
          {activeStock === 0 && token && (
            <Pressable
              style={styles.reviewBtn}
              disabled={waitlistMutation.isPending}
              onPress={() => waitlistMutation.mutate()}>
              <Text style={styles.primaryBtnText}>Notify Me When Back in Stock</Text>
            </Pressable>
          )}
          {token && activeStock > 0 && (
            <Pressable
              style={styles.reviewBtn}
              disabled={priceAlertMutation.isPending}
              onPress={() =>
                priceAlertMutation.mutate(Math.max(100, Math.floor(activePrice * 0.9)))
              }>
              <Text style={styles.primaryBtnText}>Alert Me on 10% Price Drop</Text>
            </Pressable>
          )}
          {waitlistMsg ? <Text style={styles.price}>{waitlistMsg}</Text> : null}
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

        <View style={styles.card}>
          <Text style={styles.sectionTitle}>
            Product Q&amp;A ({questions.data?.length ?? 0})
          </Text>
          {token ? (
            <View style={{ gap: 8 }}>
              <TextInput
                value={questionDraft}
                onChangeText={setQuestionDraft}
                placeholder="Ask the seller a question..."
                placeholderTextColor="#94a3b8"
                style={styles.input}
              />
              <Pressable
                style={styles.primaryBtn}
                disabled={questionDraft.trim().length < 4 || askMutation.isPending}
                onPress={() => askMutation.mutate()}>
                <Text style={styles.primaryBtnText}>Post Question</Text>
              </Pressable>
            </View>
          ) : (
            <Text style={styles.muted}>Sign in to ask a question.</Text>
          )}
          {questions.data?.map((q) => (
            <View key={q.id} style={styles.reviewItem}>
              <Text style={styles.variantLabel}>
                Q ({q.buyer_name}): {q.question}
              </Text>
              <Text style={q.answer ? styles.price : styles.muted}>
                {q.answer ? `A: ${q.answer}` : 'Awaiting seller answer...'}
              </Text>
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
