const TOOL_NAMES = {
  'claude-code': 'Claude Code',
  codex: 'Codex',
  gemini: 'Gemini',
  qwen: 'Qwen Code',
  opencode: 'OpenCode',
  antigravity: 'Antigravity',
  'pi-agent': 'Pi Agent',
  copilot: 'Copilot',
  grok: 'Grok',
  cline: 'Cline',
  omp: 'omp',
};

const iso = date => date.toISOString().slice(0, 10);
const weekday = date => (date.getUTCDay() + 6) % 7;

function derive(data) {
  const start = new Date(Date.UTC(data.year, 0, 1));
  const end = new Date(`${data.end}T00:00:00Z`);
  if (Number.isNaN(end.getTime()) || end.getUTCFullYear() !== data.year || end < start) {
    throw new RangeError('Recap end must be a date in the requested year');
  }
  const dayCount = Math.round((end - start) / 86_400_000) + 1;
  const byDate = new Map();
  for (const day of data.days) {
    if (day.date >= iso(start) && day.date <= data.end) {
      byDate.set(day.date, (byDate.get(day.date) || 0) + day.tokens);
    }
  }
  const months = Array(12).fill(0);
  const calendar = [];
  let total = 0;
  let active = 0;
  let run = 0;
  let streak = { length: 0, start: null, end: null };
  let peak = { date: iso(start), tokens: 0 };
  for (let i = 0; i < dayCount; i++) {
    const date = new Date(start.getTime() + i * 86_400_000);
    const dateString = iso(date);
    const tokens = byDate.get(dateString) || 0;
    const day = { date: dateString, tokens, month: date.getUTCMonth(), weekday: weekday(date), week: Math.floor((weekday(start) + i) / 7) };
    calendar.push(day);
    months[day.month] += tokens;
    total += tokens;
    if (tokens > peak.tokens) peak = { date: dateString, tokens };
    if (tokens > 0) {
      active++;
      run++;
      if (run > streak.length) streak = { length: run, start: calendar[i - run + 1].date, end: dateString };
    } else {
      run = 0;
    }
  }
  const tools = data.tools
    .filter(tool => tool.tokens > 0)
    .map(tool => ({ ...tool, name: TOOL_NAMES[tool.id] || tool.id.replace(/[-_]+/g, ' ').replace(/\b\w/g, letter => letter.toUpperCase()) }))
    .sort((a, b) => b.tokens - a.tokens || a.name.localeCompare(b.name));
  return { calendar, dayCount, weeks: Math.ceil((weekday(start) + dayCount) / 7), months, total, active, peak, streak, tools };
}

function formatTokens(value) {
  if (value < 10_000) return Math.round(value).toLocaleString('en-US');
  for (const [threshold, suffix] of [[1e12, 'T'], [1e9, 'B'], [1e6, 'M'], [1e3, 'K']]) {
    if (value >= threshold) return `${(value / threshold).toFixed(2).replace(/\.0+$/, '').replace(/(\.\d*[1-9])0+$/, '$1')}${suffix}`;
  }
  return Math.round(value).toLocaleString('en-US');
}

function formatCost(value) {
  if (value === null || value === undefined) return 'Cost unavailable';
  if (value > 0 && value < 0.01) return '<$0.01';
  if (value >= 1e6) return `~$${(value / 1e6).toFixed(2).replace(/\.0+$/, '')}M`;
  if (value >= 1e5) return `~$${Math.round(value / 1e3)}K`;
  if (value >= 1e3) return `~$${(value / 1e3).toFixed(2).replace(/\.0+$/, '')}K`;
  return `~$${value.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
}

function formatModel(model) {
  return model || null;
}

module.exports = { derive, formatTokens, formatCost, formatModel };
