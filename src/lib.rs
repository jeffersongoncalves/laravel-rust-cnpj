//! Brazilian CNPJ validation (numeric and the 2026 alphanumeric format), formatting and company
//! lookup via Minha Receita for Laravel for Rust, with a per-process cache.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::PendingRequest;
use serde_json::Value;

/// Package config, read from `CNPJ_*` env vars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CnpjConfig {
    /// `CNPJ_URL`, default `https://minhareceita.org`.
    pub url: String,
    /// `CNPJ_TIMEOUT` (seconds), default 10.
    pub timeout: Duration,
    /// `CNPJ_CACHE_TTL` (seconds); unset = cached forever.
    pub cache_ttl: Option<Duration>,
}

impl Default for CnpjConfig {
    fn default() -> Self {
        Self {
            url: "https://minhareceita.org".into(),
            timeout: Duration::from_secs(10),
            cache_ttl: None,
        }
    }
}

/// A company record. `cnpj` is empty when nothing was found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Company {
    pub cnpj: String,
    pub razao_social: String,
    pub nome_fantasia: String,
    pub uf: String,
    pub municipio: String,
    pub situacao_cadastral: String,
    /// The full Minha Receita payload.
    pub data: Value,
}

impl Company {
    #[must_use]
    pub fn found(&self) -> bool {
        !self.cnpj.is_empty()
    }

    fn from_data(cnpj: &str, data: Value) -> Self {
        let text = |key: &str| data[key].as_str().unwrap_or_default().to_owned();
        Self {
            cnpj: cnpj.to_owned(),
            razao_social: text("razao_social"),
            nome_fantasia: text("nome_fantasia"),
            uf: text("uf"),
            municipio: text("municipio"),
            situacao_cadastral: text("descricao_situacao_cadastral"),
            data,
        }
    }
}

/// Normalized CNPJ (14 chars, uppercase) when the check digits match, else `None`.
/// Accepts punctuation, short numeric input (left-padded) and alphanumeric bases.
#[must_use]
pub fn sanitize(cnpj: &str) -> Option<String> {
    let mut value: String = cnpj
        .chars()
        .filter(|c| !matches!(c, '.' | '-' | '/' | ' '))
        .collect::<String>()
        .to_uppercase();
    if value.is_empty() {
        return None;
    }
    if value.bytes().all(|b| b.is_ascii_digit()) {
        value = format!("{value:0>14}");
    }
    let bytes = value.as_bytes();
    let shape_ok = bytes.len() == 14
        && bytes[..12]
            .iter()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
        && bytes[12..].iter().all(u8::is_ascii_digit);
    if !shape_ok || bytes.iter().all(|b| *b == bytes[0]) {
        return None;
    }
    let mut base = value[..12].to_owned();
    base.push(char::from(b'0' + check_digit(&base)));
    base.push(char::from(b'0' + check_digit(&base)));
    (base == value).then_some(value)
}

#[must_use]
pub fn is_valid(cnpj: &str) -> bool {
    sanitize(cnpj).is_some()
}

/// `12345678000195` → `12.345.678/0001-95` (input must be 14 chars).
#[must_use]
pub fn format(cnpj: &str) -> String {
    if cnpj.len() != 14 || !cnpj.is_ascii() {
        return cnpj.to_owned();
    }
    format!(
        "{}.{}.{}/{}-{}",
        &cnpj[0..2],
        &cnpj[2..5],
        &cnpj[5..8],
        &cnpj[8..12],
        &cnpj[12..14]
    )
}

/// Modulo-11 check digit, weights 2..9 from the right; letters count as `ASCII - 48`.
fn check_digit(value: &str) -> u8 {
    let mut sum: u32 = 0;
    let mut weight = 2;
    for b in value.bytes().rev() {
        sum += u32::from(b - b'0') * weight;
        weight = if weight == 9 { 2 } else { weight + 1 };
    }
    let rest = sum % 11;
    if rest < 2 {
        0
    } else {
        u8::try_from(11 - rest).unwrap_or(0)
    }
}

/// CNPJ lookup service.
#[derive(Debug, Clone, Default)]
pub struct Cnpj {
    config: CnpjConfig,
    // ponytail: per-process cache instead of the PHP package's `cnpj` table.
    cache: Arc<Mutex<HashMap<String, (Company, Instant)>>>,
}

impl Cnpj {
    #[must_use]
    pub fn new(config: CnpjConfig) -> Self {
        Self {
            config,
            cache: Arc::default(),
        }
    }

    /// The company for a CNPJ, or an empty [`Company`] for invalid input or a failed lookup.
    pub async fn find(&self, cnpj: &str) -> Company {
        let Some(cnpj) = sanitize(cnpj) else {
            return Company::default();
        };
        if let Some((company, at)) = self.cache.lock().ok().and_then(|c| c.get(&cnpj).cloned())
            && self.config.cache_ttl.is_none_or(|ttl| at.elapsed() < ttl)
        {
            return company;
        }
        let Ok(response) = PendingRequest::new()
            .timeout(self.config.timeout)
            .accept_json()
            .get(format!("{}/{cnpj}", self.config.url.trim_end_matches('/')))
            .send()
            .await
        else {
            return Company::default();
        };
        let data: Value = response.json().unwrap_or(Value::Null);
        if response.failed() || data["cnpj"].as_str().is_none_or(str::is_empty) {
            return Company::default();
        }
        let company = Company::from_data(&cnpj, data);
        if let Ok(mut cache) = self.cache.lock() {
            cache.insert(cnpj, (company.clone(), Instant::now()));
        }
        company
    }

    pub async fn check(&self, cnpj: &str) -> bool {
        self.find(cnpj).await.found()
    }
}

/// Reads `CNPJ_*` env vars and registers a shared [`Cnpj`].
pub struct CnpjServiceProvider;

impl ServiceProvider for CnpjServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let defaults = CnpjConfig::default();
        config.set(CnpjConfig {
            url: env.get("CNPJ_URL").unwrap_or(defaults.url),
            timeout: env
                .get::<u64>("CNPJ_TIMEOUT")
                .map_or(defaults.timeout, Duration::from_secs),
            cache_ttl: env.get::<u64>("CNPJ_CACHE_TTL").map(Duration::from_secs),
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<CnpjConfig>().clone();
        app.instance(Cnpj::new(config));
    }
}
