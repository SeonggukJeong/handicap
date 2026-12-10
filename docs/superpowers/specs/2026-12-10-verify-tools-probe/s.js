import http from 'k6/http';
import { Counter } from 'k6/metrics';

const st200 = new Counter('st_200');
const st404 = new Counter('st_404');
const st500 = new Counter('st_500');
const st0 = new Counter('st_0');
const stOther = new Counter('st_other');

const scenario =
  __ENV.MODE === 'rate'
    ? {
        executor: 'constant-arrival-rate',
        rate: 50,
        timeUnit: '1s',
        duration: '2s',
        preAllocatedVUs: 4,
        maxVUs: 4,
      }
    : { executor: 'constant-vus', vus: 2, duration: '2s' };

export const options = {
  scenarios: { main: scenario },
  summaryTrendStats: ['min', 'avg', 'med', 'p(90)', 'p(95)', 'p(99)', 'max', 'count'],
};

export default function () {
  const r = http.get(__ENV.URL, { redirects: 0 });
  if (r.status === 200) st200.add(1);
  else if (r.status === 404) st404.add(1);
  else if (r.status === 500) st500.add(1);
  else if (r.status === 0) st0.add(1);
  else stOther.add(1);
}

export function handleSummary(data) {
  const out = {};
  out[__ENV.OUT] = JSON.stringify(data);
  return out;
}
