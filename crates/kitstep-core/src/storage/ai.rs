use super::*;
use crate::ai::{Answer, Config};

impl StateStore {
    // Separate from exported/imported preferences so importing a manifest
    // cannot enable AI or redirect a saved credential.
    pub(crate) fn ai_config(&self) -> Result<Config> {
        let raw: Option<String> = self
            .db()
            .query_row("SELECT value FROM app_settings WHERE id=4", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(raw
            .map(|s| serde_json::from_str(&s))
            .transpose()?
            .unwrap_or_default())
    }
    pub(crate) fn set_ai_config(&self, config: &Config) -> Result<()> {
        self.db()
            .execute("REPLACE INTO app_settings VALUES(4,?)", [json(config)?])?;
        Ok(())
    }
    pub(crate) fn cached_ai(&self, key: &str, model: Option<&str>) -> Result<Option<Answer>> {
        let raw: Option<String> = self
            .db()
            .query_row(
                "SELECT payload_json FROM ai_cache WHERE cache_key=?1 AND (?2 IS NULL OR model=?2)",
                params![key, model],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
    }
    pub(crate) fn cache_ai(
        &self,
        key: &str,
        kind: &str,
        model: &str,
        answer: &Answer,
    ) -> Result<()> {
        self.db().execute(
            "REPLACE INTO ai_cache VALUES(?,?,?,?,unixepoch())",
            params![key, kind, model, json(answer)?],
        )?;
        Ok(())
    }
    pub fn ai_count(&self) -> Result<usize> {
        Ok(self
            .db()
            .query_row("SELECT count(*) FROM ai_cache", [], |r| r.get(0))?)
    }
    pub fn clear_ai_cache(&self) -> Result<()> {
        self.db().execute("DELETE FROM ai_cache", [])?;
        Ok(())
    }
}
