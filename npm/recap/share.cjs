'use strict';

const { derive, formatTokens, formatCost } = require('./metrics.cjs');

const KNOWN_TOOLS = new Set([
  'claude-code', 'codex', 'gemini', 'qwen', 'opencode',
  'antigravity', 'pi-agent', 'copilot', 'grok', 'cline', 'omp',
]);
const CALL_TO_ACTION = "What's your #1? #toktrack\nnpx toktrack@latest recap";

function percent(tokens, total) {
  const value = tokens / total * 100;
  return value > 0 && value < 0.1 ? '<0.1%' : `${value.toFixed(1).replace(/\.0$/, '')}%`;
}

function createShareText(data) {
  const stats = derive(data);
  const tools = stats.tools.filter(tool => KNOWN_TOOLS.has(tool.id)).slice(0, 3);
  const costVisible = data.hide_cost !== true && Number.isFinite(data.cost_usd) &&
    data.cost_usd >= 1_000 && data.cost_coverage !== 'unavailable';
  const cost = costVisible
    ? `My estimated API cost${data.cost_coverage === 'partial' ? ' (partial)' : ' for priced usage'} was ${formatCost(data.cost_usd)}`
    : null;
  const activity = `My logs show AI activity on ${stats.active} of ${stats.dayCount} days`;
  const dominant = tools.length > 1 && stats.total >= 100_000 &&
    tools[0].tokens >= 100_000 && tools[0].tokens / stats.total >= 0.7;

  let lead;
  let leadKind;
  if (stats.total >= 100_000_000_000) {
    lead = `I logged ${formatTokens(stats.total)} tokens in ${data.year}, including cache.`;
    leadKind = 'tokens';
  } else if (stats.active >= 7 && stats.active / stats.dayCount >= 0.9) {
    lead = `${activity} in ${data.year}.`;
    leadKind = 'activity';
  } else if (cost) {
    lead = `${cost} in ${data.year}.`;
    leadKind = 'cost';
  } else if (stats.streak.length >= 30) {
    lead = `My longest AI coding streak in ${data.year} was ${stats.streak.length} days.`;
    leadKind = 'streak';
  } else if (dominant) {
    lead = `${tools[0].name} was my #1 AI coding tool in ${data.year} at ${percent(tools[0].tokens, stats.total)} of tokens.`;
    leadKind = 'tool';
  } else {
    lead = stats.total
      ? `I logged ${formatTokens(stats.total)} AI coding ${stats.total === 1 ? 'token' : 'tokens'} in ${data.year}, including cache.`
      : `My ${data.year} AI coding recap is here.`;
    leadKind = 'default';
  }

  const sections = [lead];
  const add = value => {
    if ([...sections, value, CALL_TO_ACTION].join('\n\n').length <= 280) sections.push(value);
  };
  if (leadKind !== 'activity' && stats.active >= 7) {
    add(`${activity}.`);
  }
  if (leadKind !== 'streak' && stats.streak.length >= 30) {
    add(`My longest streak was ${stats.streak.length} days.`);
  }
  if (tools.length && stats.total > 0) {
    const listed = leadKind === 'tool' ? tools.slice(1) : tools;
    if (listed.length) add(listed.map(tool => `${tool.name} ${percent(tool.tokens, stats.total)}`).join('\n'));
  }
  if (cost && leadKind !== 'cost') add(`${cost}.`);
  sections.push(CALL_TO_ACTION);
  return sections.join('\n\n');
}

module.exports = { createShareText };
