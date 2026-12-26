import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import {
  Pressable,
  ScrollView,
  StyleSheet,
  TextInput,
  View,
} from 'react-native';

import { Text } from '@/components/Themed';
import {
  fetchAddresses,
  fetchMyOrders,
  fetchNotifications,
  fetchOrderMessages,
  fetchWishlist,
  loginRequest,
  logoutRequest,
  postOrderMessage,
  registerRequest,
  requestOrderReturn,
} from '@/src/lib/api';
import { useAuthStore } from '@/src/store/auth';

export default function AccountScreen() {
  const queryClient = useQueryClient();
  const { token, refreshToken, user, setSession, logout } = useAuthStore();
  const [mode, setMode] = useState<'login' | 'register'>('login');
  const [email, setEmail] = useState('buyer@demo.local');
  const [password, setPassword] = useState('Password123!');
  const [displayName, setDisplayName] = useState('');
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [chatOrderId, setChatOrderId] = useState<string | null>(null);
  const [chatDraft, setChatDraft] = useState('');

  const ordersQuery = useQuery({
    queryKey: ['my-orders', token],
    queryFn: () => fetchMyOrders(token!),
    enabled: Boolean(token),
  });

  const wishlistQuery = useQuery({
    queryKey: ['wishlist', token],
    queryFn: () => fetchWishlist(token!),
    enabled: Boolean(token),
  });

  const addressesQuery = useQuery({
    queryKey: ['addresses', token],
    queryFn: () => fetchAddresses(token!),
    enabled: Boolean(token),
  });

  const notifsQuery = useQuery({
    queryKey: ['notifications', token],
    queryFn: () => fetchNotifications(token!),
    enabled: Boolean(token),
  });

  const messagesQuery = useQuery({
    queryKey: ['order-messages', chatOrderId, token],
    queryFn: () => fetchOrderMessages(token!, chatOrderId!),
    enabled: Boolean(token && chatOrderId),
  });

  const authMutation = useMutation({
    mutationFn: () =>
      mode === 'login'
        ? loginRequest(email, password)
        : registerRequest(email, password, displayName, 'buyer'),
    onSuccess: (data) => {
      setSession(data.access_token, data.refresh_token, data.user);
      setErrorMsg(null);
    },
    onError: (err: Error) => setErrorMsg(err.message),
  });

  const returnMutation = useMutation({
    mutationFn: (orderId: string) =>
      requestOrderReturn(token!, orderId, 'Requested via mobile app'),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ['my-orders'] });
    },
  });

  const sendMsgMutation = useMutation({
    mutationFn: () => postOrderMessage(token!, chatOrderId!, chatDraft),
    onSuccess: () => {
      setChatDraft('');
      void queryClient.invalidateQueries({
        queryKey: ['order-messages', chatOrderId],
      });
    },
  });

  const handleLogout = async () => {
    if (token) {
      try {
        await logoutRequest(token, refreshToken);
      } catch {
        // ignore network error on logout
      }
    }
    logout();
  };

  if (user) {
    return (
      <ScrollView
        style={styles.container}
        contentContainerStyle={{ gap: 14, paddingBottom: 32 }}>
        <View style={styles.card}>
          <Text style={styles.heading}>{user.display_name}</Text>
          <Text style={styles.muted}>{user.email}</Text>
          <Text style={styles.badge}>Role: {user.role}</Text>
        </View>

        <Pressable style={styles.secondaryButton} onPress={() => void handleLogout()}>
          <Text style={styles.secondaryButtonText}>Sign Out (Revokes JWT in Redis)</Text>
        </Pressable>

        <Text style={styles.sectionTitle}>
          Notifications ({notifsQuery.data?.length ?? 0})
        </Text>
        {notifsQuery.data?.slice(0, 5).map((n) => (
          <View key={n.id} style={styles.card}>
            <Text style={styles.shopName}>{n.title}</Text>
            <Text style={styles.muted}>{n.body}</Text>
          </View>
        ))}

        <Text style={styles.sectionTitle}>
          Saved Wishlist ({wishlistQuery.data?.length ?? 0})
        </Text>
        {wishlistQuery.data?.map((w) => (
          <View key={w.id} style={styles.card}>
            <Text style={styles.shopName}>{w.title}</Text>
            <Text style={styles.price}>
              {(w.price_cents / 100).toLocaleString()} {w.currency}
            </Text>
          </View>
        ))}

        <Text style={styles.sectionTitle}>
          Shipping Addresses ({addressesQuery.data?.length ?? 0})
        </Text>
        {addressesQuery.data?.map((a) => (
          <View key={a.id} style={styles.card}>
            <Text style={styles.shopName}>
              {a.label} · {a.recipient_name}
            </Text>
            <Text style={styles.muted}>
              {a.line1}, {a.city} {a.postal_code}
            </Text>
          </View>
        ))}

        <Text style={styles.sectionTitle}>
          My Orders ({ordersQuery.data?.length ?? 0})
        </Text>
        {ordersQuery.data?.map((item) => (
          <View key={item.id} style={styles.card}>
            <View style={styles.row}>
              <Text style={styles.shopName}>{item.shop_name}</Text>
              <Text style={styles.status}>{item.status.toUpperCase()}</Text>
            </View>
            <Text style={styles.muted}>
              {item.items
                .map((i) => `${i.product_title_snapshot} ×${i.quantity}`)
                .join(', ')}
            </Text>
            <View style={styles.row}>
              <Text style={styles.price}>
                {(item.subtotal_cents / 100).toLocaleString()} {item.currency}
              </Text>
              <View style={{ flexDirection: 'row', gap: 8 }}>
                <Pressable
                  style={styles.smallBtn}
                  onPress={() =>
                    setChatOrderId(chatOrderId === item.id ? null : item.id)
                  }>
                  <Text style={styles.smallBtnText}>Chat</Text>
                </Pressable>
                {item.status === 'paid' && (
                  <Pressable
                    style={styles.smallBtn}
                    onPress={() => returnMutation.mutate(item.id)}>
                    <Text style={styles.smallBtnText}>Return</Text>
                  </Pressable>
                )}
              </View>
            </View>

            {chatOrderId === item.id && (
              <View style={styles.chatBox}>
                {messagesQuery.data?.map((m) => (
                  <Text key={m.id} style={styles.muted}>
                    {m.sender_name}: {m.body}
                  </Text>
                ))}
                <View style={styles.row}>
                  <TextInput
                    value={chatDraft}
                    onChangeText={setChatDraft}
                    placeholder="Message seller..."
                    placeholderTextColor="#94a3b8"
                    style={[styles.input, { flex: 1 }]}
                  />
                  <Pressable
                    style={styles.smallBtn}
                    onPress={() => sendMsgMutation.mutate()}>
                    <Text style={styles.smallBtnText}>Send</Text>
                  </Pressable>
                </View>
              </View>
            )}
          </View>
        ))}
      </ScrollView>
    );
  }

  return (
    <View style={styles.container}>
      <Text style={styles.heading}>
        {mode === 'login' ? 'Sign In' : 'Create Account'}
      </Text>
      <Text style={styles.muted}>Demo buyer: buyer@demo.local / Password123!</Text>

      {mode === 'register' && (
        <TextInput
          value={displayName}
          onChangeText={setDisplayName}
          placeholder="Display name"
          placeholderTextColor="#94a3b8"
          style={styles.input}
        />
      )}

      <TextInput
        value={email}
        onChangeText={setEmail}
        autoCapitalize="none"
        keyboardType="email-address"
        placeholder="Email"
        placeholderTextColor="#94a3b8"
        style={styles.input}
      />
      <TextInput
        value={password}
        onChangeText={setPassword}
        secureTextEntry
        placeholder="Password"
        placeholderTextColor="#94a3b8"
        style={styles.input}
      />

      {errorMsg ? <Text style={styles.error}>{errorMsg}</Text> : null}

      <Pressable
        style={styles.primaryButton}
        onPress={() => authMutation.mutate()}
        disabled={authMutation.isPending}>
        <Text style={styles.primaryButtonText}>
          {authMutation.isPending
            ? 'Please wait...'
            : mode === 'login'
              ? 'Sign In'
              : 'Register'}
        </Text>
      </Pressable>

      <Pressable
        onPress={() => {
          setMode(mode === 'login' ? 'register' : 'login');
          setErrorMsg(null);
        }}>
        <Text style={styles.link}>
          {mode === 'login'
            ? 'Need an account? Register'
            : 'Already have an account? Sign In'}
        </Text>
      </Pressable>
    </View>
  );
}

const styles = StyleSheet.create({
  container: { flex: 1, padding: 20, gap: 12 },
  card: {
    borderRadius: 12,
    borderWidth: 1,
    borderColor: '#334155',
    backgroundColor: '#1e293b',
    padding: 14,
    gap: 6,
  },
  row: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', gap: 8 },
  heading: { fontSize: 20, fontWeight: '700', color: '#f8fafc' },
  sectionTitle: { fontSize: 15, fontWeight: '700', color: '#f8fafc', marginTop: 4 },
  shopName: { fontSize: 14, fontWeight: '700', color: '#f8fafc' },
  status: { fontSize: 11, fontWeight: '700', color: '#fbbf24' },
  price: { fontSize: 14, fontWeight: '700', color: '#34d399' },
  muted: { fontSize: 13, color: '#94a3b8' },
  badge: { fontSize: 12, fontWeight: '600', color: '#34d399', marginTop: 4 },
  input: {
    borderWidth: 1,
    borderColor: '#334155',
    borderRadius: 10,
    paddingHorizontal: 12,
    paddingVertical: 9,
    fontSize: 14,
    color: '#f8fafc',
    backgroundColor: '#0f172a',
  },
  primaryButton: {
    backgroundColor: '#10b981',
    borderRadius: 10,
    paddingVertical: 13,
    alignItems: 'center',
  },
  primaryButtonText: { color: '#020617', fontWeight: '700', fontSize: 15 },
  secondaryButton: {
    borderWidth: 1,
    borderColor: '#475569',
    borderRadius: 10,
    paddingVertical: 12,
    alignItems: 'center',
  },
  secondaryButtonText: { color: '#f8fafc', fontWeight: '600' },
  smallBtn: {
    backgroundColor: '#334155',
    borderRadius: 6,
    paddingHorizontal: 10,
    paddingVertical: 6,
  },
  smallBtnText: { color: '#e2e8f0', fontSize: 12, fontWeight: '600' },
  chatBox: {
    borderTopWidth: 1,
    borderColor: '#334155',
    paddingTop: 8,
    gap: 6,
  },
  link: { color: '#38bdf8', textAlign: 'center', marginTop: 6, fontSize: 14 },
  error: { color: '#f87171', fontSize: 13 },
});
