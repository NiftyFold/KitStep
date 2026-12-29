use super::*;
use crate::{key, version::ProductInfo};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Installation {
    Installed,
    Missing,
    Uncertain,
}

#[derive(Clone, Debug)]
pub(super) struct Evidence {
    pub name: String,
    aliases: Vec<String>,
    publisher: Option<String>,
}

fn alias(text: &str) -> Option<String> {
    static NOISE: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"(?i)(?:^|[\s._()\-]+)(?:temp|tmp|setup|install(?:er)?|update(?:r)?|win(?:dows)?(?:32|64)?|x64|x86|arm64|v?\d+(?:\.\d+){1,3}|安装程序|安装包)(?:\b|$)").unwrap()
    });
    let id = key(&NOISE.replace_all(&text.replace('_', " "), ""));
    (!id.is_empty()).then_some(id)
}

impl Evidence {
    pub fn new(name: &str, path: &Path, info: &ProductInfo) -> Self {
        let aliases = [
            info.product_name.as_deref(),
            info.file_description.as_deref(),
            path.file_stem().and_then(|s| s.to_str()),
            Some(name),
        ]
        .into_iter()
        .flatten()
        .filter_map(alias)
        .collect();
        Self {
            name: name.into(),
            aliases,
            publisher: info.company_name.as_deref().map(key),
        }
    }
}

fn matches(app: &App, id: &str) -> bool {
    !id.is_empty()
        && (key(&app.name) == id
            || key(label(&app.root)) == id
            || app
                .icon
                .as_ref()
                .and_then(|p| p.file_stem())
                .and_then(|s| s.to_str())
                .is_some_and(|s| key(s) == id)
            || app.name.rsplit_once(' ').is_some_and(|(base, suffix)| {
                app.version.is_some() && scan::valid(suffix) == app.version && key(base) == id
            }))
}

impl ContextData {
    pub(super) fn is_target(&self, path: &Path) -> bool {
        let target = norm(path);
        self.apps
            .iter()
            .chain(&self.hints)
            .any(|a| a.icon.as_ref().is_some_and(|p| norm(p) == target))
    }

    pub(super) fn identify(
        &self,
        root: &Path,
        evidence: &Evidence,
    ) -> (Option<&App>, Installation) {
        use Installation::*;
        if let Some(app) = self.owner(root, &evidence.name) {
            return (Some(app), Installed);
        }
        let primary = key(&evidence.name);
        let publisher = |a: &App| {
            evidence
                .publisher
                .as_ref()
                .is_some_and(|company| a.publisher.as_deref().is_some_and(|p| key(p) == *company))
        };
        for id in std::iter::once(&primary).chain(&evidence.aliases) {
            let mut found: Vec<_> = self
                .apps
                .iter()
                .chain(&self.hints)
                .filter(|a| matches(a, id))
                .collect();
            if found.is_empty() {
                continue;
            }
            if found.iter().any(|a| publisher(a)) {
                found.retain(|a| publisher(a));
            }
            let first = found[0];
            if found.iter().all(|a| {
                norm(&a.root) == norm(&first.root)
                    && (a.version.is_none() || a.version == first.version)
            }) {
                return (Some(first), Installed);
            }
            return (None, Uncertain);
        }
        // A publisher can ship several products. It can veto an orphan verdict,
        // but on its own cannot supply another product's version.
        if !self.index_complete || self.apps.iter().chain(&self.hints).any(publisher) {
            (None, Uncertain)
        } else {
            (None, Missing)
        }
    }
}

fn hint(folders: &Folders, hints: &mut Vec<App>, name: String, path: PathBuf) {
    let Some(parent) = path.parent() else { return };
    let file = label(&path).to_lowercase();
    if !file.ends_with(".exe")
        || file.starts_with("unins")
        || file.starts_with("setup")
        || folders.guard(&path, false).is_err()
        || !path.is_file()
    {
        return;
    }
    hints.push(App {
        name,
        root: parent.to_owned(),
        icon: Some(path),
        publisher: None,
        version: None,
    });
}

#[cfg(any(windows, test))]
pub(super) fn add_links(folders: &Folders, hints: &mut Vec<App>, links: Vec<(String, PathBuf)>) {
    for (name, path) in links {
        hint(folders, hints, name, path);
    }
}

// Only direct executables and one level of application folders. No recursive
// discovery or extra hot-directory scans from these paths.
pub(super) fn programs(folders: &Folders, hints: &mut Vec<App>) -> bool {
    let root = folders.local.join("Programs");
    if root.try_exists().is_ok_and(|exists| !exists) {
        return true;
    }
    if folders.guard(&root, false).is_err() {
        return false;
    }
    let mut dirs = vec![root.clone()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            return false;
        };
        for entry in entries {
            let Ok(entry) = entry else { return false };
            let Ok(meta) = entry.metadata() else {
                return false;
            };
            let path = entry.path();
            if platform::linked(&meta) {
                continue;
            }
            if meta.is_dir() && dir == root && folders.guard(&path, false).is_ok() {
                dirs.push(path);
            } else if meta.is_file()
                && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            {
                hint(folders, hints, stem.into(), path);
            }
        }
    }
    true
}
