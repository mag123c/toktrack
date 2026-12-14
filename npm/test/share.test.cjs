const assert = require('node:assert/strict');
const test = require('node:test');
const { createShareText } = require('../recap/share.cjs');

function recap({ days, tools, cost_usd = null, cost_coverage = 'unavailable', hide_cost = false, end = '2026-12-14' }) {
  return { year: 2026, end, days, tools, cost_usd, cost_coverage, hide_cost };
}

test('large recap leads with all tokens and reports activity, ranked tools, and qualified partial cost', () => {
  const start = Date.UTC(2026, 0, 1);
  const days = Array.from({ length: 348 }, (_, index) => ({
    date: new Date(start + index * 86_400_000).toISOString().slice(0, 10),
    tokens: [68, 137, 206, 275, 344, 346].includes(index) ? 0 : 1,
  }));
  days[0].tokens = 178_690_000_000 - 341;
  const post = createShareText(recap({
    days,
    tools: [
      { id: 'antigravity', tokens: 893_450_000 },
      { id: 'codex', tokens: 52_713_550_000 },
      { id: 'claude-code', tokens: 124_904_310_000 },
      { id: 'grok', tokens: 178_690_000 },
    ],
    cost_usd: 104_000,
    cost_coverage: 'partial',
  }));
  assert.match(post, /^I logged 178\.69B tokens in 2026, including cache\.\n\n/);
  assert.match(post, /My logs show AI activity on 342 of 348 days\./);
  assert.match(post, /My longest streak was 68 days\./);
  assert.match(post, /Claude Code 69\.9%\nCodex 29\.5%\nAntigravity 0\.5%/);
  assert.match(post, /My estimated API cost \(partial\) was ~\$104K\./);
  assert.equal(post.match(/npx toktrack@latest recap/g)?.length, 1);
  assert.match(post, /What's your #1\? #toktrack\nnpx toktrack@latest recap$/);
  assert.doesNotMatch(post, /[;:]|% of tokens/);
  assert.ok(post.length <= 280, post);
  assert.equal(post.endsWith('\n'), false);
});

test('high active-day lead works for a ten-million-token account without treating untracked days as days off', () => {
  const post = createShareText(recap({
    end: '2026-01-10',
    days: Array.from({ length: 9 }, (_, index) => ({ date: `2026-01-${String(index + 1).padStart(2, '0')}`, tokens: 1_200_000 })),
    tools: [{ id: 'codex', tokens: 10_800_000 }],
  }));
  assert.match(post, /^My logs show AI activity on 9 of 10 days in 2026\./);
  assert.equal(post.match(/9 of 10 days/g)?.length, 1);
  assert.doesNotMatch(post, /day off|every day|dominat|spent/);
  assert.match(post, /Codex 100%/);
});

test('retained December logs describe observed activity without claiming the other days were unused', () => {
  const days = Array.from({ length: 9 }, (_, index) => ({
    date: `2026-12-${String(index + 1).padStart(2, '0')}`,
    tokens: 2_000_000,
  }));
  const post = createShareText(recap({
    days,
    tools: [{ id: 'codex', tokens: 18_000_000 }],
  }));
  assert.match(post, /My logs show AI activity on 9 of 348 days\./);
  assert.doesNotMatch(post, /I used AI tools on|inactive|days off|didn't use/);
});

test('a single token uses singular wording', () => {
  const post = createShareText(recap({
    end: '2026-01-01',
    days: [{ date: '2026-01-01', tokens: 1 }],
    tools: [{ id: 'codex', tokens: 1 }],
  }));
  assert.match(post, /^I logged 1 AI coding token in 2026, including cache\./);
  assert.doesNotMatch(post, /1 AI coding tokens/);
});

test('tool shares use all tokens, stable tie order, and the video tiny-share format', () => {
  const post = createShareText(recap({
    end: '2026-01-01',
    days: [{ date: '2026-01-01', tokens: 100_000 }],
    tools: [
      { id: 'codex', tokens: 49_950 },
      { id: 'claude-code', tokens: 49_950 },
      { id: 'antigravity', tokens: 50 },
    ],
  }));
  assert.match(post, /Claude Code 50%\nCodex 50%\nAntigravity <0\.1%/);
  assert.doesNotMatch(post, /dominat/);
});

test('hidden or unavailable cost never appears and unknown IDs do not become copy', () => {
  const data = recap({
    end: '2026-01-01',
    days: [{ date: '2026-01-01', tokens: 2_000_000 }],
    tools: [{ id: 'codex', tokens: 1_000_000 }, { id: 'SECRET_MODEL_PATH', tokens: 1_000_000 }],
    cost_usd: 9_999_999,
    cost_coverage: 'partial',
    hide_cost: true,
  });
  const hidden = createShareText(data);
  assert.doesNotMatch(hidden, /\$|cost|SECRET|MODEL|PATH/i);
  assert.match(hidden, /Codex 50%/);
  const unavailable = createShareText({ ...data, hide_cost: false, cost_coverage: 'unavailable' });
  assert.doesNotMatch(unavailable, /\$|cost/i);
});

test('cost lead stays estimated for a realistic partial-coverage account', () => {
  const post = createShareText(recap({
    end: '2026-01-01',
    days: [{ date: '2026-01-01', tokens: 50_000_000 }],
    tools: [{ id: 'codex', tokens: 50_000_000 }],
    cost_usd: 1_500,
    cost_coverage: 'partial',
  }));
  assert.match(post, /^My estimated API cost \(partial\) was ~\$1\.50K in 2026\./);
  assert.equal(post.match(/~\$1\.50K/g)?.length, 1);
  assert.doesNotMatch(post, /I spent|my bill|billed/);
  const pricedUsage = createShareText(recap({
    end: '2026-01-01',
    days: [{ date: '2026-01-01', tokens: 50_000_000 }],
    tools: [{ id: 'codex', tokens: 50_000_000 }],
    cost_usd: 1_500,
    cost_coverage: 'unknown',
  }));
  assert.match(pricedUsage, /^My estimated API cost for priced usage was ~\$1\.50K in 2026\./);
});

test('tool lead requires another tool and a meaningful token sample', () => {
  const days = [{ date: '2026-01-01', tokens: 20_000_000 }];
  const lead = createShareText(recap({
    end: '2026-01-01', days,
    tools: [{ id: 'codex', tokens: 16_000_000 }, { id: 'claude-code', tokens: 4_000_000 }],
  }));
  assert.match(lead, /^Codex was my #1 AI coding tool in 2026 at 80% of tokens\./);
  assert.equal(lead.match(/Codex 80%/g)?.length || 0, 0);
  assert.match(lead, /Claude Code 20%/);
  const alone = createShareText(recap({
    end: '2026-01-01', days,
    tools: [{ id: 'codex', tokens: 20_000_000 }],
  }));
  assert.doesNotMatch(alone, /^Codex was/);
  const small = createShareText(recap({
    end: '2026-01-01', days: [{ date: '2026-01-01', tokens: 1_000 }],
    tools: [{ id: 'codex', tokens: 800 }, { id: 'claude-code', tokens: 200 }],
  }));
  assert.doesNotMatch(small, /^Codex was/);
});

test('thirty-day streak leads when activity and cost do not', () => {
  const start = Date.UTC(2026, 0, 1);
  const days = Array.from({ length: 30 }, (_, index) => ({
    date: new Date(start + index * 86_400_000).toISOString().slice(0, 10),
    tokens: 1_000_000,
  }));
  const post = createShareText(recap({
    end: '2026-03-01', days,
    tools: [{ id: 'codex', tokens: 15_000_000 }, { id: 'claude-code', tokens: 15_000_000 }],
  }));
  assert.match(post, /^My longest AI coding streak in 2026 was 30 days\./);
  assert.equal(post.match(/30-day longest streak/g)?.length || 0, 0);
});

test('default lead keeps the token total when no stronger signal applies', () => {
  const post = createShareText(recap({
    end: '2026-01-10',
    days: [{ date: '2026-01-01', tokens: 12_000_000 }],
    tools: [{ id: 'codex', tokens: 12_000_000 }],
  }));
  assert.match(post, /^I logged 12M AI coding tokens in 2026, including cache\./);
  assert.match(post, /\n\nWhat's your #1\? #toktrack\nnpx toktrack@latest recap$/);
  assert.ok(post.length <= 280, post);
});

test('long valid values keep three tools and the command while dropping an oversized cost line', () => {
  const total = 999_990_000_000;
  const start = Date.UTC(2026, 0, 1);
  const days = Array.from({ length: 365 }, (_, index) => ({
    date: new Date(start + index * 86_400_000).toISOString().slice(0, 10),
    tokens: index === 0 ? total - 364 : 1,
  }));
  const data = recap({
    end: '2026-12-31', days,
    tools: [
      { id: 'antigravity', tokens: 333_340_000_000 },
      { id: 'claude-code', tokens: 333_330_000_000 },
      { id: 'qwen', tokens: 333_320_000_000 },
    ],
    cost_usd: 999_999_999,
    cost_coverage: 'partial',
  });
  const full = createShareText(data);
  assert.match(full, /Antigravity 33\.3%\nClaude Code 33\.3%\nQwen Code 33\.3%/);
  assert.match(full, /My estimated API cost \(partial\) was ~\$1000M\./);
  assert.ok(full.length <= 280, full);

  const oversized = createShareText({ ...data, cost_usd: Number.MAX_SAFE_INTEGER });
  assert.ok(oversized.length <= 280, oversized);
  assert.match(oversized, /Antigravity 33\.3%\nClaude Code 33\.3%\nQwen Code 33\.3%/);
  assert.doesNotMatch(oversized, /estimated API cost|\$/i);
  assert.match(oversized, /What's your #1\? #toktrack\nnpx toktrack@latest recap$/);
  assert.equal(oversized.endsWith('\n'), false);
});
