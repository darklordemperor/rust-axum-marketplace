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

export default function () {
  const healthRes = http.get(`${BASE_URL}/health`);
  check(healthRes, { 'health 200': (r) => r.status === 200 });

  const catalogRes = http.get(`${BASE_URL}/api/v1/products`);
  check(catalogRes, { 'catalog 200': (r) => r.status === 200 });

  const searchRes = http.get(`${BASE_URL}/api/v1/products?q=keyboard&sort=price_asc`);
  check(searchRes, { 'fts search 200': (r) => r.status === 200 });

  sleep(0.5);
}
