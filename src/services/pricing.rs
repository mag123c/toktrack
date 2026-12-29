//! Pricing service for cost calculation
//!
//! Provides token-based cost calculation using LiteLLM pricing data.
//! Supports auto mode: uses pre-calculated cost_usd when available,
//! falls back to token-based calculation otherwise.

use crate::types::{Result, Speed, ToktrackError, UsageEntry};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// LiteLLM pricing URL
const LITELLM_PRICING_URL: &str =
    "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";

/// Vendored offline pricing fallback (trimmed LiteLLM snapshot — only the fields
/// `ModelPricing` reads, plus the last listed price of retired models). Used when
/// there is no live fetch and no on-disk cache, so first-run-offline still prices
/// instead of reporting $0, and to complete the live table. Regenerate with the
/// `gen_pricing_snapshot` tool.
const PRICING_SNAPSHOT_JSON: &str = include_str!("../../assets/pricing_snapshot.json");

/// Cache TTL in seconds (1 hour)
const CACHE_TTL_SECS: i64 = 3600;

/// Bump when a `ModelPricing` field or the way the table is filled changes, so a
/// cache written by another build is refetched instead of reused.
pub const PRICING_CACHE_VERSION: u32 = 4;

/// HTTP request timeout in seconds
const REQUEST_TIMEOUT_SECS: u64 = 10;

/// LiteLLM web search pricing: nested `search_context_cost_per_query` object.
/// Tiers are per-query USD; many models set all three equal (Claude = 0.01).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SearchContextCost {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_context_size_low: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_context_size_medium: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_context_size_high: Option<f64>,
}

impl SearchContextCost {
    /// Per-query cost, preferring the medium tier, then low, then high.
    fn per_query_cost(&self) -> Option<f64> {
        self.search_context_size_medium
            .or(self.search_context_size_low)
            .or(self.search_context_size_high)
    }
}

/// Pricing information for a model
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelPricing {
    /// Set on rows that hold nothing but a pointer to another row. Read by
    /// `resolve_aliases`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias_of: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_token: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_input_token_cost: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_token_cost: Option<f64>,
    // Long-prompt breakpoints. Above one, the whole request bills at its rates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token_above_100k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token_above_128k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token_above_200k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token_above_256k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token_above_272k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token_above_512k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_token_above_100k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_token_above_128k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_token_above_200k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_token_above_256k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_token_above_272k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_token_above_512k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_input_token_cost_above_100k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_input_token_cost_above_200k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_input_token_cost_above_272k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_input_token_cost_above_512k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_token_cost_above_100k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_token_cost_above_200k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_token_cost_above_272k_tokens: Option<f64>,
    // 1h ephemeral cache writes. LiteLLM prices the longer TTL under its own
    // `_above_1hr` keys (Claude Code writes 1h caches by default), with
    // optional long-prompt breakpoints on top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_token_cost_above_1hr: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_token_cost_above_1hr_above_100k_tokens: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_token_cost_above_1hr_above_200k_tokens: Option<f64>,
    // Cache TTL-specific pricing (for Bedrock/Vertex)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_5m_token_cost: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_1h_token_cost: Option<f64>,
    // Web search pricing (LiteLLM nested object `search_context_cost_per_query`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_context_cost_per_query: Option<SearchContextCost>,
    // Reasoning/thinking token cost; falls back to the output rate when absent
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_reasoning_token: Option<f64>,
    /// Provider-specific rate multipliers keyed by mode: `fast` for Claude
    /// Code's fast speed and `us` for US-only inference. The same LiteLLM key
    /// also carries non-numeric provider metadata on other models, so anything
    /// that is not a number is dropped.
    #[serde(
        default,
        deserialize_with = "deserialize_numeric_map",
        skip_serializing_if = "Option::is_none"
    )]
    pub provider_specific_entry: Option<HashMap<String, f64>>,
    /// OpenAI's Fast rate; its ratio to the input rate is the Fast multiplier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token_priority: Option<f64>,
    /// OpenAI's Flex and Ultrafast rates, applied as ratios the same way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token_flex: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token_ultrafast: Option<f64>,
    /// Qwen's explicit-cache read rate, which Qwen Code uses by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explicit_cache_read_input_token_cost: Option<f64>,
    /// Rates by prompt length, the only prices many Qwen entries carry.
    #[serde(
        default,
        deserialize_with = "deserialize_price_tiers",
        skip_serializing_if = "Option::is_none"
    )]
    pub tiered_pricing: Option<Vec<PriceTier>>,
    /// LiteLLM's dated price changes, kept as written: a `null` member removes
    /// a rate, and an odd element must not fail the whole table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_pricing: Option<serde_json::Value>,
    /// The whole row in force from each date of `scheduled_pricing`, earliest
    /// first. Filled by `apply_schedule`.
    #[serde(skip)]
    dated: Vec<(DateTime<Utc>, ModelPricing)>,
}

/// One element of LiteLLM's `tiered_pricing`, covering prompts of
/// `range[0] < tokens <= range[1]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceTier {
    pub range: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_cost_per_token: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_token: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_cost_per_reasoning_token: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_input_token_cost: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explicit_cache_read_input_token_cost: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_input_token_cost: Option<f64>,
}

/// Per-token rates that apply to one request.
struct Rates {
    input: f64,
    output: f64,
    reasoning: f64,
    cache_read: f64,
    cache_write: f64,
    /// `None` when the model publishes no separate 1h cache-write price.
    cache_write_1h: Option<f64>,
}

/// The rate of the highest breakpoint the prompt is over, else the base rate.
/// `above` is in ascending threshold order.
fn rate_over(prompt_tokens: u64, base: Option<f64>, above: &[(u64, Option<f64>)]) -> Option<f64> {
    above
        .iter()
        .rev()
        .find_map(|&(threshold, rate)| rate.filter(|_| prompt_tokens > threshold))
        .or(base)
}

impl ModelPricing {
    /// Whether this entry prices anything at all. LiteLLM carries many entries
    /// that only describe capabilities, and those are dropped from the vendored
    /// snapshot.
    #[allow(dead_code)] // Used by the gen_pricing_snapshot tool and tests
    pub fn has_any_pricing(&self) -> bool {
        self.input_cost_per_token.is_some()
            || self.output_cost_per_token.is_some()
            || self.cache_read_input_token_cost.is_some()
            || self.cache_creation_input_token_cost.is_some()
            || self.cache_creation_input_token_cost_above_1hr.is_some()
            || self.output_cost_per_reasoning_token.is_some()
            || self.tiered_pricing.is_some()
            || self
                .search_context_cost_per_query
                .as_ref()
                .and_then(SearchContextCost::per_query_cost)
                .is_some()
    }

    /// Builds the row in force from each `scheduled_pricing` date. LiteLLM
    /// applies these against the current time and leaves the row's own prices
    /// as they were; here each entry is priced by its own time.
    fn apply_schedule(&mut self) {
        let Some(serde_json::Value::Array(changes)) = &self.scheduled_pricing else {
            return;
        };
        let mut changes: Vec<_> = changes
            .iter()
            .filter_map(|change| {
                let change = change.as_object()?;
                let date = change.get("effective_at")?.as_str()?;
                Some((DateTime::parse_from_rfc3339(date).ok()?.to_utc(), change))
            })
            .collect();
        changes.sort_by_key(|&(from, _)| from);

        let mut base = self.clone();
        base.scheduled_pricing = None;
        let Ok(serde_json::Value::Object(mut row)) = serde_json::to_value(base) else {
            return;
        };
        let mut dated = Vec::with_capacity(changes.len());
        for (from, change) in changes {
            let mut changed = row.clone();
            changed.extend(change.clone());
            changed.remove("scheduled_pricing");
            // A change with an unreadable rate is skipped, not carried forward.
            let value = serde_json::Value::Object(changed.clone());
            if let Ok(pricing) = serde_json::from_value(value) {
                dated.push((from, pricing));
                row = changed;
            }
        }
        self.dated = dated;
    }

    /// The row in force at `when`, with the scheduled changes due by then.
    fn at(&self, when: DateTime<Utc>) -> &ModelPricing {
        self.dated
            .iter()
            .rev()
            .find(|(from, _)| *from <= when)
            .map_or(self, |(_, pricing)| pricing)
    }

    /// Rates for a request whose prompt (input, cache reads and cache writes) is
    /// `prompt_tokens` long. An unpublished cache rate means no discount, so it
    /// bills as input.
    fn rates(&self, prompt_tokens: u64) -> Rates {
        // The last tier also covers prompts past its end.
        let tier = self.tiered_pricing.as_ref().and_then(|tiers| {
            tiers
                .iter()
                .find(|t| prompt_tokens as f64 <= t.range[1])
                .or(tiers.last())
        });
        let (input, output, reasoning, cache_read, cache_write, cache_write_1h) = match tier {
            Some(t) => (
                t.input_cost_per_token,
                t.output_cost_per_token,
                t.output_cost_per_reasoning_token
                    .or(self.output_cost_per_reasoning_token),
                t.explicit_cache_read_input_token_cost
                    .or(t.cache_read_input_token_cost),
                t.cache_creation_input_token_cost,
                None,
            ),
            None => {
                let over =
                    |base, above: &[(u64, Option<f64>)]| rate_over(prompt_tokens, base, above);
                (
                    over(
                        self.input_cost_per_token,
                        &[
                            (100_000, self.input_cost_per_token_above_100k_tokens),
                            (128_000, self.input_cost_per_token_above_128k_tokens),
                            (200_000, self.input_cost_per_token_above_200k_tokens),
                            (256_000, self.input_cost_per_token_above_256k_tokens),
                            (272_000, self.input_cost_per_token_above_272k_tokens),
                            (512_000, self.input_cost_per_token_above_512k_tokens),
                        ],
                    ),
                    over(
                        self.output_cost_per_token,
                        &[
                            (100_000, self.output_cost_per_token_above_100k_tokens),
                            (128_000, self.output_cost_per_token_above_128k_tokens),
                            (200_000, self.output_cost_per_token_above_200k_tokens),
                            (256_000, self.output_cost_per_token_above_256k_tokens),
                            (272_000, self.output_cost_per_token_above_272k_tokens),
                            (512_000, self.output_cost_per_token_above_512k_tokens),
                        ],
                    ),
                    self.output_cost_per_reasoning_token,
                    self.explicit_cache_read_input_token_cost.or_else(|| {
                        over(
                            self.cache_read_input_token_cost,
                            &[
                                (100_000, self.cache_read_input_token_cost_above_100k_tokens),
                                (200_000, self.cache_read_input_token_cost_above_200k_tokens),
                                (272_000, self.cache_read_input_token_cost_above_272k_tokens),
                                (512_000, self.cache_read_input_token_cost_above_512k_tokens),
                            ],
                        )
                    }),
                    over(
                        self.cache_creation_input_token_cost,
                        &[
                            (100_000, self.cache_creation_input_token_cost_above_100k_tokens),
                            (200_000, self.cache_creation_input_token_cost_above_200k_tokens),
                            (272_000, self.cache_creation_input_token_cost_above_272k_tokens),
                        ],
                    ),
                    self.cache_creation_input_token_cost_above_1hr
                        .and_then(|base| {
                            over(
                                Some(base),
                                &[
                                    (
                                        100_000,
                                        self.cache_creation_input_token_cost_above_1hr_above_100k_tokens,
                                    ),
                                    (
                                        200_000,
                                        self.cache_creation_input_token_cost_above_1hr_above_200k_tokens,
                                    ),
                                ],
                            )
                        }),
                )
            }
        };
        let input = input.unwrap_or(0.0);
        let output = output.unwrap_or(0.0);
        Rates {
            input,
            output,
            reasoning: reasoning.unwrap_or(output),
            cache_read: cache_read.unwrap_or(input),
            cache_write: cache_write.unwrap_or(input),
            cache_write_1h,
        }
    }
}

/// Keeps the `tiered_pricing` elements that price by prompt length. Other
/// entries reuse the key for other shapes (`max_results_range`), and none of
/// them may fail the whole table.
fn deserialize_price_tiers<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<Vec<PriceTier>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let serde_json::Value::Array(elements) = serde_json::Value::deserialize(deserializer)? else {
        return Ok(None);
    };
    let mut tiers: Vec<PriceTier> = elements
        .into_iter()
        .filter_map(|element| serde_json::from_value(element).ok())
        .collect();
    tiers.sort_by(|a, b| a.range[0].total_cmp(&b.range[0]));
    Ok((!tiers.is_empty()).then_some(tiers))
}

/// Keeps only the numeric members of a LiteLLM map. `provider_specific_entry`
/// mixes rate multipliers with provider metadata such as
/// `{"bedrock_invocation_schema": "titan_v2"}`.
fn deserialize_numeric_map<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<HashMap<String, f64>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw: Option<HashMap<String, serde_json::Value>> = Option::deserialize(deserializer)?;
    Ok(raw.map(|m| {
        m.into_iter()
            .filter_map(|(k, v)| v.as_f64().map(|f| (k, f)))
            .collect()
    }))
}

/// Cached pricing data
#[derive(Debug, Serialize, Deserialize)]
pub struct PricingCache {
    /// Unix timestamp when the cache was fetched
    pub fetched_at: i64,
    /// `PRICING_CACHE_VERSION` of the build that wrote the cache
    #[serde(default)]
    pub version: u32,
    /// Model pricing data
    pub models: HashMap<String, ModelPricing>,
}

impl PricingCache {
    /// Check if the cache has expired
    pub fn is_expired(&self) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.version != PRICING_CACHE_VERSION || now - self.fetched_at > CACHE_TTL_SECS
    }
}

/// Vendors listed only under their own prefix, with the family that is theirs:
/// Alibaba, for one, also resells other vendors' models under `dashscope/`.
const VENDOR_PREFIXES: [(&str, &str); 6] = [
    ("gemini/", ""),
    ("xai/", "grok"),
    ("dashscope/", "qwen"),
    ("zai/", "glm"),
    ("moonshot/", "kimi"),
    ("minimax/", "minimax"),
];

/// LiteLLM lacks many variants of these vendors' models (`glm-5.3-flashx`), and
/// a variant often costs more than the base model, so only full names match.
const FULL_NAME_VENDORS: [&str; 3] = ["zai/", "moonshot/", "minimax/"];

/// Model name behind a table key, or `None` for a third-party listing.
pub fn first_party_name(key: &str) -> Option<&str> {
    let name = VENDOR_PREFIXES
        .iter()
        .find_map(|(prefix, family)| {
            key.strip_prefix(prefix).filter(|name| {
                name.get(..family.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(family))
            })
        })
        .unwrap_or(key);
    (!name.contains('/')).then_some(name)
}

/// LiteLLM deletes retired models, which would reprice their old usage at $0.
/// Fills them back in from `previous`. An entry still listed only regains its
/// `fast` multiplier: other removed rates can be real price cuts.
pub fn restore_retired(
    models: &mut HashMap<String, ModelPricing>,
    previous: HashMap<String, ModelPricing>,
) {
    let is_rate = |rate: Option<f64>| rate.is_some_and(|r| r > 0.0);
    for (key, old) in previous {
        if let Some(current) = models.get_mut(&key) {
            if let Some(&fast) = old
                .provider_specific_entry
                .iter()
                .find_map(|m| m.get("fast"))
            {
                current
                    .provider_specific_entry
                    .get_or_insert_with(HashMap::new)
                    .entry("fast".to_string())
                    .or_insert(fast);
            }
        } else if first_party_name(&key).is_some()
            && (old.tiered_pricing.is_some()
                || is_rate(old.input_cost_per_token) && is_rate(old.output_cost_per_token))
        {
            models.insert(key, old);
        }
    }
}

/// Cached input prices from docs.z.ai, which LiteLLM lacks for the GLM-4.5 models,
/// each after the input price it goes with.
const GLM_4_5_CACHE_READ: [(&str, f64, f64); 5] = [
    ("zai/glm-4.5", 6e-7, 1.1e-7),
    ("zai/glm-4.5-air", 2e-7, 3e-8),
    ("zai/glm-4.5-airx", 1.1e-6, 2.2e-7),
    ("zai/glm-4.5-x", 2.2e-6, 4.5e-7),
    ("zai/glm-4.5v", 6e-7, 1.1e-7),
];

/// Adds them until LiteLLM lists its own or changes the input price.
fn add_glm_4_5_cache_read(models: &mut HashMap<String, ModelPricing>) {
    for (key, input, cache_read) in GLM_4_5_CACHE_READ {
        if let Some(row) = models
            .get_mut(key)
            .filter(|row| row.input_cost_per_token == Some(input))
        {
            row.cache_read_input_token_cost.get_or_insert(cache_read);
        }
    }
}

/// LiteLLM lists names such as `gpt-sol-latest` only as a pointer to the model
/// they stand for. Gives them that model's prices.
pub fn resolve_aliases(models: &mut HashMap<String, ModelPricing>) {
    let resolved: Vec<_> = models
        .iter()
        .filter_map(|(name, row)| {
            let target = models.get(row.alias_of.as_ref()?)?;
            Some((name.clone(), target.clone()))
        })
        .collect();
    models.extend(resolved);
}

/// Size of the single prompt behind an entry, which long-prompt rates are judged
/// on. Copilot spreads session totals over messages and Grok records a whole
/// turn, so theirs is unknown and reads as short.
fn prompt_tokens(entry: &UsageEntry) -> u64 {
    if matches!(entry.source.as_deref(), Some("copilot" | "grok")) {
        return 0;
    }
    entry
        .input_tokens
        .saturating_add(entry.cache_read_tokens)
        .saturating_add(entry.cache_creation_tokens)
}

/// Token rate multiplier for how the request was served: its speed times its
/// inference region. Unknown rates bill at 1x.
fn rate_multiplier(entry: &UsageEntry, litellm: Option<&ModelPricing>) -> f64 {
    let Some(pricing) = litellm else {
        return 1.0;
    };
    let region = if entry.price_modifiers.us_only {
        provider_multiplier(pricing, "us").unwrap_or(1.0)
    } else {
        1.0
    };
    speed_multiplier(entry, pricing) * region
}

fn provider_multiplier(pricing: &ModelPricing, mode: &str) -> Option<f64> {
    pricing
        .provider_specific_entry
        .as_ref()
        .and_then(|m| m.get(mode))
        .copied()
}

/// Claude entries carry their Fast multiplier in `provider_specific_entry.fast`;
/// OpenAI ones publish a rate per service tier instead. Other providers' tier
/// rates mean something else.
fn speed_multiplier(entry: &UsageEntry, pricing: &ModelPricing) -> f64 {
    let tier_rate = match entry.price_modifiers.speed {
        Speed::Standard => return 1.0,
        Speed::Fast => {
            if let Some(multiplier) = provider_multiplier(pricing, "fast") {
                return multiplier;
            }
            pricing.input_cost_per_token_priority
        }
        Speed::Flex => pricing.input_cost_per_token_flex,
        Speed::Ultrafast => pricing.input_cost_per_token_ultrafast,
    };
    let openai = entry.provider.as_deref().is_none_or(|p| p == "openai");
    match (tier_rate, pricing.input_cost_per_token) {
        (Some(tier), Some(standard)) if openai && standard > 0.0 => tier / standard,
        _ => 1.0,
    }
}

/// Custom pricing configuration from ~/.toktrack/pricing.toml
/// All costs are in $/1M tokens (converted to per-token internally)
#[derive(Debug, Deserialize)]
struct CustomPricingConfig {
    models: Option<HashMap<String, CustomModelPricing>>,
    global: Option<GlobalPricing>,
}

#[derive(Debug, Deserialize)]
struct CustomModelPricing {
    input: Option<f64>,
    output: Option<f64>,
    cache_creation: Option<f64>,
    cache_read: Option<f64>,
    cache_creation_5m: Option<f64>,
    cache_creation_1h: Option<f64>,
    // Tiered pricing (above 200k tokens)
    input_above_200k: Option<f64>,
    output_above_200k: Option<f64>,
    cache_read_above_200k: Option<f64>,
    cache_creation_above_200k: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct GlobalPricing {
    web_search_per_request: Option<f64>,
    /// Optional per-request web fetch cost. No LiteLLM source exists, so web fetch
    /// is priced only when the user sets this.
    web_fetch_per_request: Option<f64>,
}

/// Pricing service for calculating token costs
pub struct PricingService {
    cache: PricingCache,
    #[allow(dead_code)]
    cache_path: PathBuf,
    custom: Option<CustomPricingConfig>,
    /// Table key found by the substring scan for each model name (`None`: no
    /// match). The scan walks the whole table and costs are computed per entry,
    /// so each name is scanned only once.
    scanned_keys: Mutex<HashMap<String, Option<String>>>,
}

impl PricingService {
    /// Create a new PricingService, loading from cache or fetching fresh data
    pub fn new() -> Result<Self> {
        let cache_path = Self::default_cache_path()?;
        Self::with_cache_path(cache_path)
    }

    /// Create a new PricingService with a custom cache path
    pub fn with_cache_path(cache_path: PathBuf) -> Result<Self> {
        let cache = Self::load_or_fetch_cache(&cache_path)?;
        let custom = Self::load_custom_pricing();
        Ok(Self::from_parts(cache, cache_path, custom))
    }

    fn from_parts(
        mut cache: PricingCache,
        cache_path: PathBuf,
        custom: Option<CustomPricingConfig>,
    ) -> Self {
        cache
            .models
            .values_mut()
            .for_each(ModelPricing::apply_schedule);
        Self {
            cache,
            cache_path,
            custom,
            scanned_keys: Mutex::default(),
        }
    }

    /// Create a PricingService, preferring cache but refreshing if expired or corrupt.
    /// Falls back to the vendored snapshot when the cache is unreadable and the
    /// network is unavailable, so it returns None only if the home dir can't be found.
    pub fn from_cache_only() -> Option<Self> {
        Self::with_cache_path(Self::default_cache_path().ok()?).ok()
    }

    /// Cache-only constructor with custom path (for testing)
    #[allow(dead_code)]
    pub fn from_cache_only_with_path(cache_path: &PathBuf) -> Option<Self> {
        let cache = Self::load_cache(cache_path).ok()?;
        Some(Self::from_parts(cache, cache_path.clone(), None))
    }

    /// Get the default cache path (~/.toktrack/pricing.json)
    fn default_cache_path() -> Result<PathBuf> {
        let home = directories::UserDirs::new()
            .ok_or_else(|| ToktrackError::Pricing("Failed to get home directory".into()))?
            .home_dir()
            .to_path_buf();
        Ok(home.join(".toktrack").join("pricing.json"))
    }

    /// Load custom pricing from TOKTRACK_PRICING_FILE env var or ~/.toktrack/pricing.toml
    fn load_custom_pricing() -> Option<CustomPricingConfig> {
        let path = if let Ok(env_path) = std::env::var("TOKTRACK_PRICING_FILE") {
            PathBuf::from(env_path)
        } else {
            let home = directories::UserDirs::new()?.home_dir().to_path_buf();
            home.join(".toktrack").join("pricing.toml")
        };
        let content = fs::read_to_string(&path).ok()?;
        match toml::from_str::<CustomPricingConfig>(&content) {
            Ok(config) => Some(config),
            Err(e) => {
                eprintln!(
                    "[toktrack] Warning: Failed to parse {}: {}",
                    path.display(),
                    e
                );
                None
            }
        }
    }

    /// Load custom pricing from a specific path (for testing)
    #[allow(dead_code)]
    fn with_custom_pricing(mut self, custom: Option<CustomPricingConfig>) -> Self {
        self.custom = custom;
        self
    }

    /// Get custom model pricing as ModelPricing (converting $/1M to $/token)
    fn get_custom_pricing(&self, model: &str, source: Option<&str>) -> Option<ModelPricing> {
        let custom = self.custom.as_ref()?;
        let models = custom.models.as_ref()?;
        let custom_model = models.get(model)?;

        let to_per_token = |v: Option<f64>| v.map(|x| x / 1_000_000.0);
        // A cache rate the user left out is free, unlike an unpublished one. Codex
        // logs cache writes as part of its input, so there they bill as input.
        let codex = source.is_some_and(|s| s.split('@').next() == Some("codex"));

        Some(ModelPricing {
            input_cost_per_token: to_per_token(custom_model.input),
            output_cost_per_token: to_per_token(custom_model.output),
            cache_creation_input_token_cost: to_per_token(
                custom_model.cache_creation.or((!codex).then_some(0.0)),
            ),
            cache_read_input_token_cost: to_per_token(custom_model.cache_read.or(Some(0.0))),
            cache_creation_5m_token_cost: to_per_token(custom_model.cache_creation_5m),
            cache_creation_1h_token_cost: to_per_token(custom_model.cache_creation_1h),
            input_cost_per_token_above_200k_tokens: to_per_token(custom_model.input_above_200k),
            output_cost_per_token_above_200k_tokens: to_per_token(custom_model.output_above_200k),
            cache_read_input_token_cost_above_200k_tokens: to_per_token(
                custom_model.cache_read_above_200k,
            ),
            cache_creation_input_token_cost_above_200k_tokens: to_per_token(
                custom_model.cache_creation_above_200k,
            ),
            ..Default::default()
        })
    }

    /// Vendored snapshot as a `PricingCache`. `fetched_at = 0` marks it stale so
    /// it is refreshed from the network at the next opportunity.
    fn snapshot_cache() -> PricingCache {
        let mut models: HashMap<String, ModelPricing> = serde_json::from_str(PRICING_SNAPSHOT_JSON)
            .unwrap_or_else(|e| {
                eprintln!("[toktrack] BUG: bundled pricing snapshot failed to parse: {e}");
                HashMap::new()
            });
        add_glm_4_5_cache_read(&mut models);
        PricingCache {
            fetched_at: 0,
            version: PRICING_CACHE_VERSION,
            models,
        }
    }

    /// Load cache from disk or fetch fresh data
    fn load_or_fetch_cache(cache_path: &PathBuf) -> Result<PricingCache> {
        let stale = match Self::load_cache(cache_path) {
            Ok(cache) if !cache.is_expired() => return Ok(cache),
            loaded => loaded.ok(),
        };
        match Self::fetch_pricing() {
            Ok(fresh) => {
                let _ = Self::save_cache(cache_path, &fresh);
                Ok(fresh)
            }
            Err(_) => Ok(Self::offline_cache(stale)),
        }
    }

    /// Table to price with when the fetch failed. Its costs are cached per day, so
    /// another version's table only adds models the snapshot does not have.
    fn offline_cache(stale: Option<PricingCache>) -> PricingCache {
        match stale {
            Some(mut cache) if cache.version == PRICING_CACHE_VERSION => {
                Self::restore_from_snapshot(&mut cache.models);
                cache
            }
            Some(other) => {
                let mut cache = Self::snapshot_cache();
                for (key, pricing) in other.models {
                    cache.models.entry(key).or_insert(pricing);
                }
                cache
            }
            None => {
                eprintln!(
                    "[toktrack] Warning: no usable cached pricing and fetch failed; \
                     using bundled offline snapshot (costs may be stale)"
                );
                Self::snapshot_cache()
            }
        }
    }

    fn restore_from_snapshot(models: &mut HashMap<String, ModelPricing>) {
        restore_retired(models, Self::snapshot_cache().models);
    }

    /// Load cache from disk
    fn load_cache(cache_path: &PathBuf) -> Result<PricingCache> {
        let content = fs::read_to_string(cache_path)?;
        let cache: PricingCache = serde_json::from_str(&content)
            .map_err(|e| ToktrackError::Pricing(format!("Invalid cache format: {}", e)))?;
        Ok(cache)
    }

    /// Save cache to disk
    fn save_cache(cache_path: &PathBuf, cache: &PricingCache) -> Result<()> {
        if let Some(parent) = cache_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(cache)
            .map_err(|e| ToktrackError::Pricing(format!("Serialization failed: {}", e)))?;
        fs::write(cache_path, content)?;
        Ok(())
    }

    /// Fetch pricing data from LiteLLM
    fn fetch_pricing() -> std::result::Result<PricingCache, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(REQUEST_TIMEOUT_SECS))
            .build()
            .map_err(|e| format!("HTTP client error: {}", e))?;

        let response = client
            .get(LITELLM_PRICING_URL)
            .send()
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        let models = response
            .json()
            .map_err(|e| format!("JSON parse error: {}", e))?;
        Ok(Self::downloaded_cache(models))
    }

    /// Completes a table as LiteLLM publishes it.
    fn downloaded_cache(mut models: HashMap<String, ModelPricing>) -> PricingCache {
        Self::restore_from_snapshot(&mut models);
        add_glm_4_5_cache_read(&mut models);
        resolve_aliases(&mut models);

        let fetched_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        PricingCache {
            fetched_at,
            version: PRICING_CACHE_VERSION,
            models,
        }
    }

    /// Get cost, using pre-calculated cost_usd if available (auto mode)
    #[allow(dead_code)]
    pub fn get_or_calculate_cost(&self, entry: &UsageEntry) -> f64 {
        if let Some(cost) = entry.cost_usd {
            return cost;
        }
        self.calculate_cost(entry)
    }

    /// Calculate cost from tokens (always calculates, ignores cost_usd)
    pub fn calculate_cost(&self, entry: &UsageEntry) -> f64 {
        let model = match &entry.model {
            Some(m) => m,
            None => return 0.0,
        };

        let custom = self.get_custom_pricing(model, entry.source.as_deref());
        let litellm = self.get_pricing(model).map(|p| p.at(entry.timestamp));

        let pricing = match (&custom, litellm) {
            (Some(c), _) => c,
            (None, Some(l)) => l,
            (None, None) => return 0.0,
        };

        let rates = pricing.rates(prompt_tokens(entry));
        let input = entry.input_tokens as f64 * rates.input;
        // A thinking price above the output price covers the whole reply: Alibaba
        // lists it as "chain-of-thought + response".
        let output_rate = if entry.reasoning_tokens > 0 {
            rates.output.max(rates.reasoning)
        } else {
            rates.output
        };
        let output = entry.output_tokens as f64 * output_rate;
        let cache_read = entry.cache_read_tokens as f64 * rates.cache_read;

        // Cache creation: use TTL-aware pricing only when the entry carries a TTL
        // breakdown. Two shapes provide it — the user's own `cache_creation_5m`/
        // `cache_creation_1h` overrides, and LiteLLM's `_above_1hr` keys — and the
        // user's override wins.
        let has_custom_ttl_pricing = pricing.cache_creation_5m_token_cost.is_some()
            || pricing.cache_creation_1h_token_cost.is_some();
        let has_ttl_tokens =
            entry.cache_creation_5m_tokens > 0 || entry.cache_creation_1h_tokens > 0;
        let split = |rate_5m: f64, rate_1h: f64| {
            entry.cache_creation_5m_tokens as f64 * rate_5m
                + entry.cache_creation_1h_tokens as f64 * rate_1h
        };

        let cache_creation = match rates.cache_write_1h {
            _ if has_custom_ttl_pricing && has_ttl_tokens => split(
                pricing
                    .cache_creation_5m_token_cost
                    .unwrap_or(rates.cache_write),
                pricing
                    .cache_creation_1h_token_cost
                    .unwrap_or(rates.cache_write),
            ),
            Some(rate_1h) if has_ttl_tokens => split(rates.cache_write, rate_1h),
            _ => entry.cache_creation_tokens as f64 * rates.cache_write,
        };

        // Claude folds thinking into output and reports reasoning_tokens=0.
        let reasoning = entry.reasoning_tokens as f64 * rates.reasoning;

        let web_search_cost = self.get_web_search_cost(entry, pricing);
        let web_fetch_cost = self.get_web_fetch_cost(entry);

        // Speed and region multiply the token rates; per-request tool charges are
        // flat. Custom pricing has no way to express a multiplier, so it comes from
        // LiteLLM either way: overriding a base rate must not drop it.
        let token_cost = (input + output + cache_read + cache_creation + reasoning)
            * rate_multiplier(entry, litellm);

        token_cost + web_search_cost + web_fetch_cost
    }

    /// Web fetch cost. No LiteLLM source exists, so this is priced only via the
    /// custom `global.web_fetch_per_request` override (else 0).
    fn get_web_fetch_cost(&self, entry: &UsageEntry) -> f64 {
        if entry.web_fetch_requests == 0 {
            return 0.0;
        }
        let cost_per_request = self
            .custom
            .as_ref()
            .and_then(|c| c.global.as_ref())
            .and_then(|g| g.web_fetch_per_request)
            .unwrap_or(0.0);
        entry.web_fetch_requests as f64 * cost_per_request
    }

    /// Get web search cost per request (custom global override > pricing per model)
    fn get_web_search_cost(&self, entry: &UsageEntry, pricing: &ModelPricing) -> f64 {
        if entry.web_search_requests == 0 {
            return 0.0;
        }
        let cost_per_request = self
            .custom
            .as_ref()
            .and_then(|c| c.global.as_ref())
            .and_then(|g| g.web_search_per_request)
            .or_else(|| {
                pricing
                    .search_context_cost_per_query
                    .as_ref()
                    .and_then(SearchContextCost::per_query_cost)
            })
            .unwrap_or(0.0);
        entry.web_search_requests as f64 * cost_per_request
    }

    /// Get pricing for a model (exact → normalized → fuzzy substring)
    pub fn get_pricing(&self, model: &str) -> Option<&ModelPricing> {
        if let Some(pricing) = self.cache.models.get(model) {
            return Some(pricing);
        }

        let normalized = super::normalize_model_name(model);
        if normalized != model {
            if let Some(pricing) = self.cache.models.get(&normalized) {
                return Some(pricing);
            }
        }

        let mut scanned = self
            .scanned_keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !scanned.contains_key(model) {
            let key = self.scan_for_key(model, &normalized);
            scanned.insert(model.to_string(), key.cloned());
        }
        self.cache.models.get(scanned.get(model)?.as_ref()?)
    }

    /// Longest table key contained in the model name.
    fn scan_for_key(&self, model: &str, normalized: &str) -> Option<&String> {
        let lower = normalized.to_lowercase();
        // Table keys keep their dots (`gpt-5.5`), so match the name as written too.
        // There a following digit rejects the match: `fable-5-20260101` is not `fable-5-2`.
        let written = model.to_lowercase();
        // Ranked by (matched name length, shorter raw key) so the longest match
        // wins and, on a tie, the unprefixed key beats its prefixed twin.
        let mut best: Option<((usize, std::cmp::Reverse<usize>), &String)> = None;
        for (key, pricing) in &self.cache.models {
            let key_lower = key.to_lowercase();
            // Third-party listings (azure/, openrouter/, etc.) are skipped.
            let Some(name) = first_party_name(&key_lower) else {
                continue;
            };
            let rank = (name.len(), std::cmp::Reverse(key.len()));
            let found = if FULL_NAME_VENDORS.iter().any(|v| key_lower.starts_with(v)) {
                // These vendors discount cached input, which is most of what an agent
                // uses. Without that price the cost would be far off.
                pricing.cache_read_input_token_cost.is_some()
                    && lower.rsplit('/').next() == Some(&super::normalize_model_name(name))
            } else {
                lower.contains(name)
                    || written.match_indices(name).any(|(at, _)| {
                        !written[at + name.len()..].starts_with(|c: char| c.is_ascii_digit())
                    })
            };
            if !name.is_empty() && found && best.is_none_or(|(r, _)| rank > r) {
                best = Some((rank, key));
            }
        }
        best.map(|(_, key)| key)
    }

    /// Force refresh pricing data
    #[allow(dead_code)]
    pub fn refresh(&mut self) -> Result<()> {
        let cache = Self::fetch_pricing()
            .map_err(|e| ToktrackError::Pricing(format!("Refresh failed: {}", e)))?;
        let _ = Self::save_cache(&self.cache_path, &cache);
        let cache_path = std::mem::take(&mut self.cache_path);
        *self = Self::from_parts(cache, cache_path, self.custom.take());
        Ok(())
    }

    /// Get the number of models in the cache
    #[allow(dead_code)]
    pub fn model_count(&self) -> usize {
        self.cache.models.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PriceModifiers;
    use chrono::Utc;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tempfile::TempDir;

    fn make_entry(
        model: Option<&str>,
        input: u64,
        output: u64,
        cache_read: u64,
        cache_creation: u64,
        cost_usd: Option<f64>,
    ) -> UsageEntry {
        UsageEntry {
            price_modifiers: Default::default(),
            timestamp: Utc::now(),
            model: model.map(String::from),
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: cache_read,
            cache_creation_tokens: cache_creation,
            reasoning_tokens: 0,
            cache_creation_5m_tokens: 0,
            cache_creation_1h_tokens: 0,
            web_search_requests: 0,
            web_fetch_requests: 0,
            reported_total_tokens: None,
            cost_usd,
            message_id: None,
            request_id: None,
            source: None,
            provider: None,
            project: None,
        }
    }

    fn create_mock_cache(cache_path: &std::path::Path) {
        let mut models = HashMap::new();
        models.insert(
            "claude-sonnet-4".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.000003),
                output_cost_per_token: Some(0.000015),
                cache_read_input_token_cost: Some(0.0000003),
                cache_creation_input_token_cost: Some(0.00000375),
                ..Default::default()
            },
        );
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let cache = PricingCache {
            fetched_at: now,
            version: PRICING_CACHE_VERSION,
            models,
        };
        let content = serde_json::to_string_pretty(&cache).unwrap();
        fs::create_dir_all(cache_path.parent().unwrap()).unwrap();
        fs::write(cache_path, content).unwrap();
    }

    #[test]
    fn test_dotted_key_matches_prefixed_and_suffixed_names() {
        let service = service_with_input_rates(&[("gpt-5", 1.0), ("gpt-5.5", 5.0)]);
        for name in ["openai/gpt-5.5", "gpt-5.5-high", "OpenAI/GPT-5.5"] {
            assert_eq!(input_rate(&service, name), Some(5.0), "{name}");
        }
    }

    #[test]
    fn test_repeated_lookups_scan_the_table_once_per_name() {
        let service = service_with_input_rates(&[("gpt-5.5", 5.0)]);
        for _ in 0..2 {
            assert_eq!(input_rate(&service, "openai/gpt-5.5"), Some(5.0));
            assert_eq!(input_rate(&service, "local-model"), None);
        }
        let scanned = service.scanned_keys.lock().unwrap();
        assert_eq!(scanned.len(), 2);
        assert_eq!(scanned["openai/gpt-5.5"].as_deref(), Some("gpt-5.5"));
        assert_eq!(scanned["local-model"], None);
    }

    #[test]
    fn test_date_suffix_is_not_read_as_a_minor_version() {
        let service =
            service_with_input_rates(&[("claude-fable-5", 10.0), ("claude-fable-5-2", 8.0)]);
        assert_eq!(
            input_rate(&service, "anthropic/claude-fable-5-20260101"),
            Some(10.0)
        );
    }

    fn create_test_service() -> (PricingService, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");

        let mut models = HashMap::new();
        models.insert(
            "claude-sonnet-4".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.000003),         // $3 per 1M tokens
                output_cost_per_token: Some(0.000015),        // $15 per 1M tokens
                cache_read_input_token_cost: Some(0.0000003), // $0.30 per 1M tokens
                cache_creation_input_token_cost: Some(0.00000375), // $3.75 per 1M tokens
                ..Default::default()
            },
        );
        models.insert(
            "claude-opus-4".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.000015),  // $15 per 1M tokens
                output_cost_per_token: Some(0.000075), // $75 per 1M tokens
                cache_read_input_token_cost: Some(0.0000015), // $1.50 per 1M tokens
                cache_creation_input_token_cost: Some(0.00001875), // $18.75 per 1M tokens
                ..Default::default()
            },
        );
        models.insert(
            "claude-opus-4-6".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.000015),  // $15 per 1M tokens
                output_cost_per_token: Some(0.000075), // $75 per 1M tokens
                cache_read_input_token_cost: Some(0.0000015), // $1.50 per 1M tokens
                cache_creation_input_token_cost: Some(0.00001875), // $18.75 per 1M tokens
                input_cost_per_token_above_200k_tokens: Some(0.00003), // $30 per 1M tokens
                output_cost_per_token_above_200k_tokens: Some(0.00015), // $150 per 1M tokens
                cache_read_input_token_cost_above_200k_tokens: Some(0.000003), // $3 per 1M tokens
                cache_creation_input_token_cost_above_200k_tokens: Some(0.0000375), // $37.50 per 1M tokens
                ..Default::default()
            },
        );
        models.insert(
            "claude-opus-5".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.000005),         // $5 per 1M tokens
                output_cost_per_token: Some(0.000025),        // $25 per 1M tokens
                cache_read_input_token_cost: Some(0.0000005), // $0.50 per 1M tokens
                cache_creation_input_token_cost: Some(0.00000625), // $6.25 per 1M tokens (5m)
                cache_creation_input_token_cost_above_1hr: Some(0.00001), // $10 per 1M tokens (1h)
                provider_specific_entry: Some(HashMap::from([
                    ("fast".to_string(), 2.0),
                    ("us".to_string(), 1.1),
                ])),
                search_context_cost_per_query: Some(SearchContextCost {
                    search_context_size_low: Some(0.01),
                    search_context_size_medium: Some(0.01),
                    search_context_size_high: Some(0.01),
                }),
                ..Default::default()
            },
        );
        models.insert(
            "claude-sonnet-4-5".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.000003),
                output_cost_per_token: Some(0.000015),
                cache_read_input_token_cost: Some(0.0000003),
                cache_creation_input_token_cost: Some(0.00000375), // $3.75 per 1M (5m)
                cache_creation_input_token_cost_above_1hr: Some(0.000006), // $6 per 1M (1h)
                cache_creation_input_token_cost_above_1hr_above_200k_tokens: Some(0.000012), // $12 per 1M
                ..Default::default()
            },
        );

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        let cache = PricingCache {
            fetched_at: now,
            version: PRICING_CACHE_VERSION,
            models,
        };

        let content = serde_json::to_string_pretty(&cache).unwrap();
        fs::create_dir_all(cache_path.parent().unwrap()).unwrap();
        fs::write(&cache_path, content).unwrap();

        let service = PricingService::with_cache_path(cache_path).unwrap();
        (service, temp_dir)
    }

    #[test]
    fn test_returns_existing_cost_usd_when_present() {
        let (service, _temp) = create_test_service();
        let entry = make_entry(Some("claude-sonnet-4"), 1000, 500, 0, 0, Some(0.05));

        let cost = service.get_or_calculate_cost(&entry);

        assert!((cost - 0.05).abs() < f64::EPSILON);
    }

    #[test]
    fn test_calculates_when_cost_usd_is_none() {
        let (service, _temp) = create_test_service();
        // Using claude-sonnet-4: $3/$15 per 1M tokens
        // 1000 input * 0.000003 + 500 output * 0.000015 = 0.003 + 0.0075 = 0.0105
        let entry = make_entry(Some("claude-sonnet-4"), 1000, 500, 0, 0, None);

        let cost = service.get_or_calculate_cost(&entry);

        assert!(
            (cost - 0.0105).abs() < 1e-10,
            "Expected 0.0105, got {}",
            cost
        );
    }

    #[test]
    fn test_calculate_cost_basic() {
        let (service, _temp) = create_test_service();
        // claude-sonnet-4: input=$3/1M, output=$15/1M
        // 1000 input * $0.000003 = $0.003
        // 500 output * $0.000015 = $0.0075
        // Total: $0.0105
        let entry = make_entry(Some("claude-sonnet-4"), 1000, 500, 0, 0, None);

        let cost = service.calculate_cost(&entry);

        assert!(
            (cost - 0.0105).abs() < 1e-10,
            "Expected 0.0105, got {}",
            cost
        );
    }

    #[test]
    fn test_calculate_cost_with_cache_tokens() {
        let (service, _temp) = create_test_service();
        // claude-sonnet-4:
        // - input=$3/1M, output=$15/1M
        // - cache_read=$0.30/1M, cache_creation=$3.75/1M
        //
        // Entry: input=1000, output=500, cache_read=200, cache_creation=100
        // input_tokens is already non-cached (cache tokens are separate fields)
        //
        // Cost = (1000 * 0.000003) + (200 * 0.0000003) + (100 * 0.00000375) + (500 * 0.000015)
        //      = 0.003 + 0.00006 + 0.000375 + 0.0075
        //      = 0.010935
        let entry = make_entry(Some("claude-sonnet-4"), 1000, 500, 200, 100, None);

        let cost = service.calculate_cost(&entry);

        assert!(
            (cost - 0.010935).abs() < 1e-10,
            "Expected 0.010935, got {}",
            cost
        );
    }

    #[test]
    fn test_calculate_cost_unknown_model_returns_zero() {
        let (service, _temp) = create_test_service();
        let entry = make_entry(Some("unknown-model-xyz"), 1000, 500, 0, 0, None);

        let cost = service.calculate_cost(&entry);

        assert!((cost - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_calculate_cost_none_model_returns_zero() {
        let (service, _temp) = create_test_service();
        let entry = make_entry(None, 1000, 500, 0, 0, None);

        let cost = service.calculate_cost(&entry);

        assert!((cost - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn test_input_tokens_not_double_deducted() {
        let (service, _temp) = create_test_service();
        // input_tokens is already non-cached; cache_read is a separate field
        // input=100, cache_read=150, output=500
        let entry = make_entry(Some("claude-sonnet-4"), 100, 500, 150, 0, None);

        // cost = (100 * 0.000003) + (150 * 0.0000003) + (0 * cache_create) + (500 * 0.000015)
        //      = 0.0003 + 0.000045 + 0 + 0.0075
        //      = 0.007845
        let cost = service.calculate_cost(&entry);

        assert!(
            (cost - 0.007845).abs() < 1e-10,
            "Expected 0.007845, got {}",
            cost
        );
    }

    #[test]
    fn test_get_pricing_exact_match() {
        let (service, _temp) = create_test_service();

        let pricing = service.get_pricing("claude-sonnet-4");

        assert!(pricing.is_some());
        let p = pricing.unwrap();
        assert!((p.input_cost_per_token.unwrap() - 0.000003).abs() < 1e-10);
    }

    #[test]
    fn test_get_pricing_not_found() {
        let (service, _temp) = create_test_service();

        let pricing = service.get_pricing("nonexistent-model");

        assert!(pricing.is_none());
    }

    #[test]
    fn test_get_pricing_normalized_date_suffix() {
        let (service, _temp) = create_test_service();
        let pricing = service.get_pricing("claude-sonnet-4-20250514");

        assert!(pricing.is_some());
        let p = pricing.unwrap();
        assert!((p.input_cost_per_token.unwrap() - 0.000003).abs() < 1e-10);
    }

    #[test]
    fn test_get_pricing_normalized_dot_to_hyphen() {
        let (service, _temp) = create_test_service();
        let pricing = service.get_pricing("claude-opus-4");

        assert!(pricing.is_some());
    }

    fn create_fuzzy_test_service() -> (PricingService, TempDir) {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");

        let mut models = HashMap::new();
        models.insert(
            "gpt-5".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.00001),
                output_cost_per_token: Some(0.00003),
                ..Default::default()
            },
        );
        models.insert(
            "gpt-5-2-codex".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.000005),
                output_cost_per_token: Some(0.000015),
                ..Default::default()
            },
        );
        models.insert(
            "o4-mini".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.000001),
                output_cost_per_token: Some(0.000004),
                ..Default::default()
            },
        );
        models.insert(
            "azure/gpt-5".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.00002),
                output_cost_per_token: Some(0.00006),
                ..Default::default()
            },
        );

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        let cache = PricingCache {
            fetched_at: now,
            version: PRICING_CACHE_VERSION,
            models,
        };

        let content = serde_json::to_string_pretty(&cache).unwrap();
        fs::create_dir_all(cache_path.parent().unwrap()).unwrap();
        fs::write(&cache_path, content).unwrap();

        let service = PricingService::with_cache_path(cache_path).unwrap();
        (service, temp_dir)
    }

    #[test]
    fn test_fuzzy_pricing_fallback() {
        let (service, _temp) = create_fuzzy_test_service();
        // gpt-5.3-codex → normalized: gpt-5-3-codex
        // Not exact, not normalized match, but contains "gpt-5"
        let pricing = service.get_pricing("gpt-5.3-codex");
        assert!(pricing.is_some());
        // Should match "gpt-5" (len=5), not "gpt-5-2-codex" (doesn't match substring)
        let p = pricing.unwrap();
        assert!((p.input_cost_per_token.unwrap() - 0.00001).abs() < 1e-10);
    }

    #[test]
    fn test_fuzzy_pricing_prefers_exact() {
        let (service, _temp) = create_fuzzy_test_service();
        let pricing = service.get_pricing("gpt-5-2-codex");
        assert!(pricing.is_some());
        let p = pricing.unwrap();
        assert!((p.input_cost_per_token.unwrap() - 0.000005).abs() < 1e-10);
    }

    #[test]
    fn test_fuzzy_pricing_skips_provider_prefixed() {
        let (service, _temp) = create_fuzzy_test_service();
        // "azure/gpt-5" should be skipped in fuzzy matching
        // "gpt-5.3-codex" should match "gpt-5", not "azure/gpt-5"
        let pricing = service.get_pricing("gpt-5.3-codex");
        assert!(pricing.is_some());
        let p = pricing.unwrap();
        // Should be "gpt-5" pricing ($0.00001), not "azure/gpt-5" ($0.00002)
        assert!((p.input_cost_per_token.unwrap() - 0.00001).abs() < 1e-10);
    }

    fn service_with_input_rates(rates: &[(&str, f64)]) -> PricingService {
        let models = rates
            .iter()
            .map(|(key, rate)| {
                (
                    key.to_string(),
                    ModelPricing {
                        input_cost_per_token: Some(*rate),
                        cache_read_input_token_cost: Some(rate / 10.0),
                        ..Default::default()
                    },
                )
            })
            .collect();
        PricingService::from_parts(
            PricingCache {
                fetched_at: 0,
                version: PRICING_CACHE_VERSION,
                models,
            },
            PathBuf::from("/dev/null"),
            None,
        )
    }

    fn input_rate(service: &PricingService, model: &str) -> Option<f64> {
        service
            .get_pricing(model)
            .and_then(|p| p.input_cost_per_token)
    }

    /// LiteLLM lists Gemini 4 models only under provider-prefixed keys
    /// (`gemini/gemini-4-neon`, `vertex_ai/gemini-4-neon`, ...). Bare ids such as
    /// the ones Antigravity records must resolve to Google's first-party
    /// `gemini/` entry, including variant suffixes like `-tiered-high`.
    #[test]
    fn test_bare_gemini_id_resolves_to_gemini_prefixed_key() {
        let service = service_with_input_rates(&[
            ("gemini/gemini-4-neon", 0.000003),
            ("vertex_ai/gemini-4-neon", 0.000009),
            ("gemini/gemini-4-hydrogen", 0.0000015),
            ("openrouter/google/gemini-4-hydrogen", 0.000009),
        ]);

        assert_eq!(input_rate(&service, "gemini-4-neon"), Some(0.000003));
        assert_eq!(
            input_rate(&service, "gemini-4-hydrogen-tiered-high"),
            Some(0.0000015)
        );
    }

    #[test]
    fn test_bare_key_preferred_over_gemini_prefixed_key() {
        let service = service_with_input_rates(&[
            ("gemini-4-carbon", 0.000002),
            ("gemini/gemini-4-carbon", 0.000004),
        ]);

        assert_eq!(input_rate(&service, "gemini-4-carbon"), Some(0.000002));
        assert_eq!(
            input_rate(&service, "gemini-4-carbon-tiered-high"),
            Some(0.000002)
        );
    }

    #[test]
    fn test_cache_is_expired_after_1h() {
        let old_timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
            - 3601; // 1 hour + 1 second ago

        let cache = PricingCache {
            fetched_at: old_timestamp,
            version: PRICING_CACHE_VERSION,
            models: HashMap::new(),
        };

        assert!(cache.is_expired());
    }

    #[test]
    fn test_cache_is_valid_within_1h() {
        let recent_timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
            - 1800; // 30 minutes ago

        let cache = PricingCache {
            fetched_at: recent_timestamp,
            version: PRICING_CACHE_VERSION,
            models: HashMap::new(),
        };

        assert!(!cache.is_expired());
    }

    #[test]
    fn test_cache_load_and_save() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("test_cache.json");

        let mut models = HashMap::new();
        models.insert(
            "test-model".to_string(),
            ModelPricing {
                input_cost_per_token: Some(0.001),
                output_cost_per_token: Some(0.002),
                ..Default::default()
            },
        );

        let cache = PricingCache {
            fetched_at: 12345,
            version: PRICING_CACHE_VERSION,
            models,
        };

        PricingService::save_cache(&cache_path, &cache).unwrap();

        let loaded = PricingService::load_cache(&cache_path).unwrap();

        assert_eq!(loaded.fetched_at, 12345);
        assert!(loaded.models.contains_key("test-model"));
    }

    #[test]
    fn test_model_count() {
        let (service, _temp) = create_test_service();

        assert_eq!(service.model_count(), 5);
    }

    #[test]
    fn test_bare_qwen_and_grok_ids_resolve_to_their_vendors_keys() {
        let service =
            service_with_input_rates(&[("dashscope/qwen3.7-max", 1.0), ("xai/grok-4.6", 2.0)]);
        assert_eq!(input_rate(&service, "qwen3.7-max"), Some(1.0));
        assert_eq!(input_rate(&service, "grok-4.6"), Some(2.0));
    }

    #[test]
    fn test_glm_kimi_and_minimax_ids_match_by_their_full_name() {
        let service = service_with_input_rates(&[
            ("zai/glm-5", 1.0),
            ("zai/glm-5.3-flash", 2.0),
            ("moonshot/kimi-k2.7-code", 3.0),
            ("minimax/MiniMax-M2", 4.0),
        ]);
        for (model, rate) in [
            ("glm-5", Some(1.0)),
            ("GLM-5.3-Flash", Some(2.0)),
            ("z-ai/glm-5.3-flash", Some(2.0)),
            ("z-ai/glm-5.3-flash-20260901", Some(2.0)),
            ("glm-5-3-flash", Some(2.0)),
            ("kimi-k2.7-code", Some(3.0)),
            ("MiniMax-M2", Some(4.0)),
            // Variants with their own price, which LiteLLM does not list.
            ("glm-5-turbo", None),
            ("glm-5.3-flashx", None),
            ("kimi-k2.7-code-highspeed", None),
            ("MiniMax-M2.7", None),
        ] {
            assert_eq!(input_rate(&service, model), rate, "{model}");
        }
    }

    #[test]
    fn test_glm_kimi_and_minimax_rows_without_a_cache_read_price_are_not_used() {
        for (cache_read, expected) in [(Some(0.03), Some(0.2)), (None, None)] {
            let row = ModelPricing {
                input_cost_per_token: Some(0.2),
                cache_read_input_token_cost: cache_read,
                ..Default::default()
            };
            let cache = PricingCache {
                fetched_at: 0,
                version: PRICING_CACHE_VERSION,
                models: HashMap::from([("zai/glm-4.5-air".to_string(), row)]),
            };
            let service = PricingService::from_parts(cache, PathBuf::from("/dev/null"), None);
            assert_eq!(input_rate(&service, "glm-4.5-air"), expected);
        }
    }

    #[test]
    fn test_resold_models_under_dashscope_are_not_first_party() {
        let service = service_with_input_rates(&[("dashscope/glm-5.2", 1.0)]);
        assert_eq!(input_rate(&service, "glm-5.2"), None);
    }

    #[test]
    fn test_vendored_snapshot_parses_and_prices_known_models() {
        let cache = PricingService::snapshot_cache();
        assert!(
            cache.models.len() > 1000,
            "snapshot should carry the bulk of LiteLLM models, got {}",
            cache.models.len()
        );
        let service = PricingService::from_parts(cache, PathBuf::from("/dev/null"), None);
        // exact, dotted-key, and date-suffix-normalized resolution against the real snapshot
        assert!(service.get_pricing("claude-opus-4-5").is_some());
        assert!(service.get_pricing("gemini-2.5-pro").is_some());
        assert!(service.get_pricing("gpt-5").is_some());
        assert!(
            service.get_pricing("claude-opus-4-5-20251101").is_some(),
            "date-suffix should normalize to a snapshot key"
        );
    }

    #[test]
    fn test_from_cache_only_with_valid_cache() {
        let (_, temp_dir) = create_test_service();
        let cache_path = temp_dir.path().join("pricing.json");

        let service = PricingService::from_cache_only_with_path(&cache_path);
        assert!(service.is_some());
        assert_eq!(service.unwrap().model_count(), 5);
    }

    #[test]
    fn test_from_cache_only_no_cache_returns_none() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("nonexistent.json");

        let service = PricingService::from_cache_only_with_path(&cache_path);
        assert!(service.is_none());
    }

    #[test]
    fn test_from_cache_only_uses_expired_cache() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");

        let mut models = HashMap::new();
        models.insert("test-model".to_string(), ModelPricing::default());
        let cache = PricingCache {
            fetched_at: 0,
            version: PRICING_CACHE_VERSION,
            models,
        };
        let content = serde_json::to_string_pretty(&cache).unwrap();
        fs::write(&cache_path, content).unwrap();

        let service = PricingService::from_cache_only_with_path(&cache_path);
        assert!(service.is_some());
        assert_eq!(service.unwrap().model_count(), 1);
    }

    #[test]
    fn test_from_cache_only_corrupt_cache_returns_none() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");

        fs::write(&cache_path, "not valid json{{{").unwrap();

        let service = PricingService::from_cache_only_with_path(&cache_path);
        assert!(service.is_none());
    }

    #[test]
    fn test_long_prompt_rates_around_the_200k_breakpoint() {
        let (service, _temp) = create_test_service();
        for (tokens, rate) in [
            (0, 0.000015),
            (100_000, 0.000015),
            (200_000, 0.000015),
            (200_001, 0.00003),
            (300_000, 0.00003),
        ] {
            let entry = make_entry(Some("claude-opus-4-6"), tokens, 0, 0, 0, None);
            assert_cost(&service, &entry, tokens as f64 * rate);
        }
    }

    #[test]
    fn test_calculate_cost_uses_272k_breakpoint() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{
                "gemini-3-pro": {
                    "input_cost_per_token": 0.000002,
                    "input_cost_per_token_above_272k_tokens": 0.000004
                }
            }"#,
        );
        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let entry = make_entry(Some("gemini-3-pro"), 300_000, 0, 0, 0, None);
        let cost = service.calculate_cost(&entry);
        // All 300k at $4/1M
        let expected = 300_000.0 * 0.000004;
        assert!(
            (cost - expected).abs() < 1e-12,
            "expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_calculate_cost_tiered_model_below_threshold() {
        let (service, _temp) = create_test_service();
        // claude-opus-4-6 with 100k input, 50k output → all below threshold, uses base rate
        let entry = make_entry(Some("claude-opus-4-6"), 100_000, 50_000, 0, 0, None);

        let cost = service.calculate_cost(&entry);

        // input: 100k * $15/1M = $1.50
        // output: 50k * $75/1M = $3.75
        let expected = 100_000.0 * 0.000015 + 50_000.0 * 0.000075;
        assert!(
            (cost - expected).abs() < 1e-10,
            "Expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_calculate_cost_tiered_model_above_threshold() {
        let (service, _temp) = create_test_service();
        // claude-opus-4-6: 300k input, 250k output, 300k cache_read, 500k cache_creation
        let entry = make_entry(
            Some("claude-opus-4-6"),
            300_000,
            250_000,
            300_000,
            500_000,
            None,
        );

        let cost = service.calculate_cost(&entry);

        // The prompt is over 200k, so every token bills at the higher rates.
        let input = 300_000.0 * 0.00003;
        let output = 250_000.0 * 0.00015;
        let cache_read = 300_000.0 * 0.000003;
        let cache_creation = 500_000.0 * 0.0000375;
        let expected = input + output + cache_read + cache_creation;

        assert!(
            (cost - expected).abs() < 1e-10,
            "Expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_calculate_cost_non_tiered_model_flat_rate() {
        let (service, _temp) = create_test_service();
        // claude-sonnet-4 has no tiered pricing → uses flat rate even above 200k
        let entry = make_entry(Some("claude-sonnet-4"), 300_000, 0, 0, 0, None);

        let cost = service.calculate_cost(&entry);

        // All 300k at base rate: 300k * $3/1M = $0.90
        let expected = 300_000.0 * 0.000003;
        assert!(
            (cost - expected).abs() < 1e-10,
            "Expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_custom_pricing_overrides_litellm() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let custom = CustomPricingConfig {
            models: Some(HashMap::from([(
                "claude-sonnet-4".to_string(),
                CustomModelPricing {
                    input: Some(5.0),     // $5/1M (vs LiteLLM $3/1M)
                    output: Some(20.0),   // $20/1M (vs LiteLLM $15/1M)
                    cache_creation: None, // fallback to LiteLLM: not used since custom takes full precedence
                    cache_read: None,
                    cache_creation_5m: None,
                    cache_creation_1h: None,
                    input_above_200k: None,
                    output_above_200k: None,
                    cache_read_above_200k: None,
                    cache_creation_above_200k: None,
                },
            )])),
            global: None,
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        let entry = make_entry(Some("claude-sonnet-4"), 1_000_000, 500_000, 0, 0, None);
        let cost = service.calculate_cost(&entry);

        // Custom: input=$5/1M * 1M + output=$20/1M * 0.5M = $5 + $10 = $15
        let expected = 5.0 + 10.0;
        assert!(
            (cost - expected).abs() < 1e-6,
            "Custom pricing override failed: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_custom_pricing_no_model_falls_back_to_litellm() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let custom = CustomPricingConfig {
            models: Some(HashMap::from([(
                "some-other-model".to_string(),
                CustomModelPricing {
                    input: Some(99.0),
                    output: None,
                    cache_creation: None,
                    cache_read: None,
                    cache_creation_5m: None,
                    cache_creation_1h: None,
                    input_above_200k: None,
                    output_above_200k: None,
                    cache_read_above_200k: None,
                    cache_creation_above_200k: None,
                },
            )])),
            global: None,
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        let entry = make_entry(Some("claude-sonnet-4"), 1_000_000, 0, 0, 0, None);
        let cost = service.calculate_cost(&entry);

        // LiteLLM: $3/1M * 1M = $3
        let expected = 3.0;
        assert!(
            (cost - expected).abs() < 1e-6,
            "Fallback to LiteLLM failed: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_custom_pricing_cache_ttl_tiers() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let custom = CustomPricingConfig {
            models: Some(HashMap::from([(
                "claude-sonnet-4".to_string(),
                CustomModelPricing {
                    input: Some(3.0),
                    output: Some(15.0),
                    cache_creation: Some(3.75),
                    cache_read: Some(0.30),
                    cache_creation_5m: Some(3.75), // same as base
                    cache_creation_1h: Some(6.0),  // 1.6x multiplier
                    input_above_200k: None,
                    output_above_200k: None,
                    cache_read_above_200k: None,
                    cache_creation_above_200k: None,
                },
            )])),
            global: None,
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        let mut entry = make_entry(Some("claude-sonnet-4"), 0, 0, 0, 0, None);
        entry.cache_creation_5m_tokens = 100_000;
        entry.cache_creation_1h_tokens = 100_000;

        let cost = service.calculate_cost(&entry);

        // 5m: 100k * $3.75/1M = $0.375
        // 1h: 100k * $6.0/1M  = $0.60
        let expected = 0.375 + 0.60;
        assert!(
            (cost - expected).abs() < 1e-6,
            "TTL tier pricing failed: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_ttl_pricing_falls_back_to_flat_for_historical_entries() {
        // Historical entries have cache_creation_tokens but no TTL breakdown
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let custom = CustomPricingConfig {
            models: Some(HashMap::from([(
                "claude-sonnet-4".to_string(),
                CustomModelPricing {
                    input: Some(3.0),
                    output: Some(15.0),
                    cache_creation: Some(3.75),
                    cache_read: Some(0.30),
                    cache_creation_5m: Some(3.75),
                    cache_creation_1h: Some(6.0),
                    input_above_200k: None,
                    output_above_200k: None,
                    cache_read_above_200k: None,
                    cache_creation_above_200k: None,
                },
            )])),
            global: None,
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        let entry = make_entry(Some("claude-sonnet-4"), 0, 0, 0, 100_000, None);
        let cost = service.calculate_cost(&entry);

        let expected = 100_000.0 * (3.75 / 1_000_000.0);
        assert!(
            (cost - expected).abs() < 1e-6,
            "Historical entry should use flat cache_creation rate, expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_web_search_cost_with_global_override() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let custom = CustomPricingConfig {
            models: None,
            global: Some(GlobalPricing {
                web_search_per_request: Some(0.02), // $0.02 per search
                web_fetch_per_request: None,
            }),
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        let mut entry = make_entry(Some("claude-sonnet-4"), 0, 0, 0, 0, None);
        entry.web_search_requests = 5;

        let cost = service.calculate_cost(&entry);

        // 5 searches * $0.02 = $0.10
        let expected = 0.10;
        assert!(
            (cost - expected).abs() < 1e-6,
            "Web search cost failed: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_no_custom_pricing_uses_litellm_only() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();

        let entry = make_entry(Some("claude-sonnet-4"), 1_000, 500, 200, 100, None);
        let cost = service.calculate_cost(&entry);

        // LiteLLM: input=$3/1M, output=$15/1M, cache_read=$0.30/1M, cache_creation=$3.75/1M
        let expected =
            1_000.0 * 0.000003 + 500.0 * 0.000015 + 200.0 * 0.0000003 + 100.0 * 0.00000375;

        assert!(
            (cost - expected).abs() < 1e-10,
            "LiteLLM-only cost failed: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_custom_pricing_toml_parsing() {
        let toml_str = r#"
[models."claude-opus-4-5-20251101"]
input = 15.0
output = 75.0
cache_creation = 18.75
cache_read = 0.30
cache_creation_5m = 18.75
cache_creation_1h = 30.0

[models."claude-sonnet-4-20250514"]
input = 3.0
output = 15.0

[global]
web_search_per_request = 0.01
"#;

        let config: CustomPricingConfig = toml::from_str(toml_str).unwrap();

        let models = config.models.unwrap();
        assert_eq!(models.len(), 2);

        let opus = &models["claude-opus-4-5-20251101"];
        assert_eq!(opus.input, Some(15.0));
        assert_eq!(opus.cache_creation_1h, Some(30.0));

        let sonnet = &models["claude-sonnet-4-20250514"];
        assert_eq!(sonnet.input, Some(3.0));
        assert_eq!(sonnet.cache_creation_5m, None);

        let global = config.global.unwrap();
        assert_eq!(global.web_search_per_request, Some(0.01));
    }

    #[test]
    fn test_load_custom_pricing_from_env_var() {
        let temp_dir = TempDir::new().unwrap();
        let toml_path = temp_dir.path().join("custom-pricing.toml");
        fs::write(
            &toml_path,
            r#"
[models."test-model"]
input = 10.0
output = 50.0
"#,
        )
        .unwrap();

        std::env::set_var("TOKTRACK_PRICING_FILE", toml_path.to_str().unwrap());
        let config = PricingService::load_custom_pricing();
        std::env::remove_var("TOKTRACK_PRICING_FILE");

        let config = config.expect("Should load from env var path");
        let models = config.models.unwrap();
        let model = &models["test-model"];
        assert_eq!(model.input, Some(10.0));
        assert_eq!(model.output, Some(50.0));
    }

    #[test]
    fn test_env_var_invalid_path_returns_none() {
        std::env::set_var("TOKTRACK_PRICING_FILE", "/nonexistent/path/pricing.toml");
        let config = PricingService::load_custom_pricing();
        std::env::remove_var("TOKTRACK_PRICING_FILE");

        let _ = config;
    }

    #[test]
    fn test_custom_tiered_pricing_above_200k() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let custom = CustomPricingConfig {
            models: Some(HashMap::from([(
                "custom-tiered-model".to_string(),
                CustomModelPricing {
                    input: Some(3.0),   // $3/1M base
                    output: Some(15.0), // $15/1M base
                    cache_creation: Some(3.75),
                    cache_read: Some(0.30),
                    cache_creation_5m: None,
                    cache_creation_1h: None,
                    input_above_200k: Some(6.0),   // $6/1M above 200k
                    output_above_200k: Some(30.0), // $30/1M above 200k
                    cache_read_above_200k: Some(0.60),
                    cache_creation_above_200k: Some(7.50),
                },
            )])),
            global: None,
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        // 300k input is over 200k, so all of it bills at $6/1M = $1.80
        let entry = make_entry(Some("custom-tiered-model"), 300_000, 0, 0, 0, None);
        let cost = service.calculate_cost(&entry);

        let expected = 300_000.0 * 0.000006;
        assert!(
            (cost - expected).abs() < 1e-10,
            "Custom tiered pricing failed: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_custom_tiered_pricing_all_token_types() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let custom = CustomPricingConfig {
            models: Some(HashMap::from([(
                "tiered-all".to_string(),
                CustomModelPricing {
                    input: Some(15.0),
                    output: Some(75.0),
                    cache_creation: Some(18.75),
                    cache_read: Some(1.50),
                    cache_creation_5m: None,
                    cache_creation_1h: None,
                    input_above_200k: Some(30.0),
                    output_above_200k: Some(150.0),
                    cache_read_above_200k: Some(3.0),
                    cache_creation_above_200k: Some(37.50),
                },
            )])),
            global: None,
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        // 300k input, 250k output, 300k cache_read, 500k cache_creation
        let entry = make_entry(Some("tiered-all"), 300_000, 250_000, 300_000, 500_000, None);
        let cost = service.calculate_cost(&entry);

        let input = 300_000.0 * 0.00003;
        let output = 250_000.0 * 0.00015;
        let cache_read = 300_000.0 * 0.000003;
        let cache_creation = 500_000.0 * 0.0000375;
        let expected = input + output + cache_read + cache_creation;

        assert!(
            (cost - expected).abs() < 1e-6,
            "Custom tiered all types failed: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_custom_no_tiered_fields_uses_flat_rate() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let custom = CustomPricingConfig {
            models: Some(HashMap::from([(
                "flat-only".to_string(),
                CustomModelPricing {
                    input: Some(3.0),
                    output: Some(15.0),
                    cache_creation: None,
                    cache_read: None,
                    cache_creation_5m: None,
                    cache_creation_1h: None,
                    input_above_200k: None,
                    output_above_200k: None,
                    cache_read_above_200k: None,
                    cache_creation_above_200k: None,
                },
            )])),
            global: None,
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        let entry = make_entry(Some("flat-only"), 300_000, 0, 0, 0, None);
        let cost = service.calculate_cost(&entry);

        // All 300k at flat rate: $3/1M * 300k = $0.90
        let expected = 300_000.0 * 0.000003;
        assert!(
            (cost - expected).abs() < 1e-10,
            "Flat rate fallback failed: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_custom_pricing_toml_parsing_with_tiered() {
        let toml_str = r#"
[models."claude-sonnet-4-5-20250514"]
input = 3.0
output = 15.0
cache_creation = 3.75
cache_read = 0.30
input_above_200k = 6.0
output_above_200k = 30.0
cache_read_above_200k = 0.60
cache_creation_above_200k = 7.50

[global]
web_search_per_request = 0.01
"#;

        let config: CustomPricingConfig = toml::from_str(toml_str).unwrap();
        let models = config.models.unwrap();
        let sonnet = &models["claude-sonnet-4-5-20250514"];
        assert_eq!(sonnet.input, Some(3.0));
        assert_eq!(sonnet.input_above_200k, Some(6.0));
        assert_eq!(sonnet.output_above_200k, Some(30.0));
        assert_eq!(sonnet.cache_read_above_200k, Some(0.60));
        assert_eq!(sonnet.cache_creation_above_200k, Some(7.50));
    }

    /// Write a pricing cache file with a raw JSON `models` object (so tests can
    /// exercise LiteLLM field names without going through the typed struct).
    fn write_cache_json(cache_path: &std::path::Path, models_json: &str) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let content = format!(r#"{{"fetched_at":{now},"models":{models_json}}}"#);
        fs::create_dir_all(cache_path.parent().unwrap()).unwrap();
        fs::write(cache_path, content).unwrap();
    }

    #[test]
    fn test_web_search_cost_from_search_context_cost_per_query() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{
                "claude-opus-4-1": {
                    "input_cost_per_token": 0.000015,
                    "output_cost_per_token": 0.000075,
                    "search_context_cost_per_query": {
                        "search_context_size_low": 0.01,
                        "search_context_size_medium": 0.01,
                        "search_context_size_high": 0.01
                    }
                }
            }"#,
        );
        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let mut entry = make_entry(Some("claude-opus-4-1"), 0, 0, 0, 0, None);
        entry.web_search_requests = 2;

        let cost = service.calculate_cost(&entry);

        // 2 requests * $0.01 (medium tier) = $0.02
        assert!((cost - 0.02).abs() < 1e-9, "expected 0.02, got {}", cost);
    }

    #[test]
    fn test_web_search_cost_medium_falls_back_to_low_then_high() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{
                "model-low-only": {
                    "search_context_cost_per_query": { "search_context_size_low": 0.05 }
                }
            }"#,
        );
        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let mut entry = make_entry(Some("model-low-only"), 0, 0, 0, 0, None);
        entry.web_search_requests = 3;

        let cost = service.calculate_cost(&entry);

        // 3 * $0.05 (low fallback) = $0.15
        assert!((cost - 0.15).abs() < 1e-9, "expected 0.15, got {}", cost);
    }

    #[test]
    fn test_custom_global_web_search_overrides_search_context() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{
                "claude-opus-4-1": {
                    "search_context_cost_per_query": { "search_context_size_medium": 0.01 }
                }
            }"#,
        );
        let custom = CustomPricingConfig {
            models: None,
            global: Some(GlobalPricing {
                web_search_per_request: Some(0.03),
                web_fetch_per_request: None,
            }),
        };
        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));
        let mut entry = make_entry(Some("claude-opus-4-1"), 0, 0, 0, 0, None);
        entry.web_search_requests = 2;

        let cost = service.calculate_cost(&entry);

        // custom global $0.03 wins over LiteLLM medium $0.01 → 2 * 0.03 = 0.06
        assert!((cost - 0.06).abs() < 1e-9, "expected 0.06, got {}", cost);
    }

    #[test]
    fn test_web_fetch_zero_without_override_and_priced_with_override() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let mut entry = make_entry(Some("claude-sonnet-4"), 0, 0, 0, 0, None);
        entry.web_fetch_requests = 4;
        assert!(
            service.calculate_cost(&entry).abs() < 1e-12,
            "web fetch must be free without a custom override"
        );

        let custom = CustomPricingConfig {
            models: None,
            global: Some(GlobalPricing {
                web_search_per_request: None,
                web_fetch_per_request: Some(0.01),
            }),
        };
        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));
        let cost = service.calculate_cost(&entry);
        assert!((cost - 0.04).abs() < 1e-12, "expected 0.04, got {}", cost);
    }

    #[test]
    fn test_no_search_context_field_yields_zero_web_search_cost() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{ "plain-model": { "input_cost_per_token": 0.000001 } }"#,
        );
        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let mut entry = make_entry(Some("plain-model"), 0, 0, 0, 0, None);
        entry.web_search_requests = 5;

        let cost = service.calculate_cost(&entry);

        assert!(
            (cost - 0.0).abs() < f64::EPSILON,
            "expected 0.0, got {}",
            cost
        );
    }

    #[test]
    fn test_reasoning_tokens_priced_at_output_rate_by_default() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{
                "gemini-2-5-pro": {
                    "input_cost_per_token": 0.00000125,
                    "output_cost_per_token": 0.00001
                }
            }"#,
        );
        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let mut entry = make_entry(Some("gemini-2-5-pro"), 1000, 500, 0, 0, None);
        entry.reasoning_tokens = 2000;

        let cost = service.calculate_cost(&entry);

        // input 1000*1.25e-6 + output 500*1e-5 + thinking 2000*1e-5(output rate)
        let expected = 1000.0 * 0.00000125 + 500.0 * 0.00001 + 2000.0 * 0.00001;
        assert!(
            (cost - expected).abs() < 1e-12,
            "expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_reasoning_tokens_priced_at_reasoning_rate_when_present() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{
                "reasoner": {
                    "input_cost_per_token": 0.000001,
                    "output_cost_per_token": 0.00001,
                    "output_cost_per_reasoning_token": 0.00002
                }
            }"#,
        );
        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let mut entry = make_entry(Some("reasoner"), 0, 0, 0, 0, None);
        entry.reasoning_tokens = 1000;

        let cost = service.calculate_cost(&entry);

        // thinking 1000 * reasoning rate 2e-5 = 0.02 (NOT output rate 1e-5)
        assert!((cost - 0.02).abs() < 1e-12, "expected 0.02, got {}", cost);
    }

    #[test]
    fn test_thinking_zero_leaves_cost_unchanged() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{ "claude-x": { "input_cost_per_token": 0.000003, "output_cost_per_token": 0.000015 } }"#,
        );
        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let entry = make_entry(Some("claude-x"), 1000, 500, 0, 0, None);

        let cost = service.calculate_cost(&entry);

        let expected = 1000.0 * 0.000003 + 500.0 * 0.000015;
        assert!(
            (cost - expected).abs() < 1e-12,
            "expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_thinking_with_no_output_or_reasoning_rate_is_zero() {
        // Neither output_cost_per_reasoning_token nor output_cost_per_token present
        // → reasoning rate falls back to 0.0 (no panic / NaN).
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{ "rate-less": { "input_cost_per_token": 0.000001 } }"#,
        );
        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let mut entry = make_entry(Some("rate-less"), 0, 0, 0, 0, None);
        entry.reasoning_tokens = 5000;

        let cost = service.calculate_cost(&entry);

        assert!(
            (cost - 0.0).abs() < f64::EPSILON,
            "expected 0.0, got {}",
            cost
        );
    }

    #[test]
    fn test_search_context_present_but_all_tiers_empty_is_zero() {
        // search_context_cost_per_query object with no tier values → per_query_cost None → 0.
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        write_cache_json(
            &cache_path,
            r#"{ "empty-tiers": { "search_context_cost_per_query": {} } }"#,
        );
        let service = PricingService::from_cache_only_with_path(&cache_path).unwrap();
        let mut entry = make_entry(Some("empty-tiers"), 0, 0, 0, 0, None);
        entry.web_search_requests = 4;

        let cost = service.calculate_cost(&entry);

        assert!(
            (cost - 0.0).abs() < f64::EPSILON,
            "expected 0.0, got {}",
            cost
        );
    }

    #[test]
    fn test_cache_creation_1h_uses_above_1hr_rate() {
        let (service, _temp) = create_test_service();

        let mut entry = make_entry(Some("claude-opus-5"), 0, 0, 0, 100_000, None);
        entry.cache_creation_1h_tokens = 100_000;

        let cost = service.calculate_cost(&entry);

        // 100k * $10/1M = $1.00 (above_1hr), not 100k * $6.25/1M = $0.625
        let expected = 100_000.0 * 0.00001;
        assert!(
            (cost - expected).abs() < 1e-9,
            "1h cache writes must use the above_1hr rate: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_cache_creation_5m_uses_base_rate_when_above_1hr_present() {
        let (service, _temp) = create_test_service();

        let mut entry = make_entry(Some("claude-opus-5"), 0, 0, 0, 150_000, None);
        entry.cache_creation_5m_tokens = 100_000;
        entry.cache_creation_1h_tokens = 50_000;

        let cost = service.calculate_cost(&entry);

        // 5m: 100k * $6.25/1M = $0.625, 1h: 50k * $10/1M = $0.50
        let expected = 100_000.0 * 0.00000625 + 50_000.0 * 0.00001;
        assert!(
            (cost - expected).abs() < 1e-9,
            "Mixed TTL split mispriced: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_cache_creation_1h_without_above_1hr_rate_uses_base() {
        let (service, _temp) = create_test_service();

        // claude-sonnet-4 carries no above_1hr rate in the test cache
        let mut entry = make_entry(Some("claude-sonnet-4"), 0, 0, 0, 100_000, None);
        entry.cache_creation_1h_tokens = 100_000;

        let cost = service.calculate_cost(&entry);

        let expected = 100_000.0 * 0.00000375;
        assert!(
            (cost - expected).abs() < 1e-9,
            "Without an above_1hr rate the base rate applies: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_cache_creation_without_ttl_breakdown_uses_base_rate() {
        let (service, _temp) = create_test_service();

        // Historical entry: cache_creation_tokens with no 5m/1h split
        let entry = make_entry(Some("claude-opus-5"), 0, 0, 0, 100_000, None);

        let cost = service.calculate_cost(&entry);

        let expected = 100_000.0 * 0.00000625;
        assert!(
            (cost - expected).abs() < 1e-9,
            "Entries without a TTL split must keep the flat rate: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_cache_creation_1h_above_200k_tier() {
        let (service, _temp) = create_test_service();

        let mut entry = make_entry(Some("claude-sonnet-4-5"), 0, 0, 0, 300_000, None);
        entry.cache_creation_1h_tokens = 300_000;

        let cost = service.calculate_cost(&entry);

        // The prompt is over 200k, so all 300k bill at $12/1M
        let expected = 300_000.0 * 0.000012;
        assert!(
            (cost - expected).abs() < 1e-9,
            "1h cache above 200k must use the tiered rate: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_custom_1h_pricing_overrides_litellm_above_1hr() {
        let temp_dir = TempDir::new().unwrap();
        let cache_path = temp_dir.path().join("pricing.json");
        create_mock_cache(&cache_path);

        let custom = CustomPricingConfig {
            models: Some(HashMap::from([(
                "claude-sonnet-4".to_string(),
                CustomModelPricing {
                    input: Some(3.0),
                    output: Some(15.0),
                    cache_creation: Some(3.75),
                    cache_read: Some(0.30),
                    cache_creation_5m: Some(3.75),
                    cache_creation_1h: Some(9.0),
                    input_above_200k: None,
                    output_above_200k: None,
                    cache_read_above_200k: None,
                    cache_creation_above_200k: None,
                },
            )])),
            global: None,
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        let mut entry = make_entry(Some("claude-sonnet-4"), 0, 0, 0, 100_000, None);
        entry.cache_creation_1h_tokens = 100_000;

        let cost = service.calculate_cost(&entry);

        let expected = 100_000.0 * (9.0 / 1_000_000.0);
        assert!(
            (cost - expected).abs() < 1e-9,
            "Custom 1h pricing must win over LiteLLM: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_model_pricing_skips_none_fields_on_serialize() {
        let pricing = ModelPricing {
            input_cost_per_token: Some(0.000005),
            ..Default::default()
        };

        let json = serde_json::to_string(&pricing).unwrap();

        assert_eq!(
            json, r#"{"input_cost_per_token":5e-6}"#,
            "Unset fields must not be serialized: {}",
            json
        );
    }

    #[test]
    fn test_has_any_pricing() {
        assert!(
            !ModelPricing::default().has_any_pricing(),
            "An all-None entry carries no pricing"
        );
        assert!(ModelPricing {
            input_cost_per_token: Some(0.000005),
            ..Default::default()
        }
        .has_any_pricing());
        assert!(
            ModelPricing {
                search_context_cost_per_query: Some(SearchContextCost {
                    search_context_size_medium: Some(0.01),
                    ..Default::default()
                }),
                ..Default::default()
            }
            .has_any_pricing(),
            "Web-search-only entries still price something"
        );
    }

    #[test]
    fn test_codex_fast_log_to_cost() {
        use crate::parsers::{CLIParser, CodexParser};
        let (mut service, temp) = create_test_service();
        service.cache.models.insert(
            "gpt-6-astra".into(),
            ModelPricing {
                input_cost_per_token: Some(10.0 / 1_000_000.0),
                output_cost_per_token: Some(50.0 / 1_000_000.0),
                cache_read_input_token_cost: Some(1.0 / 1_000_000.0),
                input_cost_per_token_priority: Some(20.0 / 1_000_000.0),
                ..Default::default()
            },
        );
        let path = temp.path().join("rollout.jsonl");
        let mut lines = vec![serde_json::json!({"type":"turn_context", "timestamp":"2026-09-20T00:00:00Z", "payload":{"model":"gpt-6-astra"}}).to_string()];
        // Totals are cumulative, so the second turn advances them; an identical
        // snapshot would be collapsed as a re-emission of the first turn.
        for (turn, tier) in [(1u64, "priority"), (2, "default")] {
            lines.push(serde_json::json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:00Z", "payload":{"type":"thread_settings_applied", "thread_settings":{"service_tier":tier}}}).to_string());
            lines.push(serde_json::json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:01Z", "payload":{"type":"token_count", "info":{"total_token_usage":{"input_tokens":100 * turn,"output_tokens":10 * turn,"cached_input_tokens":20 * turn},"last_token_usage":{"input_tokens":100,"output_tokens":10,"cached_input_tokens":20}}}}).to_string());
        }
        fs::write(&path, lines.join("\n")).unwrap();
        let entries = CodexParser::with_data_dir(temp.path().into())
            .parse_file(&path)
            .unwrap();
        assert_eq!(entries.len(), 2);
        // 80 uncached input + 20 cached input + 10 output tokens.
        assert!((service.calculate_cost(&entries[0]) - 0.00264).abs() < 1e-12);
        assert!((service.calculate_cost(&entries[1]) - 0.00132).abs() < 1e-12);
    }

    fn priority_pricing(input: f64, priority: f64) -> ModelPricing {
        ModelPricing {
            input_cost_per_token: Some(input),
            input_cost_per_token_priority: Some(priority),
            ..Default::default()
        }
    }

    #[test]
    fn test_fast_provider_boundaries() {
        let pricing = priority_pricing(5e-06, 1.25e-05);
        let mut entry = make_entry(Some("gpt-5.5"), 100, 10, 0, 0, None);
        entry.source = Some("codex@remote".into());
        assert_eq!(rate_multiplier(&entry, Some(&pricing)), 1.0);
        entry.price_modifiers.speed = Speed::Fast;
        entry.provider = Some("openai".into());
        assert!((rate_multiplier(&entry, Some(&pricing)) - 2.5).abs() < 1e-12);
        entry.provider = Some("custom".into());
        assert_eq!(rate_multiplier(&entry, Some(&pricing)), 1.0);
        assert_eq!(rate_multiplier(&entry, None), 1.0);
        // An explicit `fast` multiplier wins over the priority ratio.
        entry.provider = None;
        let pricing = ModelPricing {
            provider_specific_entry: Some(HashMap::from([("fast".into(), 3.0)])),
            ..pricing
        };
        assert_eq!(rate_multiplier(&entry, Some(&pricing)), 3.0);
    }

    /// Codex offers a `priority` tier for models that have no published Fast
    /// rate. Standard is the deliberate answer there, not a guessed multiplier.
    #[test]
    fn test_fast_without_a_published_rate_stays_standard() {
        let mut entry = make_entry(Some("gpt-reserve"), 100, 10, 0, 0, None);
        entry.source = Some("codex".into());
        entry.price_modifiers.speed = Speed::Fast;
        for pricing in [
            ModelPricing {
                input_cost_per_token: Some(1e-06),
                ..Default::default()
            },
            priority_pricing(0.0, 1e-06),
        ] {
            assert_eq!(rate_multiplier(&entry, Some(&pricing)), 1.0);
        }
    }

    #[test]
    fn test_fast_speed_applies_multiplier() {
        let (service, _temp) = create_test_service();

        let mut entry = make_entry(Some("claude-opus-5"), 1_000_000, 0, 0, 0, None);
        let standard = service.calculate_cost(&entry);
        entry.price_modifiers.speed = Speed::Fast;
        let fast = service.calculate_cost(&entry);

        // claude-opus-5 in the test cache carries provider_specific_entry.fast = 2.0
        assert!(
            (fast - standard * 2.0).abs() < 1e-9,
            "fast mode must bill at 2x: standard {}, fast {}",
            standard,
            fast
        );
    }

    #[test]
    fn test_fast_speed_without_multiplier_is_unchanged() {
        let (service, _temp) = create_test_service();

        // claude-sonnet-4 has no provider_specific_entry
        let mut entry = make_entry(Some("claude-sonnet-4"), 1_000_000, 0, 0, 0, None);
        let standard = service.calculate_cost(&entry);
        entry.price_modifiers.speed = Speed::Fast;
        let fast = service.calculate_cost(&entry);

        assert!(
            (fast - standard).abs() < 1e-9,
            "A model without a fast rate must not change price"
        );
    }

    #[test]
    fn test_fast_multiplier_excludes_web_search_cost() {
        let (service, _temp) = create_test_service();

        let mut entry = make_entry(Some("claude-opus-5"), 1_000_000, 0, 0, 0, None);
        entry.web_search_requests = 10;
        entry.price_modifiers.speed = Speed::Fast;

        let cost = service.calculate_cost(&entry);

        // tokens double, the $0.01/query search rate does not
        let expected = 1_000_000.0 * 0.000005 * 2.0 + 10.0 * 0.01;
        assert!(
            (cost - expected).abs() < 1e-9,
            "Per-query search cost must stay outside the speed multiplier: expected {}, got {}",
            expected,
            cost
        );
    }

    #[test]
    fn test_custom_pricing_keeps_litellm_fast_multiplier() {
        let (base, temp_dir) = create_test_service();
        drop(base);
        let cache_path = temp_dir.path().join("pricing.json");

        let custom = CustomPricingConfig {
            models: Some(HashMap::from([(
                "claude-opus-5".to_string(),
                CustomModelPricing {
                    input: Some(4.0), // user tweaks only the base input rate
                    output: None,
                    cache_creation: None,
                    cache_read: None,
                    cache_creation_5m: None,
                    cache_creation_1h: None,
                    input_above_200k: None,
                    output_above_200k: None,
                    cache_read_above_200k: None,
                    cache_creation_above_200k: None,
                },
            )])),
            global: None,
        };

        let service = PricingService::from_cache_only_with_path(&cache_path)
            .unwrap()
            .with_custom_pricing(Some(custom));

        let mut entry = make_entry(Some("claude-opus-5"), 1_000_000, 0, 0, 0, None);
        entry.price_modifiers.speed = Speed::Fast;

        let cost = service.calculate_cost(&entry);

        // Custom $4/1M input, still doubled by LiteLLM's fast multiplier
        let expected = 1_000_000.0 * 0.000004 * 2.0;
        assert!(
            (cost - expected).abs() < 1e-9,
            "A custom rate must not drop fast-mode billing: expected {}, got {}",
            expected,
            cost
        );
    }

    fn priced(input: f64, output: f64) -> ModelPricing {
        ModelPricing {
            input_cost_per_token: Some(input),
            output_cost_per_token: Some(output),
            ..Default::default()
        }
    }

    fn table(entries: &[(&str, ModelPricing)]) -> HashMap<String, ModelPricing> {
        entries
            .iter()
            .map(|(key, pricing)| (key.to_string(), pricing.clone()))
            .collect()
    }

    fn now_secs() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
    }

    #[test]
    fn test_vendored_snapshot_keeps_list_prices_of_retired_models() {
        let models = PricingService::snapshot_cache().models;
        for (key, input, output) in [
            ("claude-opus-4-1-20250805", 15.0, 75.0),
            ("claude-opus-4-20250514", 15.0, 75.0),
            ("claude-sonnet-4-20250514", 3.0, 15.0),
            ("claude-3-7-sonnet-20250219", 3.0, 15.0),
            ("claude-3-5-haiku-latest", 0.8, 4.0),
            ("gemini-3-pro-preview", 2.0, 12.0),
            ("codex-mini-latest", 1.5, 6.0),
            ("moonshot/kimi-k2-0905-preview", 0.6, 2.5),
        ] {
            let pricing = models.get(key).unwrap_or_else(|| panic!("{key} missing"));
            let per_million = |rate: Option<f64>| rate.unwrap_or(0.0) * 1e6;
            assert!(
                (per_million(pricing.input_cost_per_token) - input).abs() < 1e-9,
                "{key} input"
            );
            assert!(
                (per_million(pricing.output_cost_per_token) - output).abs() < 1e-9,
                "{key} output"
            );
        }
    }

    /// Anthropic bills a 1h cache write at twice the input price. LiteLLM had
    /// another value, or none, for these models when it removed them.
    #[test]
    fn test_vendored_snapshot_prices_claude_1h_cache_writes_at_twice_the_input() {
        let models = PricingService::snapshot_cache().models;
        for key in [
            "claude-3-5-haiku-20241022",
            "claude-3-5-haiku-latest",
            "claude-3-opus-latest",
            "claude-4-opus-20250514",
            "claude-4-sonnet-20250514",
            "claude-sonnet-4-20250514",
        ] {
            let pricing = &models[key];
            for (input, write_1h) in [
                (
                    pricing.input_cost_per_token,
                    pricing.cache_creation_input_token_cost_above_1hr,
                ),
                (
                    pricing.input_cost_per_token_above_200k_tokens,
                    pricing.cache_creation_input_token_cost_above_1hr_above_200k_tokens,
                ),
            ] {
                let (input, write_1h) = (input.unwrap_or(0.0), write_1h.unwrap_or(0.0));
                assert!(
                    (write_1h - 2.0 * input).abs() < 1e-12,
                    "{key}: {write_1h} for an input price of {input}"
                );
            }
        }
    }

    #[test]
    fn test_vendored_snapshot_keeps_removed_fast_multipliers() {
        let models = PricingService::snapshot_cache().models;
        for (key, rate) in [
            ("claude-opus-4-6", 6.0),
            ("claude-opus-4-7", 6.0),
            ("claude-opus-4-8", 2.0),
        ] {
            let fast = models[key]
                .provider_specific_entry
                .as_ref()
                .and_then(|m| m.get("fast"));
            assert_eq!(fast, Some(&rate), "{key}");
        }
    }

    #[test]
    fn test_first_party_name_strips_only_the_vendors_own_prefix() {
        for (key, name) in [
            ("claude-opus-5", Some("claude-opus-5")),
            ("gemini/gemini-4-neon", Some("gemini-4-neon")),
            ("gemini/gemma-3", Some("gemma-3")),
            ("xai/grok-4.6", Some("grok-4.6")),
            ("dashscope/qwen3.7-max", Some("qwen3.7-max")),
            ("zai/glm-5.4", Some("glm-5.4")),
            ("moonshot/kimi-k3", Some("kimi-k3")),
            ("minimax/MiniMax-M3", Some("MiniMax-M3")),
            ("minimax/speech-02-hd", None),
            ("dashscope/glm-5.2", None),
            ("dashscope/kimi-k2.7-code", None),
            ("xai/other-model", None),
            ("azure/gpt-5", None),
            ("openrouter/google/gemini-4-neon", None),
            ("gemini/vendor/model", None),
        ] {
            assert_eq!(first_party_name(key), name, "{key}");
        }
    }

    #[test]
    fn test_downloaded_table_is_completed() {
        let downloaded: HashMap<String, ModelPricing> = serde_json::from_str(
            r#"{
                "gpt-current": { "input_cost_per_token": 1.0, "output_cost_per_token": 2.0 },
                "gpt-latest": { "alias_of": "gpt-current" },
                "xai/grok-current": { "input_cost_per_token": 3.0, "output_cost_per_token": 4.0 },
                "xai/grok-latest": { "alias_of": "xai/grok-current" },
                "claude-3-latest": { "alias_of": "claude-3-5-sonnet-20241022" },
                "lost-latest": { "alias_of": "no-such-model" }
            }"#,
        )
        .unwrap();

        let cache = PricingService::downloaded_cache(downloaded);
        assert!(!cache.is_expired());
        let service = PricingService::from_parts(cache, PathBuf::from("/dev/null"), None);

        assert_eq!(input_rate(&service, "gpt-latest"), Some(1.0));
        assert_eq!(input_rate(&service, "grok-latest"), Some(3.0));
        // Retired models come from the vendored snapshot, also behind an alias.
        assert_eq!(
            input_rate(&service, "claude-3-5-sonnet-20241022"),
            Some(3e-06)
        );
        assert_eq!(input_rate(&service, "claude-3-latest"), Some(3e-06));
        assert_eq!(input_rate(&service, "lost-latest"), None);
    }

    #[test]
    fn test_restore_retired_adds_missing_models_without_overwriting() {
        let mut models = table(&[("claude-kept", priced(1.0, 2.0))]);
        restore_retired(
            &mut models,
            table(&[
                ("claude-kept", priced(9.0, 9.0)),
                ("claude-retired", priced(3.0, 4.0)),
                ("xai/grok-retired", priced(5.0, 6.0)),
            ]),
        );

        assert_eq!(models.len(), 3);
        assert_eq!(models["claude-kept"].input_cost_per_token, Some(1.0));
        assert_eq!(models["claude-kept"].output_cost_per_token, Some(2.0));
        assert_eq!(models["claude-retired"].input_cost_per_token, Some(3.0));
        assert_eq!(models["xai/grok-retired"].output_cost_per_token, Some(6.0));
    }

    #[test]
    fn test_restore_retired_skips_third_party_and_half_priced_keys() {
        let mut models = HashMap::new();
        restore_retired(
            &mut models,
            table(&[
                ("azure/gpt-5", priced(1.0, 2.0)),
                ("dashscope/glm-5.2", priced(1.0, 2.0)),
                (
                    "text-embedding",
                    ModelPricing {
                        input_cost_per_token: Some(1.0),
                        ..Default::default()
                    },
                ),
                ("free-output", priced(1.0, 0.0)),
                ("free-input", priced(0.0, 1.0)),
            ]),
        );

        assert!(models.is_empty(), "{:?}", models.keys());
    }

    #[test]
    fn test_restore_retired_brings_back_models_priced_only_by_range() {
        let ranged: ModelPricing = serde_json::from_str(
            r#"{ "tiered_pricing": [
                { "range": [0, 32000], "input_cost_per_token": 1.0, "output_cost_per_token": 2.0 }
            ] }"#,
        )
        .unwrap();
        let mut models = HashMap::new();
        restore_retired(
            &mut models,
            table(&[
                ("dashscope/qwen-ranged", ranged.clone()),
                ("reseller/qwen-ranged", ranged),
            ]),
        );

        assert!(models["dashscope/qwen-ranged"].tiered_pricing.is_some());
        assert!(!models.contains_key("reseller/qwen-ranged"));
    }

    #[test]
    fn test_restore_retired_brings_back_fast_but_not_removed_tiers() {
        let current = ModelPricing {
            provider_specific_entry: Some(HashMap::from([("us".to_string(), 1.1)])),
            ..priced(1.0, 2.0)
        };
        let old = ModelPricing {
            input_cost_per_token_above_200k_tokens: Some(7.0),
            cache_read_input_token_cost: Some(8.0),
            provider_specific_entry: Some(HashMap::from([
                ("fast".to_string(), 6.0),
                ("us".to_string(), 9.0),
            ])),
            ..priced(1.0, 9.0)
        };
        let mut models = table(&[("claude-a", current), ("claude-b", priced(1.0, 2.0))]);
        restore_retired(
            &mut models,
            table(&[("claude-a", old.clone()), ("claude-b", old)]),
        );

        for key in ["claude-a", "claude-b"] {
            assert_eq!(models[key].input_cost_per_token_above_200k_tokens, None);
            assert_eq!(models[key].cache_read_input_token_cost, None);
            assert_eq!(models[key].output_cost_per_token, Some(2.0));
        }
        assert_eq!(
            models["claude-a"].provider_specific_entry,
            Some(HashMap::from([
                ("us".to_string(), 1.1),
                ("fast".to_string(), 6.0)
            ]))
        );
        assert_eq!(
            models["claude-b"].provider_specific_entry,
            Some(HashMap::from([("fast".to_string(), 6.0)]))
        );
    }

    #[test]
    fn test_glm_4_5_gets_the_cached_input_price_litellm_lacks() {
        let downloaded: HashMap<String, ModelPricing> = serde_json::from_str(
            r#"{
                "zai/glm-4.5": { "input_cost_per_token": 6e-07, "output_cost_per_token": 2.2e-06 },
                "zai/glm-4.5-air": { "input_cost_per_token": 2e-07, "output_cost_per_token": 1.1e-06 },
                "zai/glm-4.5-airx": { "input_cost_per_token": 1.1e-06, "output_cost_per_token": 4.5e-06 },
                "zai/glm-4.5-x": { "input_cost_per_token": 2.2e-06, "output_cost_per_token": 8.9e-06 },
                "zai/glm-4.5v": { "input_cost_per_token": 6e-07, "output_cost_per_token": 1.8e-06 }
            }"#,
        )
        .unwrap();
        let cache = PricingService::downloaded_cache(downloaded);
        let service = PricingService::from_parts(cache, PathBuf::from("/dev/null"), None);
        for (model, per_million) in [
            ("glm-4.5", 0.11),
            ("GLM-4.5-Air", 0.03),
            ("zai/glm-4.5-air", 0.03),
            ("glm-4.5-airx", 0.22),
            ("glm-4.5-x", 0.45),
            ("glm-4.5v", 0.11),
        ] {
            let rate = service
                .get_pricing(model)
                .and_then(|p| p.cache_read_input_token_cost)
                .unwrap_or_else(|| panic!("{model} has no cached input price"));
            assert!((rate * 1e6 - per_million).abs() < 1e-9, "{model}: {rate}");
        }

        let bundled = PricingService::snapshot_cache().models;
        for (key, input, _) in GLM_4_5_CACHE_READ {
            let row = &bundled[key];
            assert!(
                row.cache_read_input_token_cost.is_some()
                    || row.input_cost_per_token != Some(input),
                "{key} in the bundled table"
            );
        }
    }

    #[test]
    fn test_glm_4_5_cached_input_price_yields_to_litellm() {
        let mut models = table(&[
            (
                "zai/glm-4.5",
                ModelPricing {
                    cache_read_input_token_cost: Some(9e-8),
                    ..priced(6e-7, 2.2e-6)
                },
            ),
            ("zai/glm-4.5-air", priced(1e-7, 1.1e-6)),
        ]);
        add_glm_4_5_cache_read(&mut models);

        let rate = |key: &str| models[key].cache_read_input_token_cost;
        assert_eq!(rate("zai/glm-4.5"), Some(9e-8), "LiteLLM has its own");
        assert_eq!(rate("zai/glm-4.5-air"), None, "the input price changed");
    }

    #[test]
    fn test_restore_retired_keeps_the_current_fast_multiplier() {
        let with_fast = |rate| ModelPricing {
            provider_specific_entry: Some(HashMap::from([("fast".to_string(), rate)])),
            ..priced(1.0, 2.0)
        };
        let mut models = table(&[("claude-a", with_fast(2.0))]);
        restore_retired(&mut models, table(&[("claude-a", with_fast(6.0))]));

        assert_eq!(
            models["claude-a"].provider_specific_entry,
            Some(HashMap::from([("fast".to_string(), 2.0)]))
        );
    }

    #[test]
    fn test_cache_written_by_another_version_is_expired() {
        let unversioned: PricingCache =
            serde_json::from_str(&format!(r#"{{"fetched_at":{},"models":{{}}}}"#, now_secs()))
                .unwrap();
        assert_eq!(unversioned.version, 0);
        assert!(unversioned.is_expired());

        let newer = PricingCache {
            fetched_at: now_secs(),
            version: PRICING_CACHE_VERSION + 1,
            models: HashMap::new(),
        };
        assert!(newer.is_expired());
    }

    #[test]
    fn test_offline_cache_completes_a_stale_table_with_retired_models() {
        let stale = PricingCache {
            fetched_at: 12345,
            version: PRICING_CACHE_VERSION,
            models: table(&[("claude-opus-5", priced(1.0, 2.0))]),
        };

        let cache = PricingService::offline_cache(Some(stale));

        assert_eq!(cache.fetched_at, 12345);
        assert!(cache.is_expired(), "a stale table must still be refetched");
        assert_eq!(
            cache.models["claude-opus-5"].input_cost_per_token,
            Some(1.0)
        );
        assert!(cache.models.contains_key("claude-opus-4-1-20250805"));
    }

    #[test]
    fn test_offline_cache_prefers_the_snapshot_over_another_versions_table() {
        let stale = PricingCache {
            fetched_at: 12345,
            version: 0,
            models: table(&[
                ("claude-opus-5", priced(1.0, 2.0)),
                ("claude-newer-than-snapshot", priced(3.0, 4.0)),
            ]),
        };
        let snapshot = PricingService::snapshot_cache().models;

        let cache = PricingService::offline_cache(Some(stale));

        assert_eq!(
            cache.models["claude-opus-5"].input_cost_per_token,
            snapshot["claude-opus-5"].input_cost_per_token
        );
        assert_eq!(
            cache.models["claude-newer-than-snapshot"].input_cost_per_token,
            Some(3.0)
        );
        assert_eq!(cache.models.len(), snapshot.len() + 1);
        assert!(cache.is_expired(), "the table must still be refetched");
    }

    #[test]
    fn test_offline_cache_without_a_stale_table_is_the_snapshot() {
        let cache = PricingService::offline_cache(None);

        assert_eq!(cache.fetched_at, 0);
        assert_eq!(
            cache.models.len(),
            PricingService::snapshot_cache().models.len()
        );
    }

    fn service_from_json(models_json: &str) -> PricingService {
        PricingService::from_parts(
            PricingCache {
                fetched_at: 0,
                version: PRICING_CACHE_VERSION,
                models: serde_json::from_str(models_json).unwrap(),
            },
            PathBuf::from("/dev/null"),
            None,
        )
    }

    fn assert_cost(service: &PricingService, entry: &UsageEntry, expected: f64) {
        let cost = service.calculate_cost(entry);
        assert!(
            (cost - expected).abs() < 1e-10,
            "expected {expected}, got {cost}"
        );
    }

    const HAIKU_5_5: &str = r#"{
        "claude-haiku-5-5": {
            "input_cost_per_token": 1e-07,
            "output_cost_per_token": 5e-07,
            "cache_read_input_token_cost": 1e-08,
            "cache_creation_input_token_cost": 1.25e-07,
            "cache_creation_input_token_cost_above_1hr": 2e-07,
            "input_cost_per_token_above_100k_tokens": 5e-07,
            "output_cost_per_token_above_100k_tokens": 2.5e-06,
            "cache_read_input_token_cost_above_100k_tokens": 5e-08,
            "cache_creation_input_token_cost_above_100k_tokens": 6.25e-07,
            "cache_creation_input_token_cost_above_1hr_above_100k_tokens": 1e-06
        }
    }"#;

    const GPT_6_1_SOL: &str = r#"{
        "gpt-6.1-sol": {
            "input_cost_per_token": 2e-06,
            "output_cost_per_token": 1e-05,
            "cache_read_input_token_cost": 1e-07,
            "cache_creation_input_token_cost": 2.5e-06,
            "input_cost_per_token_above_272k_tokens": 4e-06,
            "output_cost_per_token_above_272k_tokens": 1.5e-05,
            "cache_read_input_token_cost_above_272k_tokens": 2e-07,
            "cache_creation_input_token_cost_above_272k_tokens": 5e-06,
            "input_cost_per_token_priority": 4e-06
        },
        "gpt-5.5": {
            "input_cost_per_token": 5e-06,
            "output_cost_per_token": 3e-05,
            "cache_read_input_token_cost": 5e-07,
            "input_cost_per_token_priority": 1.25e-05
        }
    }"#;

    const GEMINI_2_5_PRO: &str = r#"{
        "gemini-2.5-pro": {
            "input_cost_per_token": 1.25e-06,
            "output_cost_per_token": 1e-05,
            "cache_read_input_token_cost": 1.25e-07,
            "input_cost_per_token_above_200k_tokens": 2.5e-06,
            "output_cost_per_token_above_200k_tokens": 1.5e-05,
            "cache_read_input_token_cost_above_200k_tokens": 2.5e-07
        }
    }"#;

    const QWEN3_CODER_PLUS: &str = r#"{
        "dashscope/qwen3-coder-plus": {
            "tiered_pricing": [
                {"range": [0, 32000.0], "input_cost_per_token": 1e-06, "output_cost_per_token": 5e-06, "cache_read_input_token_cost": 1e-07},
                {"range": [32000.0, 128000.0], "input_cost_per_token": 1.8e-06, "output_cost_per_token": 9e-06, "cache_read_input_token_cost": 1.8e-07},
                {"range": [128000.0, 256000.0], "input_cost_per_token": 3e-06, "output_cost_per_token": 1.5e-05, "cache_read_input_token_cost": 3e-07},
                {"range": [256000.0, 1000000.0], "input_cost_per_token": 6e-06, "output_cost_per_token": 6e-05, "cache_read_input_token_cost": 6e-07}
            ]
        }
    }"#;

    #[test]
    fn test_long_prompt_bills_every_token_at_the_higher_rates() {
        let service = service_from_json(HAIKU_5_5);
        let entry = make_entry(Some("claude-haiku-5-5"), 20_000, 1_000, 90_000, 0, None);
        assert_cost(
            &service,
            &entry,
            20_000.0 * 5e-07 + 90_000.0 * 5e-08 + 1_000.0 * 2.5e-06,
        );
    }

    #[test]
    fn test_prompt_of_exactly_the_breakpoint_keeps_base_rates() {
        let service = service_from_json(HAIKU_5_5);
        let entry = make_entry(Some("claude-haiku-5-5"), 10_000, 1_000, 90_000, 0, None);
        assert_cost(
            &service,
            &entry,
            10_000.0 * 1e-07 + 90_000.0 * 1e-08 + 1_000.0 * 5e-07,
        );
    }

    #[test]
    fn test_cache_writes_count_towards_the_prompt_length() {
        let service = service_from_json(HAIKU_5_5);
        let mut entry = make_entry(Some("claude-haiku-5-5"), 10_000, 0, 80_000, 10_001, None);
        entry.cache_creation_1h_tokens = 10_001;
        assert_cost(
            &service,
            &entry,
            10_000.0 * 5e-07 + 80_000.0 * 5e-08 + 10_001.0 * 1e-06,
        );
    }

    #[test]
    fn test_gpt_long_rates_start_above_272k_including_cached_input() {
        let service = service_from_json(GPT_6_1_SOL);
        let short = make_entry(Some("gpt-6.1-sol"), 1_000, 1_000, 270_000, 1_000, None);
        assert_cost(
            &service,
            &short,
            1_000.0 * 2e-06 + 270_000.0 * 1e-07 + 1_000.0 * 2.5e-06 + 1_000.0 * 1e-05,
        );
        let long = make_entry(Some("gpt-6.1-sol"), 1_001, 1_000, 270_000, 1_000, None);
        assert_cost(
            &service,
            &long,
            1_001.0 * 4e-06 + 270_000.0 * 2e-07 + 1_000.0 * 5e-06 + 1_000.0 * 1.5e-05,
        );
    }

    #[test]
    fn test_cached_input_alone_crosses_the_breakpoint() {
        let service = service_from_json(GEMINI_2_5_PRO);
        let mut entry = make_entry(Some("gemini-2.5-pro"), 0, 1_000, 200_001, 0, None);
        entry.reasoning_tokens = 100;
        assert_cost(&service, &entry, 200_001.0 * 2.5e-07 + 1_100.0 * 1.5e-05);
    }

    /// Copilot spreads session totals over messages and Grok records a whole
    /// turn, so neither sum is the size of one prompt.
    #[test]
    fn test_summed_usage_never_crosses_a_breakpoint() {
        let service = service_from_json(GEMINI_2_5_PRO);
        for source in ["copilot", "grok"] {
            let mut entry = make_entry(Some("gemini-2.5-pro"), 300_000, 1_000, 300_000, 0, None);
            entry.source = Some(source.into());
            assert_cost(
                &service,
                &entry,
                300_000.0 * 1.25e-06 + 300_000.0 * 1.25e-07 + 1_000.0 * 1e-05,
            );
        }
    }

    #[test]
    fn test_breakpoints_apply_only_above_their_threshold() {
        let service = service_from_json(
            r#"{
                "at-128k": { "input_cost_per_token": 1e-06, "input_cost_per_token_above_128k_tokens": 2e-06 },
                "at-256k": { "input_cost_per_token": 1e-06, "input_cost_per_token_above_256k_tokens": 2e-06 },
                "at-272k": { "input_cost_per_token": 1e-06, "input_cost_per_token_above_272k_tokens": 2e-06 },
                "at-512k": { "input_cost_per_token": 1e-06, "input_cost_per_token_above_512k_tokens": 2e-06 }
            }"#,
        );
        for (model, threshold) in [
            ("at-128k", 128_000),
            ("at-256k", 256_000),
            ("at-272k", 272_000),
            ("at-512k", 512_000),
        ] {
            let at = make_entry(Some(model), threshold, 0, 0, 0, None);
            assert_cost(&service, &at, threshold as f64 * 1e-06);
            let above = make_entry(Some(model), threshold + 1, 0, 0, 0, None);
            assert_cost(&service, &above, (threshold + 1) as f64 * 2e-06);
        }
    }

    #[test]
    fn test_prompt_over_512k_raises_every_rate() {
        let service = service_from_json(
            r#"{
                "minimax/MiniMax-M3": {
                    "input_cost_per_token": 3e-07,
                    "output_cost_per_token": 1.2e-06,
                    "cache_read_input_token_cost": 6e-08,
                    "input_cost_per_token_above_512k_tokens": 6e-07,
                    "output_cost_per_token_above_512k_tokens": 2.4e-06,
                    "cache_read_input_token_cost_above_512k_tokens": 1.2e-07
                }
            }"#,
        );
        let entry = make_entry(Some("MiniMax-M3"), 1_000, 2_000, 512_000, 0, None);
        assert_cost(
            &service,
            &entry,
            1_000.0 * 6e-07 + 512_000.0 * 1.2e-07 + 2_000.0 * 2.4e-06,
        );
    }

    #[test]
    fn test_highest_crossed_breakpoint_with_a_rate_wins() {
        let service = service_from_json(
            r#"{
                "stepped": {
                    "input_cost_per_token": 1e-06,
                    "output_cost_per_token": 1e-05,
                    "input_cost_per_token_above_128k_tokens": 2e-06,
                    "input_cost_per_token_above_256k_tokens": 3e-06,
                    "output_cost_per_token_above_128k_tokens": 2e-05
                }
            }"#,
        );
        let middle = make_entry(Some("stepped"), 200_000, 1_000, 0, 0, None);
        assert_cost(&service, &middle, 200_000.0 * 2e-06 + 1_000.0 * 2e-05);
        let top = make_entry(Some("stepped"), 300_000, 1_000, 0, 0, None);
        assert_cost(&service, &top, 300_000.0 * 3e-06 + 1_000.0 * 2e-05);
    }

    #[test]
    fn test_tiered_table_picks_one_tier_by_prompt_length() {
        let service = service_from_json(QWEN3_CODER_PLUS);
        let model = Some("dashscope/qwen3-coder-plus");
        let first = make_entry(model, 2_000, 1_000, 30_000, 0, None);
        assert_cost(
            &service,
            &first,
            2_000.0 * 1e-06 + 30_000.0 * 1e-07 + 1_000.0 * 5e-06,
        );
        let second = make_entry(model, 2_001, 1_000, 30_000, 0, None);
        assert_cost(
            &service,
            &second,
            2_001.0 * 1.8e-06 + 30_000.0 * 1.8e-07 + 1_000.0 * 9e-06,
        );
    }

    #[test]
    fn test_tiered_table_keeps_the_last_tier_past_its_end() {
        let service = service_from_json(QWEN3_CODER_PLUS);
        let entry = make_entry(
            Some("dashscope/qwen3-coder-plus"),
            1_000_001,
            1_000,
            0,
            100,
            None,
        );
        // No cache-write rate in the tier: writes bill as input.
        assert_cost(&service, &entry, 1_000_101.0 * 6e-06 + 1_000.0 * 6e-05);
    }

    #[test]
    fn test_tier_reasoning_rate_prices_reasoning_tokens() {
        let service = service_from_json(
            r#"{ "thinker": { "tiered_pricing": [
                {"range": [0, 1000], "input_cost_per_token": 1e-06, "output_cost_per_token": 2e-06, "output_cost_per_reasoning_token": 3e-06}
            ] } }"#,
        );
        let mut entry = make_entry(Some("thinker"), 0, 0, 0, 0, None);
        entry.reasoning_tokens = 1_000;
        assert_cost(&service, &entry, 1_000.0 * 3e-06);
    }

    #[test]
    fn test_reply_with_thinking_is_billed_at_a_higher_thinking_price() {
        let service = service_from_json(
            r#"{
                "dashscope/qwen-turbo": {
                    "input_cost_per_token": 5e-08,
                    "output_cost_per_token": 2e-07,
                    "output_cost_per_reasoning_token": 5e-07
                },
                "sonar-deep-research": {
                    "input_cost_per_token": 2e-06,
                    "output_cost_per_token": 8e-06,
                    "output_cost_per_reasoning_token": 3e-06
                }
            }"#,
        );
        let mut entry = make_entry(Some("qwen-turbo"), 0, 1_000, 0, 0, None);
        assert_cost(&service, &entry, 1_000.0 * 2e-07);
        entry.reasoning_tokens = 500;
        assert_cost(&service, &entry, 1_500.0 * 5e-07);

        // A lower thinking price covers only the thinking.
        entry.model = Some("sonar-deep-research".into());
        assert_cost(&service, &entry, 1_000.0 * 8e-06 + 500.0 * 3e-06);
    }

    #[test]
    fn test_explicit_cache_read_rate_wins() {
        let service = service_from_json(
            r#"{
                "flat": {
                    "input_cost_per_token": 1e-06,
                    "cache_read_input_token_cost": 2e-07,
                    "explicit_cache_read_input_token_cost": 1e-07
                },
                "tiered": { "tiered_pricing": [
                    {"range": [0, 32000], "input_cost_per_token": 1e-06, "output_cost_per_token": 5e-06, "cache_read_input_token_cost": 2e-07, "explicit_cache_read_input_token_cost": 1e-07}
                ] }
            }"#,
        );
        for model in ["flat", "tiered"] {
            let entry = make_entry(Some(model), 0, 0, 10_000, 0, None);
            assert_cost(&service, &entry, 10_000.0 * 1e-07);
        }
    }

    #[test]
    fn test_unpublished_cache_rates_bill_as_input() {
        let service = service_from_json(
            r#"{ "no-discount": { "input_cost_per_token": 1e-06, "output_cost_per_token": 2e-06 } }"#,
        );
        let mut entry = make_entry(Some("no-discount"), 0, 0, 1_000, 500, None);
        assert_cost(&service, &entry, 1_500.0 * 1e-06);
        entry.cache_creation_5m_tokens = 200;
        entry.cache_creation_1h_tokens = 300;
        assert_cost(&service, &entry, 1_500.0 * 1e-06);
    }

    #[test]
    fn test_custom_pricing_unset_cache_rates_stay_free() {
        let config: CustomPricingConfig =
            toml::from_str("[models.\"mine\"]\ninput = 1.0\noutput = 2.0\n").unwrap();
        let service = service_from_json("{}").with_custom_pricing(Some(config));
        let entry = make_entry(Some("mine"), 1_000, 0, 1_000, 500, None);
        assert_cost(&service, &entry, 1_000.0 * 1e-06);
    }

    #[test]
    fn test_codex_fast_multiplier_is_the_litellm_priority_ratio() {
        let service = service_from_json(GPT_6_1_SOL);
        for (model, expected) in [
            ("gpt-6.1-sol", 2.0 * 1_000.0 * 2e-06),
            ("gpt-5.5", 2.5 * 1_000.0 * 5e-06),
            ("GPT-5.5", 2.5 * 1_000.0 * 5e-06),
            ("gpt-5.5-20260101", 2.5 * 1_000.0 * 5e-06),
        ] {
            let mut entry = make_entry(Some(model), 1_000, 0, 0, 0, None);
            entry.source = Some("codex".into());
            entry.price_modifiers.speed = Speed::Fast;
            assert_cost(&service, &entry, expected);
            entry.provider = Some("openai".into());
            assert_cost(&service, &entry, expected);
        }
    }

    #[test]
    fn test_fast_multiplier_is_one_for_custom_providers_and_unpriced_models() {
        let service = service_from_json(GPT_6_1_SOL);
        let mut entry = make_entry(Some("gpt-5.5"), 1_000, 0, 0, 0, None);
        entry.source = Some("codex".into());
        entry.price_modifiers.speed = Speed::Fast;
        entry.provider = Some("custom".into());
        assert_cost(&service, &entry, 1_000.0 * 5e-06);
        entry.provider = None;
        entry.model = Some("codex-auto-review".into());
        assert_cost(&service, &entry, 0.0);
    }

    #[test]
    fn test_malformed_tiered_pricing_does_not_break_the_table() {
        let service = service_from_json(
            r#"{
                "exa_ai/search": { "tiered_pricing": [{"input_cost_per_query": 0.007, "max_results_range": [0, 25]}] },
                "not-a-list": { "input_cost_per_token": 1e-06, "tiered_pricing": "soon" },
                "odd-elements": { "input_cost_per_token": 1e-06, "tiered_pricing": [null, 3, {"range": [0]}, {"range": "all"}] },
                "good": { "tiered_pricing": [{"range": [0, 10], "input_cost_per_token": 2e-06}] }
            }"#,
        );
        for model in ["not-a-list", "odd-elements"] {
            let entry = make_entry(Some(model), 1_000, 0, 0, 0, None);
            assert_cost(&service, &entry, 1_000.0 * 1e-06);
        }
        assert!(!service.cache.models["exa_ai/search"].has_any_pricing());
        assert!(service.cache.models["good"].has_any_pricing());

        // The trimmed snapshot and the disk cache are written from the struct.
        let json = serde_json::to_string(&service.cache).unwrap();
        let reloaded: PricingCache = serde_json::from_str(&json).unwrap();
        assert!(reloaded.models["good"].has_any_pricing());
    }

    #[test]
    fn test_custom_pricing_keeps_litellm_priority_ratio() {
        let config: CustomPricingConfig =
            toml::from_str("[models.\"gpt-5.5\"]\ninput = 4.0\n").unwrap();
        let service = service_from_json(GPT_6_1_SOL).with_custom_pricing(Some(config));
        let mut entry = make_entry(Some("gpt-5.5"), 1_000, 0, 0, 0, None);
        entry.source = Some("codex".into());
        entry.price_modifiers.speed = Speed::Fast;
        assert_cost(&service, &entry, 2.5 * 1_000.0 * 4e-06);
    }

    const TIERED: &str = r#"{
        "gpt-tiers": {
            "input_cost_per_token": 2e-06,
            "output_cost_per_token": 1e-05,
            "cache_read_input_token_cost": 2e-07,
            "cache_creation_input_token_cost": 2.5e-06,
            "input_cost_per_token_flex": 1e-06,
            "input_cost_per_token_ultrafast": 6e-06
        },
        "gpt-untiered": {
            "input_cost_per_token": 2e-06,
            "output_cost_per_token": 1e-05
        }
    }"#;

    fn codex_entry(model: &str, speed: Speed) -> UsageEntry {
        let mut entry = make_entry(Some(model), 1_000, 100, 500, 200, None);
        entry.source = Some("codex".into());
        entry.price_modifiers.speed = speed;
        entry
    }

    #[test]
    fn test_flex_and_ultrafast_bill_at_their_published_ratio() {
        let service = service_from_json(TIERED);
        let standard = 1_000.0 * 2e-06 + 100.0 * 1e-05 + 500.0 * 2e-07 + 200.0 * 2.5e-06;
        for (speed, multiplier) in [(Speed::Flex, 0.5), (Speed::Ultrafast, 3.0)] {
            let mut entry = codex_entry("gpt-tiers", speed);
            assert_cost(&service, &entry, multiplier * standard);
            entry.provider = Some("openai".into());
            assert_cost(&service, &entry, multiplier * standard);
        }
    }

    #[test]
    fn test_unpublished_tiers_and_other_providers_stay_standard() {
        let service = service_from_json(TIERED);
        for speed in [Speed::Flex, Speed::Ultrafast] {
            let entry = codex_entry("gpt-untiered", speed);
            // No cache rates are published here, so both bill as input.
            assert_cost(&service, &entry, 1_700.0 * 2e-06 + 100.0 * 1e-05);

            let mut entry = codex_entry("gpt-tiers", speed);
            entry.provider = Some("custom".into());
            let standard = 1_000.0 * 2e-06 + 100.0 * 1e-05 + 500.0 * 2e-07 + 200.0 * 2.5e-06;
            assert_cost(&service, &entry, standard);
        }
    }

    #[test]
    fn test_us_only_inference_multiplies_token_rates_and_fast() {
        let service = service_from_json(
            r#"{
                "claude-geo": {
                    "input_cost_per_token": 1e-06,
                    "output_cost_per_token": 5e-06,
                    "cache_read_input_token_cost": 1e-07,
                    "cache_creation_input_token_cost": 1.25e-06,
                    "cache_creation_input_token_cost_above_1hr": 2e-06,
                    "search_context_cost_per_query": { "search_context_size_medium": 0.01 },
                    "provider_specific_entry": { "fast": 2.0, "us": 1.1 }
                },
                "claude-no-geo": {
                    "input_cost_per_token": 1e-06,
                    "provider_specific_entry": { "fast": 2.0 }
                },
                "claude-plain": { "input_cost_per_token": 1e-06 }
            }"#,
        );
        let mut entry = make_entry(Some("claude-geo"), 1_000, 100, 500, 300, None);
        entry.cache_creation_5m_tokens = 100;
        entry.cache_creation_1h_tokens = 200;
        entry.web_search_requests = 1;
        entry.price_modifiers.us_only = true;
        let tokens =
            1_000.0 * 1e-06 + 100.0 * 5e-06 + 500.0 * 1e-07 + 100.0 * 1.25e-06 + 200.0 * 2e-06;
        assert_cost(&service, &entry, 1.1 * tokens + 0.01);
        entry.price_modifiers.speed = Speed::Fast;
        assert_cost(&service, &entry, 2.0 * 1.1 * tokens + 0.01);

        for (model, expected) in [("claude-no-geo", 2.0), ("claude-plain", 1.0)] {
            let mut entry = make_entry(Some(model), 1_000, 0, 0, 0, None);
            entry.price_modifiers = PriceModifiers {
                speed: Speed::Fast,
                us_only: true,
            };
            assert_cost(&service, &entry, expected * 1_000.0 * 1e-06);
        }
    }

    #[test]
    fn test_codex_cache_writes_bill_at_the_published_write_rate() {
        use crate::parsers::{CLIParser, CodexParser};

        let service = service_from_json(TIERED);
        for (model, expected) in [
            (
                "gpt-tiers",
                100.0 * 2e-06 + 600.0 * 2e-07 + 300.0 * 2.5e-06 + 50.0 * 1e-05,
            ),
            // No cache rates are published, so reads and writes bill as input.
            ("gpt-untiered", 1_000.0 * 2e-06 + 50.0 * 1e-05),
        ] {
            let temp = TempDir::new().unwrap();
            let path = temp.path().join("rollout.jsonl");
            let usage = serde_json::json!({"input_tokens":1000, "cached_input_tokens":600, "cache_write_input_tokens":300, "output_tokens":50});
            let lines = [
                serde_json::json!({"type":"turn_context", "timestamp":"2026-09-20T00:00:00Z", "payload":{"model":model}}).to_string(),
                serde_json::json!({"type":"event_msg", "timestamp":"2026-09-20T00:00:01Z", "payload":{"type":"token_count", "info":{"total_token_usage":usage.clone(), "last_token_usage":usage}}}).to_string(),
            ];
            fs::write(&path, lines.join("\n")).unwrap();
            let entries = CodexParser::with_data_dir(temp.path().into())
                .parse_file(&path)
                .unwrap();
            assert_eq!(entries.len(), 1);
            assert_cost(&service, &entries[0], expected);
        }
    }

    #[test]
    fn test_custom_pricing_without_a_write_rate_bills_codex_writes_as_input() {
        let config: CustomPricingConfig = toml::from_str(
            "[models.\"mine\"]\ninput = 1.0\ncache_read = 0.1\ninput_above_200k = 2.0\n",
        )
        .unwrap();
        let service = service_from_json("{}").with_custom_pricing(Some(config));
        for source in ["codex", "codex@laptop"] {
            let mut entry = make_entry(Some("mine"), 1_000, 0, 1_000, 500, None);
            entry.source = Some(source.into());
            assert_cost(&service, &entry, 1_500.0 * 1e-06 + 1_000.0 * 1e-07);
            entry.input_tokens = 200_000;
            assert_cost(&service, &entry, 200_500.0 * 2e-06 + 1_000.0 * 1e-07);
        }
    }

    #[test]
    fn test_scheduled_ultrafast_price_applies_from_its_date() {
        let service = service_from_json(
            r#"{
                "gpt-test": {
                    "input_cost_per_token": 2e-06,
                    "input_cost_per_token_ultrafast": 6e-06,
                    "scheduled_pricing": [
                        {"effective_at": "2027-03-01T00:00:00Z", "input_cost_per_token_ultrafast": 1.2e-05}
                    ]
                }
            }"#,
        );
        for (timestamp, multiplier) in
            [("2027-02-28T23:59:59Z", 3.0), ("2027-03-01T00:00:00Z", 6.0)]
        {
            let mut entry = entry_at("gpt-test", timestamp, 1_000, 0);
            entry.price_modifiers.speed = Speed::Ultrafast;
            assert_cost(&service, &entry, multiplier * 1_000.0 * 2e-06);
        }
    }

    fn entry_at(model: &str, timestamp: &str, input: u64, output: u64) -> UsageEntry {
        let mut entry = make_entry(Some(model), input, output, 0, 0, None);
        entry.timestamp = timestamp.parse().unwrap();
        entry
    }

    const SCHEDULED: &str = r#"{
        "flash": {
            "input_cost_per_token": 1e-06,
            "output_cost_per_token": 4e-06,
            "cache_read_input_token_cost": 1e-07,
            "scheduled_pricing": [
                {"effective_at": "2027-01-01T08:00:00Z", "input_cost_per_token": 2e-06, "output_cost_per_token": 8e-06, "input_cost_per_token_batches": 1e-06, "source": "https://example.com"}
            ]
        }
    }"#;

    #[test]
    fn test_scheduled_price_applies_from_its_date() {
        let service = service_from_json(SCHEDULED);
        for (timestamp, expected) in [
            ("2027-01-01T07:59:59Z", 1_000.0 * 1e-06 + 100.0 * 4e-06),
            ("2027-01-01T08:00:00Z", 1_000.0 * 2e-06 + 100.0 * 8e-06),
            ("2027-06-01T00:00:00Z", 1_000.0 * 2e-06 + 100.0 * 8e-06),
        ] {
            assert_cost(
                &service,
                &entry_at("flash", timestamp, 1_000, 100),
                expected,
            );
        }
    }

    #[test]
    fn test_scheduled_price_keeps_the_rates_it_does_not_list() {
        let service = service_from_json(SCHEDULED);
        let mut entry = entry_at("flash", "2027-02-01T00:00:00Z", 1_000, 0);
        entry.cache_read_tokens = 500;
        assert_cost(&service, &entry, 1_000.0 * 2e-06 + 500.0 * 1e-07);
    }

    #[test]
    fn test_scheduled_prices_apply_in_date_order() {
        let service = service_from_json(
            r#"{
                "flash": {
                    "input_cost_per_token": 1e-06,
                    "output_cost_per_token": 4e-06,
                    "scheduled_pricing": [
                        {"effective_at": "2027-03-01T00:00:00Z", "input_cost_per_token": 3e-06},
                        {"effective_at": "2027-01-01T00:00:00Z", "input_cost_per_token": 2e-06, "output_cost_per_token": 8e-06}
                    ]
                }
            }"#,
        );
        for (timestamp, expected) in [
            ("2027-02-01T00:00:00Z", 1_000.0 * 2e-06 + 100.0 * 8e-06),
            ("2027-04-01T00:00:00Z", 1_000.0 * 3e-06 + 100.0 * 8e-06),
        ] {
            assert_cost(
                &service,
                &entry_at("flash", timestamp, 1_000, 100),
                expected,
            );
        }
    }

    const SCHEDULED_REMOVAL: &str = r#"{
        "pro": {
            "input_cost_per_token": 1e-06,
            "output_cost_per_token": 4e-06,
            "input_cost_per_token_above_200k_tokens": 2e-06,
            "scheduled_pricing": [
                {"effective_at": "2027-01-01T00:00:00Z", "input_cost_per_token_above_200k_tokens": null}
            ]
        }
    }"#;

    #[test]
    fn test_scheduled_null_removes_a_rate() {
        let service = service_from_json(SCHEDULED_REMOVAL);
        let before = entry_at("pro", "2026-12-31T23:59:59Z", 300_000, 0);
        assert_cost(&service, &before, 300_000.0 * 2e-06);
        let after = entry_at("pro", "2027-01-01T00:00:00Z", 300_000, 0);
        assert_cost(&service, &after, 300_000.0 * 1e-06);
    }

    #[test]
    fn test_malformed_schedule_does_not_break_the_table() {
        let service = service_from_json(
            r#"{
                "not-a-list": { "input_cost_per_token": 1e-06, "scheduled_pricing": "soon" },
                "odd-elements": { "input_cost_per_token": 1e-06, "scheduled_pricing": [
                    null, 3, "2027-01-01T00:00:00Z", [],
                    {"effective_at": "2027-01-01", "input_cost_per_token": 9e-06},
                    {"effective_at": 1, "input_cost_per_token": 9e-06},
                    {"input_cost_per_token": 9e-06}
                ] },
                "odd-rate": { "input_cost_per_token": 1e-06, "scheduled_pricing": [
                    {"effective_at": "2027-01-01T00:00:00Z", "input_cost_per_token": "free"}
                ] },
                "odd-then-good": { "input_cost_per_token": 1e-06, "scheduled_pricing": [
                    {"effective_at": "2027-01-01T00:00:00Z", "input_cost_per_token": "free"},
                    {"effective_at": "2027-02-01T00:00:00Z", "input_cost_per_token": 2e-06}
                ] }
            }"#,
        );
        for model in ["not-a-list", "odd-elements", "odd-rate"] {
            let entry = entry_at(model, "2027-06-01T00:00:00Z", 1_000, 0);
            assert_cost(&service, &entry, 1_000.0 * 1e-06);
        }
        let entry = entry_at("odd-then-good", "2027-06-01T00:00:00Z", 1_000, 0);
        assert_cost(&service, &entry, 1_000.0 * 2e-06);
    }

    #[test]
    fn test_schedule_survives_serialization() {
        // The trimmed snapshot and the disk cache are written from the struct.
        let written = serde_json::to_string(&service_from_json(SCHEDULED_REMOVAL).cache).unwrap();
        let reloaded: PricingCache = serde_json::from_str(&written).unwrap();
        let service = PricingService::from_parts(reloaded, PathBuf::from("/dev/null"), None);
        let entry = entry_at("pro", "2027-02-01T00:00:00Z", 300_000, 0);
        assert_cost(&service, &entry, 300_000.0 * 1e-06);
    }

    #[test]
    fn test_custom_pricing_takes_the_fast_multiplier_in_force_at_the_entry() {
        let config: CustomPricingConfig =
            toml::from_str("[models.\"gpt-test\"]\ninput = 1.0\n").unwrap();
        let service = service_from_json(
            r#"{
                "gpt-test": {
                    "input_cost_per_token": 2e-06,
                    "input_cost_per_token_priority": 4e-06,
                    "scheduled_pricing": [
                        {"effective_at": "2027-03-01T00:00:00Z", "input_cost_per_token_priority": 1.2e-05}
                    ]
                }
            }"#,
        )
        .with_custom_pricing(Some(config));
        for (timestamp, multiplier) in
            [("2027-02-28T23:59:59Z", 2.0), ("2027-03-01T00:00:00Z", 6.0)]
        {
            let mut entry = entry_at("gpt-test", timestamp, 1_000, 0);
            entry.price_modifiers.speed = Speed::Fast;
            assert_cost(&service, &entry, multiplier * 1_000.0 * 1e-06);
        }
    }
}
