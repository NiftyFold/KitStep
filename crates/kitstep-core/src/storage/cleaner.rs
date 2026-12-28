use super::*;
use crate::cleaner::Ignored;

impl StateStore {
    pub fn cleaner_ignored(&self) -> Result<Vec<Ignored>> {
        let db = self.db();
        let mut stmt = db.prepare(
            "SELECT path, app, added_at FROM cleaner_ignored_paths ORDER BY added_at DESC, path",
        )?;
        Ok(stmt
            .query_map([], |r| {
                Ok(Ignored {
                    path: r.get(0)?,
                    app: r.get(1)?,
                    added_at: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn ignore_cleaner(&self, path: &str, app: &str) -> Result<()> {
        self.db().execute(
            "INSERT OR IGNORE INTO cleaner_ignored_paths(path,app) VALUES (?,?)",
            [path, app],
        )?;
        Ok(())
    }

    pub fn restore_cleaner(&self, path: &str) -> Result<()> {
        self.db()
            .execute("DELETE FROM cleaner_ignored_paths WHERE path=?", [path])?;
        Ok(())
    }
}
