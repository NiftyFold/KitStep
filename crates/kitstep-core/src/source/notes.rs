use super::*;
use anyhow::{Context, Result, ensure};

const EMPTY: &str = "未找到这个版本的公开发布说明，请检查更新后重试";

pub(crate) fn version_tag(tag: &str) -> &str {
    let tag = tag.trim();
    tag.strip_prefix(['v', 'V'])
        .filter(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or(tag)
}

fn public_body<'a>(item: &'a Value, tag: &str, pre: bool) -> Option<&'a str> {
    (item["draft"] == false
        && (pre || item["prerelease"] == false)
        && version_tag(item["tag_name"].as_str()?) == version_tag(tag))
    .then(|| item["body"].as_str().unwrap_or_default())
}

impl GitHubReleaseSource {
    // The drawer may have used a token or an imported watch. Only a matching
    // anonymous response may supply text for a third-party model.
    pub(crate) async fn public_notes(
        &self,
        db: &StateStore,
        repo: &str,
        tag: &str,
        pre: bool,
        displayed: &str,
    ) -> Result<String> {
        ensure!(
            self.scope == "public" && valid_repo(repo),
            "无法核对公开发布说明"
        );
        let tag = tag.trim();
        ensure!(
            !tag.is_empty() && tag != "." && tag != "..",
            "无法核对发布标签"
        );
        let version = version_tag(tag);
        let key = format!("public:notes:{}/{version}", repo.to_ascii_lowercase());
        for cache in [self.key(repo, pre), self.key(repo, !pre), key.clone()] {
            let Some(bytes) = db.github_cache(&cache)?.bytes else {
                continue;
            };
            let Ok(raw) = serde_json::from_slice::<Value>(&bytes) else {
                continue;
            };
            let releases = raw
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or(std::slice::from_ref(&raw));
            for item in releases {
                if let Some(body) = public_body(item, tag, pre)
                    && (displayed.trim().is_empty() || body.trim() == displayed.trim())
                {
                    ensure!(!body.trim().is_empty(), EMPTY);
                    return Ok(body.to_owned());
                }
            }
        }

        // "latest" may already be a different release. Escape the complete
        // tag as one path segment, including slashes in namespaced tags.
        let mut tags = vec![tag.to_owned()];
        if version.starts_with(|c: char| c.is_ascii_digit()) {
            tags.push(if version == tag {
                format!("v{tag}")
            } else {
                version.to_owned()
            });
        }
        for candidate in tags {
            let mut url = reqwest::Url::parse("https://api.github.com")?;
            url.path_segments_mut().unwrap().push(&candidate);
            let path = format!("repos/{repo}/releases/tags{}", url.path());
            let Some(item) = self.get::<Value>(path).await.map_err(anyhow::Error::msg)? else {
                continue;
            };
            let body = public_body(&item, tag, pre).context("无法核对该标签的公开发布说明")?;
            ensure!(!body.trim().is_empty(), EMPTY);
            db.record_check(
                &key,
                self.now(),
                Some(("", &serde_json::to_vec(&item)?)),
                None,
            )?;
            return Ok(body.to_owned());
        }
        anyhow::bail!("无法公开访问该版本，请核对仓库和发布标签")
    }
}
