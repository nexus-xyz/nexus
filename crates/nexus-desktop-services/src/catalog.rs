//! The Models catalog (Nexus UI's `catalog.tsx`): every model of `GET /v1/models?status=all`,
//! not only the chat ones the model menu lists, with its prices and context window.

use serde_json::Value;

use crate::model::{maker_name, provider_of, text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelCategory {
    SupportedChat,
    NonChatService,
    Upcoming,
    Unknown,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    Allowed,
    Denied,
    Unknown,
}

/// One model of the catalog.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogModel {
    pub id: String,
    pub name: String,
    /// Its maker (`owned_by`).
    pub maker: String,
    /// Who serves it (`provider`, else its maker): the Providers tab groups by it.
    pub provider: String,
    /// The Gateway explicitly marks this entry as supported.
    pub supported: bool,
    pub policy: Policy,
    pub category: ModelCategory,
    /// Dollars per million input and output tokens.
    pub input: Option<f64>,
    pub output: Option<f64>,
    /// Input and output tokens together, at most.
    pub context: Option<u64>,
    /// Output tokens in one answer, at most.
    pub max_output: Option<u64>,
    /// Whose default it is: chat, Claude Code, Codex.
    pub default_for: Vec<String>,
}

impl CatalogModel {
    pub fn from_json(model: &Value) -> Option<CatalogModel> {
        let id = text(model, "id").filter(|id| !id.is_empty())?;
        let name = text(model, "name")
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| id.clone());
        let maker = text(model, "owned_by")
            .filter(|maker| !maker.is_empty())
            .or_else(|| provider_of(&id))
            .unwrap_or_else(|| id.to_lowercase());
        let provider = text(model, "provider")
            .filter(|provider| !provider.is_empty())
            .unwrap_or_else(|| maker.clone());
        let supported = model.get("status").and_then(Value::as_str) == Some("supported");
        let policy = match model.get("allowed").and_then(Value::as_bool) {
            Some(true) => Policy::Allowed,
            Some(false) => Policy::Denied,
            None => Policy::Unknown,
        };
        let (input, output) = price_fields(model);
        Some(CatalogModel {
            id,
            name,
            maker,
            provider,
            supported,
            policy,
            category: category_of(model),
            input,
            output,
            context: model.get("context_window").and_then(Value::as_u64),
            max_output: model.get("max_output_tokens").and_then(Value::as_u64),
            default_for: model
                .get("default_for")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        // An agent's id reads as its name; `chat` and any other kind as they come.
                        .map(|kind| {
                            nexus_client::agent_entries::Agent::parse(kind)
                                .map_or(kind, |agent| agent.entry().identity.name)
                                .to_string()
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
    }

    pub fn comparison(&self) -> Option<(f64, f64)> {
        (self.supported && self.category == ModelCategory::SupportedChat).then_some((self.input?, self.output?))
    }
    /// Whether it matches a search: its name, id or maker.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        query.is_empty()
            || self.name.to_lowercase().contains(&query)
            || self.id.to_lowercase().contains(&query)
            || maker_name(&self.maker).to_lowercase().contains(&query)
    }
}

fn category_of(model: &Value) -> ModelCategory {
    let has = |name: &str| {
        model
            .get("surfaces")
            .and_then(Value::as_array)
            .is_some_and(|l| l.iter().any(|v| v.as_str() == Some(name)))
    };
    match model.get("status").and_then(Value::as_str) {
        Some("coming_soon") => ModelCategory::Upcoming,
        Some("supported") if has("chat") => ModelCategory::SupportedChat,
        Some("supported")
            if ["anthropic_messages", "decisions", "openai_responses"]
                .iter()
                .any(|n| has(n)) =>
        {
            ModelCategory::NonChatService
        }
        _ => ModelCategory::Unknown,
    }
}
fn price_fields(model: &Value) -> (Option<f64>, Option<f64>) {
    let pricing = &model["pricing"];
    let price = |name: &str| pricing[name].as_f64().filter(|v| v.is_finite() && *v >= 0.);
    match (pricing["unit"].as_str(), price("input"), price("output")) {
        (Some("USD per million tokens"), Some(input), Some(output)) => (Some(input), Some(output)),
        _ => (None, None),
    }
}

/// The catalog's models, newest-looking first within each maker as the Gateway lists them.
pub fn parse(page: &Value) -> Vec<CatalogModel> {
    page.get("data")
        .and_then(Value::as_array)
        .map(|models| models.iter().filter_map(CatalogModel::from_json).collect())
        .unwrap_or_default()
}

/// One provider of `GET /v1/providers`, with its rates.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogProvider {
    /// Its id in model ids, stored keys and spend records.
    pub id: String,
    pub name: String,
    /// Whether Gateway calls it.
    pub active: bool,
    /// `None` from a Gateway that does not publish rates.
    pub rates: Option<ProviderRates>,
    /// The host of the API Gateway calls it on (`api.anthropic.com`); `None` from an older Gateway.
    pub api_host: Option<String>,
    /// Gateway calls it only for typed decisions (`serving: "decisions"`).
    pub decisions: bool,
}

/// What a provider charges beyond a model's input and output price, where the model states none of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProviderRates {
    /// A cache read, as a share of the model's input rate; `None` where each model has its own.
    pub cache_read_share: Option<f64>,
    /// `None` for a rule this build does not know.
    pub cache_write: Option<CacheWrite>,
    /// One hosted web search, in dollars; `None` where the provider hosts none.
    pub web_search_usd: Option<f64>,
}

/// A cache write: multipliers on the input rate by how long the entry lives, or each model's own rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CacheWrite {
    Multipliers { five_minutes: f64, one_hour: f64 },
    ModelRate,
}

impl CatalogProvider {
    pub fn from_json(provider: &Value) -> Option<CatalogProvider> {
        let id = text(provider, "id").filter(|id| !id.is_empty())?;
        let name = text(provider, "name")
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| id.clone());
        Some(CatalogProvider {
            id,
            name,
            active: provider.get("status").and_then(Value::as_str) == Some("active"),
            rates: provider.get("rates").and_then(ProviderRates::from_json),
            api_host: text(provider, "apiHost").filter(|host| !host.is_empty()),
            decisions: provider.get("serving").and_then(Value::as_str) == Some("decisions"),
        })
    }
}

impl ProviderRates {
    fn from_json(rates: &Value) -> Option<ProviderRates> {
        if !rates.is_object() {
            return None;
        }
        let write = rates.get("cacheWrite");
        let multiple = |name: &str| write.and_then(|write| write.get(name)).and_then(Value::as_f64);
        // A rule a newer Gateway adds leaves the cache write unknown, and the other rates stand.
        let cache_write = match write.and_then(|write| write.get("rule")).and_then(Value::as_str) {
            Some("multipliers") => multiple("fiveMinutes")
                .zip(multiple("oneHour"))
                .map(|(five_minutes, one_hour)| CacheWrite::Multipliers { five_minutes, one_hour }),
            Some("model_rate") => Some(CacheWrite::ModelRate),
            _ => None,
        };
        Some(ProviderRates {
            cache_read_share: rates.get("cacheReadShare").and_then(Value::as_f64),
            cache_write,
            // A decimal string (`"0.010000"`).
            web_search_usd: rates
                .get("webSearchUsd")
                .and_then(Value::as_str)
                .and_then(|usd| usd.parse().ok()),
        })
    }
}

/// The Gateway's providers, in its order.
pub fn parse_providers(page: &Value) -> Vec<CatalogProvider> {
    page.get("data")
        .and_then(Value::as_array)
        .map(|providers| providers.iter().filter_map(CatalogProvider::from_json).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_desktop_ui::format::{context_window, usd_per_million};
    use serde_json::{Value, json};

    fn model(id: &str, status: &str, surfaces: &[&str], allowed: Option<bool>, pricing: Option<Value>) -> CatalogModel {
        let mut record = json!({"id": id, "status": status, "surfaces": surfaces});
        if let Some(allowed) = allowed {
            record["allowed"] = json!(allowed);
        }
        if let Some(pricing) = pricing {
            record["pricing"] = pricing;
        }
        CatalogModel::from_json(&record).expect("a model")
    }

    #[test]
    fn reads_a_model_with_its_prices() {
        let model = CatalogModel::from_json(&json!({
            "id": "fixture/opus", "name": "Fixture Opus", "owned_by": "fixture",
            "status": "supported", "allowed": false, "surfaces": ["chat"],
            "pricing": { "input": 5, "output": 25, "unit": "USD per million tokens" },
            "context_window": 200000, "default_for": ["claude"]
        }))
        .expect("a model");
        assert!(model.supported && model.policy == Policy::Denied);
        assert_eq!(
            (model.category, model.comparison()),
            (ModelCategory::SupportedChat, Some((5., 25.)))
        );
        assert_eq!(
            (usd_per_million(model.input), usd_per_million(model.output)),
            ("$5".into(), "$25".into())
        );
        assert_eq!(context_window(model.context), "200K");
        assert_eq!(model.default_for, vec!["Claude Code".to_string()]);
    }

    #[test]
    fn token_prices_need_the_token_unit_and_complete_pair() {
        let unit = "USD per million tokens";
        let priced = |input, output, unit| Some(json!({"input": input, "output": output, "unit": unit}));
        let chat = |pricing| model("priced", "supported", &["chat"], None, pricing);
        assert_eq!(chat(priced(0., 0., unit)).comparison(), Some((0., 0.)));
        for pricing in [
            priced(1., 2., "1M"),
            priced(-1., 2., unit),
            Some(json!({"input": 1.0, "unit": unit})),
            None,
        ] {
            let model = chat(pricing);
            assert_eq!((model.input, model.output), (None, None));
        }
    }

    #[test]
    fn separates_category_policy_and_comparison_eligibility() {
        use ModelCategory as Cat;
        use Policy as Pol;
        let priced = || Some(json!({"input": 1.0, "output": 2.0, "unit": "USD per million tokens"}));
        let chat = |id, allowed, pricing| model(id, "supported", &["chat"], allowed, pricing);
        let c = chat("chat", None, priced());
        let a = chat("allowed", Some(true), None);
        let s = model("service", "supported", &["decisions"], None, priced());
        let u = model("soon", "coming_soon", &["chat"], None, priced());
        let p = model("unknown", "preview", &["chat"], None, None);
        let expected = (Cat::SupportedChat, Pol::Unknown, Some((1., 2.)));
        assert_eq!((c.category, c.policy, c.comparison()), expected);
        let expected = (Cat::SupportedChat, Pol::Allowed, None);
        assert_eq!((a.category, a.policy, a.comparison()), expected);
        let expected = (Cat::NonChatService, Cat::Upcoming, Cat::Unknown);
        assert_eq!((s.category, u.category, p.category), expected);
        let expected = (Pol::Unknown, Pol::Unknown, Pol::Unknown);
        assert_eq!((s.policy, u.policy, p.policy), expected);
        assert_eq!((s.comparison(), u.comparison(), p.comparison()), (None, None, None));
    }
}
