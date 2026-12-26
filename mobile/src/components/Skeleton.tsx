import { View, StyleSheet } from 'react-native';

export function ProductListSkeleton({ count = 4 }: { count?: number }) {
  return (
    <View style={styles.wrap}>
      {Array.from({ length: count }).map((_, idx) => (
        <View key={idx} style={styles.card}>
          <View style={styles.titleBar} />
          <View style={styles.descBar} />
          <View style={styles.footer}>
            <View style={styles.priceBar} />
            <View style={styles.btnBar} />
          </View>
        </View>
      ))}
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { gap: 12 },
  card: {
    borderRadius: 12,
    borderWidth: 1,
    borderColor: '#1e293b',
    backgroundColor: '#0f172a',
    padding: 14,
    gap: 10,
  },
  titleBar: { height: 16, width: '68%', borderRadius: 6, backgroundColor: '#1e293b' },
  descBar: { height: 12, width: '92%', borderRadius: 6, backgroundColor: '#1e293b' },
  footer: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', marginTop: 4 },
  priceBar: { height: 16, width: 88, borderRadius: 6, backgroundColor: '#1e293b' },
  btnBar: { height: 32, width: 72, borderRadius: 8, backgroundColor: '#1e293b' },
});
