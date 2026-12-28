import http from 'k6/http';
import { check } from 'k6';

const TARGET_URL = (__ENV.TARGET_URL || 'http://upstream:8080').replace(/\/+$/, '');
const HOST_HEADER = __ENV.HOST_HEADER || '';
const SCENARIO = __ENV.SCENARIO || 'baseline';
const VUS = Number(__ENV.VUS || defaultVus(SCENARIO));
const DURATION = __ENV.DURATION || '30s';
const SUMMARY_PATH = __ENV.SUMMARY_PATH || '';
const TARGET_NAME = __ENV.TARGET_NAME || 'unknown';
const PHASE = __ENV.PHASE || 'measure';

function defaultVus(scenario) {
  switch (scenario) {
    case 'payload':
    case 'post':
      return 25;
    default:
      return 50;
  }
}

const POST_BODY = 'x'.repeat(16 * 1024);

function buildOptions() {
  const base = {
    insecureSkipTLSVerify: true,
    summaryTrendStats: ['avg', 'min', 'med', 'p(90)', 'p(95)', 'p(99)', 'max'],
    thresholds: {
      http_req_failed: ['rate<0.01'],
      checks: ['rate>0.99'],
    },
  };
  if (SCENARIO === 'spike' && PHASE === 'measure') {
    return {
      ...base,
      stages: [
        { duration: '10s', target: 10 },
        { duration: '10s', target: 200 },
        { duration: '15s', target: 200 },
        { duration: '10s', target: 10 },
      ],
    };
  }
  return {
    ...base,
    vus: VUS,
    duration: DURATION,
  };
}

export const options = buildOptions();

function reqParams(extraHeaders = {}) {
  const headers = { ...extraHeaders };
  if (HOST_HEADER) {
    headers.Host = HOST_HEADER;
  }
  return { headers, tags: { scenario: SCENARIO, target: TARGET_NAME } };
}

export default function () {
  let res;
  if (SCENARIO === 'payload') {
    res = http.get(`${TARGET_URL}/payload`, reqParams());
    check(res, {
      'status is 200': (r) => r.status === 200,
      'payload is 100KB': (r) => r.body && r.body.length === 102400,
    });
  } else if (SCENARIO === 'post') {
    res = http.post(`${TARGET_URL}/echo`, POST_BODY, reqParams({ 'Content-Type': 'text/plain' }));
    check(res, {
      'status is 200': (r) => r.status === 200,
    });
  } else if (SCENARIO === 'headers') {
    res = http.get(`${TARGET_URL}/api/small`, reqParams());
    check(res, {
      'status is 200': (r) => r.status === 200,
      'has x-bench-policy': (r) => (r.headers['X-Bench-Policy'] || '') === 'strict',
      'has x-bench-route': (r) => (r.headers['X-Bench-Route'] || '') === 'api',
    });
  } else {
    // baseline, tls, spike
    res = http.get(`${TARGET_URL}/small`, reqParams());
    check(res, {
      'status is 200': (r) => r.status === 200,
    });
  }
}

export function handleSummary(data) {
  const out = {};
  if (SUMMARY_PATH) {
    out[SUMMARY_PATH] = JSON.stringify(data, null, 2);
  }
  const m = data.metrics || {};
  const rps = m.http_reqs?.values?.rate ?? 0;
  const fail = (m.http_req_failed?.values?.rate ?? 0) * 100;
  const dur = m.http_req_duration?.values ?? {};
  out.stdout = [
    `[${TARGET_NAME} | ${SCENARIO} | ${PHASE}]`,
    `RPS=${rps.toFixed(1)}  err=${fail.toFixed(2)}%  med=${(dur.med ?? 0).toFixed(2)}ms  p95=${(dur['p(95)'] ?? 0).toFixed(2)}ms  p99=${(dur['p(99)'] ?? 0).toFixed(2)}ms`,
    '',
  ].join('\n');
  return out;
}
