use super::*;
use crate::{desktop::Desktop, source::with_proxy, storage::ProxyMode};
use reqwest::{Client, Url};
use std::time::{Duration, Instant};

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    pub ai_enabled: bool,
    pub ai_provider_preset: String,
    pub ai_base_url: String,
    pub ai_model: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            ai_enabled: false,
            ai_provider_preset: "deepseek".into(),
            ai_base_url: "https://api.deepseek.com/v1".into(),
            ai_model: "deepseek-chat".into(),
        }
    }
}

#[derive(Serialize)]
pub struct Status {
    pub config: Config,
    pub ready: bool,
    pub has_key: bool,
    pub cache_count: usize,
}

fn local(url: &Url) -> bool {
    matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn endpoint(base: &str) -> Result<Url> {
    let mut url = Url::parse(base.trim()).map_err(|_| anyhow!("请填写有效的服务地址"))?;
    ensure!(
        url.host().is_some()
            && (url.scheme() == "https" || (url.scheme() == "http" && local(&url)))
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "服务地址请使用 HTTPS，不要包含密钥或查询参数。本机服务可使用 HTTP"
    );
    let path = url
        .path()
        .trim_end_matches('/')
        .trim_end_matches("/chat/completions")
        .trim_end_matches('/');
    let path = if path.is_empty() { "/v1" } else { path };
    url.set_path(&format!("{path}/chat/completions"));
    Ok(url)
}

impl Config {
    pub(super) fn validate(&self) -> Result<Url> {
        ensure!(
            matches!(
                self.ai_provider_preset.as_str(),
                "deepseek" | "openai" | "siliconflow" | "dashscope" | "ollama" | "custom"
            ),
            "请选择服务商"
        );
        ensure!(
            !self.ai_model.trim().is_empty()
                && self.ai_model.len() <= 256
                && !self.ai_model.contains(['\\', '\r', '\n']),
            "请填写模型名称"
        );
        endpoint(&self.ai_base_url)
    }
}

// The endpoint fingerprint travels with the key inside WinCred. Never reuse a
// cloud secret after changing providers, including when testing unsaved edits.
fn prefix(url: &Url) -> String {
    format!("{:x}:", Sha256::digest(url.as_str()))
}
fn saved(d: &Desktop, url: &Url) -> Result<Option<String>> {
    Ok(d.secrets
        .ai_key()?
        .and_then(|s| s.strip_prefix(&prefix(url)).map(str::to_owned)))
}
fn key_for(d: &Desktop, url: &Url, typed: &str) -> Result<String> {
    let key = if typed.trim().is_empty() {
        saved(d, url)?.unwrap_or_default()
    } else {
        typed.trim().to_owned()
    };
    ensure!(local(url) || !key.is_empty(), "请填写该服务的 API 密钥");
    ensure!(
        key.bytes().all(|b| b.is_ascii_graphic()) && key.len() <= 2000,
        "密钥格式无效，请重新填写"
    );
    Ok(key)
}
pub fn status(d: &Desktop) -> Result<Status> {
    let config = d.store.ai_config()?;
    let url = config.validate().ok();
    let has_key = match &url {
        Some(u) => saved(d, u)?.is_some(),
        None => false,
    };
    Ok(Status {
        ready: config.ai_enabled && url.as_ref().is_some_and(|u| local(u) || has_key),
        config,
        has_key,
        cache_count: d.store.ai_count()?,
    })
}
pub fn save(d: &Desktop, mut config: Config, typed: String) -> Result<Status> {
    config.ai_base_url = config.ai_base_url.trim().trim_end_matches('/').to_owned();
    config.ai_model = config.ai_model.trim().to_owned();
    if !config.ai_enabled {
        // Turning off must work even after the user deleted a credential.
        config = d.store.ai_config()?;
        config.ai_enabled = false;
    } else {
        let url = config.validate()?;
        let key = key_for(d, &url, &typed)?;
        if !typed.trim().is_empty() {
            ensure!(
                !config.ai_base_url.contains(&key) && !config.ai_model.contains(&key),
                "密钥只能填在 API 密钥栏"
            );
            d.secrets.set_ai_key(&format!("{}{key}", prefix(&url)))?;
        } else if local(&url) && key.is_empty() {
            d.secrets.delete_ai_key()?;
        }
    }
    d.store.set_ai_config(&config)?;
    status(d)
}
pub async fn test(d: &Desktop, config: Config, typed: String) -> Result<u128> {
    let client = Chat::new(d, config, typed)?;
    let start = Instant::now();
    client.complete("只回答 OK。", "ping").await?;
    Ok(start.elapsed().as_millis())
}

pub async fn list_models(d: &Desktop, base_url: String, typed: String) -> Result<Vec<String>> {
    // Match credentials against the same normalized endpoint as chat, even
    // when the draft does not have a model yet.
    let chat = Chat::connect(d, endpoint(&base_url)?, typed, String::new())?;
    let models = chat.url.join("../models")?;
    let result = chat.models(models, "data", "id").await;
    if result.is_err() && local(&chat.url) {
        return chat
            .models(chat.url.join("/api/tags")?, "models", "name")
            .await;
    }
    result
}

pub(super) struct Chat {
    client: Client,
    pub(super) url: Url,
    key: String,
    pub model: String,
}
impl Chat {
    pub fn new(d: &Desktop, config: Config, typed: String) -> Result<Self> {
        Self::connect(d, config.validate()?, typed, config.ai_model)
    }
    fn connect(d: &Desktop, url: Url, typed: String, model: String) -> Result<Self> {
        let key = key_for(d, &url, &typed)?;
        let proxy = if local(&url) {
            ProxyMode::Direct
        } else {
            d.store.settings()?.proxy
        };
        let client = with_proxy(Client::builder(), &proxy)
            .map_err(|_| anyhow!("请检查代理设置"))?
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("KitStep/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| anyhow!("无法创建 AI 连接"))?;
        Ok(Self {
            client,
            url,
            key,
            model,
        })
    }
    async fn models(&self, url: Url, array: &str, field: &str) -> Result<Vec<String>> {
        let raw = self
            .request(self.client.get(url).timeout(Duration::from_secs(12)), true)
            .await?;
        let mut models: Vec<_> = raw[array]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item[field].as_str())
            .map(str::trim)
            .filter(|id| {
                !id.is_empty()
                    && id.len() <= 256
                    && !id.contains(['\\', '\r', '\n'])
                    && (self.key.is_empty() || !id.contains(&self.key))
            })
            .map(str::to_owned)
            .collect();
        models.sort_unstable();
        models.dedup();
        ensure!(!models.is_empty(), "{UNSUPPORTED}");
        Ok(models)
    }
    pub async fn complete(&self, system: &str, content: &str) -> Result<String> {
        let req = self.client.post(self.url.clone()).json(&json!({
            "model":self.model, "stream":false,
            "messages":[{"role":"system","content":system},{"role":"user","content":content}]
        }));
        let raw = self.request(req, false).await?;
        ensure!(
            raw["choices"][0]["finish_reason"] != "length",
            "AI 回复过长被截断，请换用支持更长输出的模型"
        );
        let text = raw["choices"][0]["message"]["content"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .context("无法读取 AI 回复，请核对接口是否兼容 OpenAI")?;
        ensure!(
            self.key.is_empty() || !text.contains(&self.key),
            "服务返回异常，已丢弃回复"
        );
        Ok(text.to_owned())
    }
    async fn request(&self, mut req: reqwest::RequestBuilder, listing: bool) -> Result<Value> {
        if !self.key.is_empty() {
            req = req.bearer_auth(&self.key);
        }
        let mut res = req.send().await.map_err(|e| {
            if e.is_timeout() {
                anyhow!("AI 请求超时，请稍后重试")
            } else {
                anyhow!("连接失败，请检查服务地址、网络和代理")
            }
        })?;
        match res.status().as_u16() {
            200..=299 => (),
            401 | 403 => bail!("认证失败，请检查 API 密钥或模型权限"),
            404 | 405 | 501 if listing => bail!("{UNSUPPORTED}"),
            404 => bail!("未找到服务或模型，请检查地址和模型名"),
            429 => bail!("请求过于频繁或额度不足，请稍后重试"),
            code => bail!("AI 服务请求失败（HTTP {code}）"),
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = res
            .chunk()
            .await
            .map_err(|_| anyhow!("AI 响应中断或超时"))?
        {
            ensure!(bytes.len() + chunk.len() <= 1024 * 1024, "AI 返回内容过大");
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| {
            if listing {
                anyhow!(UNSUPPORTED)
            } else {
                anyhow!("无法读取 AI 回复，请核对接口是否兼容 OpenAI")
            }
        })
    }
}

const UNSUPPORTED: &str = "该接口暂不支持拉取模型列表，可直接手动输入模型名";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_only_on_loopback_and_normalize_urls() {
        for host in ["localhost", "127.0.0.1", "[::1]"] {
            for suffix in ["", "/", "/v1/", "/v1/chat/completions"] {
                let u = endpoint(&format!("http://{host}:11434{suffix}")).unwrap();
                assert!(local(&u));
                assert_eq!(u.path(), "/v1/chat/completions");
            }
        }
        assert!(!local(&endpoint("https://localhost.example.org").unwrap()));
        assert_eq!(
            endpoint("https://example.org/compatible-mode/v1/")
                .unwrap()
                .path(),
            "/compatible-mode/v1/chat/completions"
        );
        for url in [
            "http://localhost.example.org",
            "https://secret@example.org",
            "https://example.org/?key=bad",
            "file:///foo",
        ] {
            assert!(endpoint(url).is_err());
        }
    }
}
