import http from 'k6/http';
import { check, sleep } from 'k6';

export const options = {
  stages: [
    { duration: '15s', target: 10 },
    { duration: '30s', target: 25 },
    { duration: '10s', target: 0 },
  ],
  thresholds: {
    http_req_failed: ['rate<0.01'],
    http_req_duration: ['p(95)<200'],
  },
};

const BASE_URL = __ENV.API_URL || 'http://localhost:8090';

export function setup() {
  const loginRes = http.post(
    `${BASE_URL}/api/v1/auth/login`,
    JSON.stringify({
      email: __ENV.DEMO_EMAIL || 'buyer@demo.local',
      password: __ENV.DEMO_PASSWORD || 'Password123!',
    }),
    { headers: { 'Content-Type': 'application/json' } }
  );

  const token = loginRes.status === 200 ? loginRes.json('access_token') : null;
  const prodRes = http.get(`${BASE_URL}/api/v1/products`);
  const items = prodRes.status === 200 ? prodRes.json('items') : [];
  const firstProductId = items && items.length > 0 ? items[0].id : null;

  return { token, firstProductId };
}

export default function (data) {
  const healthRes = http.get(`${BASE_URL}/health`);
  check(healthRes, {
    'health 200': (r) => r.status === 200,
    'has security header': (r) => r.headers['X-Content-Type-Options'] === 'nosniff',
  });

  const catalogRes = http.get(`${BASE_URL}/api/v1/products`);
  check(catalogRes, { 'catalog 200': (r) => r.status === 200 });

  const searchRes = http.get(`${BASE_URL}/api/v1/products?q=keyboard&sort=price_asc`);
  check(searchRes, { 'fts search 200': (r) => r.status === 200 });

  const fuzzyRes = http.get(`${BASE_URL}/api/v1/products/suggest?q=keybord`);
  check(fuzzyRes, { 'pg_trgm suggest 200': (r) => r.status === 200 });

  const facetsRes = http.get(`${BASE_URL}/api/v1/products/facets`);
  check(facetsRes, { 'facets 200': (r) => r.status === 200 });

  const trendingRes = http.get(`${BASE_URL}/api/v1/products/trending`);
  check(trendingRes, { 'trending 200': (r) => r.status === 200 });

  const cat1 = http.get(`${BASE_URL}/api/v1/categories`);
  if (cat1.headers['ETag']) {
    const cat304 = http.get(`${BASE_URL}/api/v1/categories`, {
      headers: { 'If-None-Match': cat1.headers['ETag'] },
    });
    check(cat304, { 'categories ETag 304': (r) => r.status === 304 });
  }

  const flashRes = http.get(`${BASE_URL}/api/v1/flash-sales`);
  check(flashRes, { 'flash sales 200': (r) => r.status === 200 });

  if (data.firstProductId) {
    const relRes = http.get(`${BASE_URL}/api/v1/products/${data.firstProductId}/related`);
    check(relRes, { 'related products 200': (r) => r.status === 200 });
  }

  if (data.token) {
    const authHeaders = {
      Authorization: `Bearer ${data.token}`,
      'Content-Type': 'application/json',
    };

    const walletRes = http.get(`${BASE_URL}/api/v1/wallet`, { headers: authHeaders });
    check(walletRes, { 'wallet 200': (r) => r.status === 200 });

    const cartRes = http.get(`${BASE_URL}/api/v1/cart`, { headers: authHeaders });
    check(cartRes, { 'server cart 200': (r) => r.status === 200 });

    const ordersRes = http.get(`${BASE_URL}/api/v1/orders?limit=10`, { headers: authHeaders });
    check(ordersRes, { 'orders cursor 200': (r) => r.status === 200 });
  }

  sleep(0.5);
}
