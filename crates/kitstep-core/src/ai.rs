/// Input must be approved, redacted public metadata. Suggestions require resolver verification.
#[async_trait::async_trait]
pub trait AiEnhancer: Send + Sync {
    async fn suggest_repositories(
        &self,
        name: &str,
        public_hints: &[String],
    ) -> Result<Vec<String>, String>;
    async fn summarize(&self, repository: &str, tag: &str, notes: &str) -> Result<String, String>;
}
mod client;
mod jobs;
mod privacy;
#[cfg(test)]
mod tests;

use crate::{desktop::Desktop, source::GitHubReleaseSource, storage::StateStore};
use anyhow::{Context, Result, anyhow, bail, ensure};
pub use client::{Config, Status, list_models, save, status, test};
use futures::{StreamExt, stream};
pub use jobs::{Answer, Input};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Serialize, Clone)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub stage: &'static str,
    pub results: Vec<Outcome>,
}
#[derive(Serialize, Clone)]
pub struct Outcome {
    pub index: usize,
    pub answer: Option<Answer>,
    pub error: Option<String>,
}
fn parse(content: &str) -> Result<Vec<Value>> {
    let trimmed = content.trim();
    let fenced = trimmed
        .split_once("```")
        .and_then(|(_, rest)| rest.rsplit_once("```").map(|(body, _)| body))
        .unwrap_or(trimmed);
    let text = fenced
        .trim()
        .trim_matches('`')
        .trim_start_matches("json")
        .trim_start_matches("JSON")
        .trim();
    let mut raw: Value = serde_json::from_str(trimmed)
        .or_else(|_| serde_json::from_str(text))
        .or_else(|_| {
            let start = text.find(['[', '{']).context("missing")?;
            let end = text
                .rfind([']', '}'])
                .filter(|&e| e > start)
                .context("missing")?;
            serde_json::from_str(&text[start..=end]).map_err(anyhow::Error::from)
        })
        .map_err(|_| anyhow!("AI 回复不是有效的 JSON，请重试"))?;
    if raw.is_object() {
        if raw["items"].is_array() {
            raw = raw["items"].take()
        } else {
            return Ok(vec![raw]);
        }
    }
    match raw {
        Value::Array(v) => Ok(v),
        _ => bail!("AI 回复格式不完整，请重试"),
    }
}
pub fn cached(db: &StateStore, inputs: &[Input]) -> Result<Vec<Outcome>> {
    let config = db.ai_config()?;
    cached_for(db, inputs, &config.ai_model, config.validate()?.as_str())
}
fn cached_for(
    db: &StateStore,
    inputs: &[Input],
    model: &str,
    endpoint: &str,
) -> Result<Vec<Outcome>> {
    let mut hits = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        let mut answer = db.cached_ai(&input.key(model, Some(endpoint)), None)?;
        if answer.is_none() && !matches!(input, Input::Repo { .. }) {
            answer = db.cached_ai(&input.key(model, None), Some(model))?;
        }
        if let Some(answer) = answer {
            hits.push(Outcome {
                index,
                answer: Some(answer),
                error: None,
            });
        }
    }
    Ok(hits)
}
struct Session<'a> {
    chat: client::Chat,
    db: &'a StateStore,
    github: Option<GitHubReleaseSource>,
}
impl Session<'_> {
    async fn batch(
        &self,
        inputs: &[Input],
        ids: &[usize],
        verify: impl Fn(),
    ) -> Result<Vec<Outcome>> {
        let gh = self.github.as_ref();
        let mut metadata = Vec::new();
        for (id, index) in ids.iter().enumerate() {
            let mut value = inputs[*index].metadata(self.db, gh).await?;
            value["id"] = json!(id);
            metadata.push(value);
        }
        let first = &inputs[ids[0]];
        let reply = self
            .chat
            .complete(&first.prompt(), &serde_json::to_string(&metadata)?)
            .await?;
        let items = parse(&reply)?;
        if matches!(first, Input::Repo { .. }) {
            verify();
        }
        let mut out = Vec::new();
        for (id, &index) in ids.iter().enumerate() {
            let input = &inputs[index];
            let item = items
                .iter()
                .find(|i| {
                    i["id"] == id
                        || i["id"].as_str().and_then(|s| s.parse::<usize>().ok()) == Some(id)
                })
                .or_else(|| {
                    items
                        .get(id)
                        .filter(|i| i["id"].is_null() && ids.len() == items.len())
                });
            let result = match item {
                Some(item) => input.answer(item, gh).await,
                None => Err(anyhow!("AI 未返回此项，请重试")),
            };
            match result {
                Ok(answer) => {
                    self.db.cache_ai(
                        &input.key(&self.chat.model, Some(self.chat.url.as_str())),
                        input.kind(),
                        &self.chat.model,
                        &answer,
                    )?;
                    out.push(Outcome {
                        index,
                        answer: Some(answer),
                        error: None,
                    });
                }
                Err(e) => out.push(Outcome {
                    index,
                    answer: None,
                    error: Some(e.to_string()),
                }),
            }
        }
        Ok(out)
    }
    async fn process(
        &self,
        inputs: &[Input],
        force: bool,
        cancel: &AtomicBool,
        emit: impl Fn(Progress) + Sync,
    ) -> Result<Vec<Outcome>> {
        let total = inputs.len();
        let first = inputs.first().context("请先选择要处理的项目")?;
        ensure!(
            inputs.iter().all(|i| i.kind() == first.kind()),
            "请选择同类项目"
        );
        let mut results = if force {
            Vec::new()
        } else {
            cached_for(self.db, inputs, &self.chat.model, self.chat.url.as_str())?
        };
        let pending: Vec<_> = (0..total)
            .filter(|i| !results.iter().any(|r| r.index == *i))
            .collect();
        let done = AtomicUsize::new(results.len());
        let report = |stage, results| {
            emit(Progress {
                done: done.load(Ordering::Relaxed),
                total,
                stage,
                results,
            })
        };
        let stage = match first {
            Input::Cleaner { .. } => "正在用 AI 识别更新文件",
            Input::ReleaseTranslation { .. } => "正在翻译公开发布说明",
            Input::Release { .. } => "正在提炼公开发布说明",
            Input::Repo { .. } => "正在寻找开源仓库",
        };
        report(stage, results.clone());
        let batches = pending
            .chunks(first.batch())
            .map(|ids| async {
                let result = self
                    .batch(inputs, ids, || report("正在通过 GitHub 核实仓库", vec![]))
                    .await;
                match result {
                    Ok(rows) => rows,
                    Err(e) => ids
                        .iter()
                        .map(|&index| Outcome {
                            index,
                            answer: None,
                            error: Some(e.to_string()),
                        })
                        .collect(),
                }
            })
            .collect::<Vec<_>>();
        let batches =
            stream::iter(batches).buffer_unordered(if matches!(first, Input::Release { .. }) {
                2
            } else {
                1
            });
        futures::pin_mut!(batches);
        let cancelled = async {
            while !cancel.load(Ordering::Acquire) {
                tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            }
        };
        tokio::pin!(cancelled);
        loop {
            tokio::select! {
                biased;
                _=&mut cancelled=>break,
                batch=batches.next()=>{
                    let Some(batch)=batch else{break};
                    done.fetch_add(batch.len(),Ordering::Relaxed);
                    report(stage,batch.clone());
                    results.extend(batch);
                }
            }
        }
        Ok(results)
    }
}

pub async fn run(
    d: &Desktop,
    inputs: &[Input],
    force: bool,
    cancel: &AtomicBool,
    emit: impl Fn(Progress) + Sync,
) -> Result<Vec<Outcome>> {
    let config = d.store.ai_config()?;
    ensure!(config.ai_enabled, "请先启用 AI 辅助");
    let github = match inputs.first() {
        Some(Input::Release { .. } | Input::ReleaseTranslation { .. }) => Some(
            GitHubReleaseSource::anonymous(&d.store.settings()?.proxy)
                .map_err(anyhow::Error::msg)?,
        ),
        Some(Input::Repo { .. }) => Some(
            GitHubReleaseSource::configured(
                d.secrets.github_token()?,
                None,
                &d.store.settings()?.proxy,
            )
            .map_err(anyhow::Error::msg)?,
        ),
        _ => None,
    };
    Session {
        chat: client::Chat::new(d, config, String::new())?,
        db: &d.store,
        github,
    }
    .process(inputs, force, cancel, emit)
    .await
}
