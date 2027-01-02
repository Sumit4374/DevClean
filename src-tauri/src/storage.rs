use crate::{model::*, policy::Policy};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use std::path::Path;

type Result<T> = std::result::Result<T, String>;
fn json(value: &impl Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}
fn decode<T: DeserializeOwned>(data: String) -> Result<T> {
    serde_json::from_str(&data).map_err(|e| e.to_string())
}
fn db_error(e: rusqlite::Error) -> String {
    format!("Local storage: {e}")
}

const NODE_FIELDS: &str = "id,parent,name,path,allocated,apparent,direct_allocated,direct_apparent,modified,project,kind,children,partial";
fn read_node(row: &rusqlite::Row<'_>) -> rusqlite::Result<Node> {
    let kind: String = row.get(10)?;
    let category = match kind.as_str() {
        "Dependencies" => Some(Category::Dependencies),
        "Build" => Some(Category::Build),
        "Cache" => Some(Category::Cache),
        "Environment" => Some(Category::Environment),
        "Files" | "Folders" => None,
        _ => return Err(rusqlite::Error::InvalidQuery),
    };
    Ok(Node {
        id: row.get::<_, i64>(0)? as usize,
        parent: row.get::<_, Option<i64>>(1)?.map(|id| id as usize),
        name: row.get(2)?,
        path: row.get(3)?,
        size: Size {
            allocated: row.get::<_, i64>(4)? as u64,
            apparent: row.get::<_, i64>(5)? as u64,
        },
        direct: Size {
            allocated: row.get::<_, i64>(6)? as u64,
            apparent: row.get::<_, i64>(7)? as u64,
        },
        modified: row.get(8)?,
        project: row.get::<_, Option<i64>>(9)?.map(|id| id as usize),
        category,
        directory: kind != "Files",
        children: row.get::<_, i64>(11)? as usize,
        partial: row.get(12)?,
    })
}
fn bytes(value: u64) -> Result<i64> {
    i64::try_from(value).map_err(|_| "Storage exceeds SQLite range".into())
}

pub struct Store(pub(crate) Connection, Vec<String>);

pub const STALE_CONFIG: &str =
    "Settings changed elsewhere. Reload your settings before trying again.";

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PolicyKind {
    Protected,
    Excluded,
}

pub enum ConfigChange {
    Approve(Vec<String>),
    IncludeEnvironment(Box<crate::environment::Location>),
    RemoveEnvironment(String),
    RemoveRoot(String),
    Theme(Theme),
    Units(Units),
    ScanSettings {
        depth: u16,
        concurrency: usize,
        retention: usize,
        exclusions: Vec<String>,
    },
    Project {
        scan: i64,
        id: usize,
        policy: PolicyKind,
        enabled: bool,
    },
    SetPolicy {
        policy: PolicyKind,
        path: String,
    },
    RemovePolicy {
        policy: PolicyKind,
        path: String,
    },
}
impl PolicyKind {
    fn paths(self, config: &mut Config) -> &mut Vec<String> {
        match self {
            Self::Protected => &mut config.protected,
            Self::Excluded => &mut config.excluded,
        }
    }
}

fn read_config(db: &Connection, application_paths: &[String]) -> Result<Config> {
    let (generation, data) = db.query_row(
        "SELECT generation, (SELECT data FROM config WHERE id=1) FROM policy_revision WHERE id=1",
        [], |row| Ok((row.get::<_,i64>(0)?,row.get::<_,Option<String>>(1)?))
    ).map_err(db_error)?;
    let mut config: Config = data.map_or(Ok(Config::default()), decode)?;
    config.generation = generation;
    config.application_paths = application_paths.to_vec();
    Ok(config)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_paths(path, vec![])
    }
    pub fn open_with_paths(path: &Path, mut application_paths: Vec<String>) -> Result<Self> {
        if path.is_absolute() {
            let db = path.to_str().ok_or("Database path must be UTF-8")?;
            for suffix in ["", "-wal", "-shm", "-journal"] {
                application_paths.push(format!("{db}{suffix}"));
            }
        }
        let mut db = Connection::open(path).map_err(db_error)?;
        db.execute_batch("PRAGMA foreign_keys=ON;PRAGMA secure_delete=ON;")
            .map_err(db_error)?;
        let version: i64 = db
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(db_error)?;
        if version != 5 {
            let tx = db
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(db_error)?;
            // Another instance may have migrated the database while we waited.
            let version: i64 = tx
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .map_err(db_error)?;
            if !(0..=5).contains(&version) {
                return Err("Unsupported database version".into());
            }
            if version == 0 {
                tx.execute_batch(include_str!("../migrations/001.sql"))
                    .map_err(db_error)?;
            }
            if version < 2 {
                tx.execute_batch(include_str!("../migrations/002.sql"))
                    .map_err(db_error)?;
                let mut rows = tx.prepare("SELECT id,data FROM scans").map_err(db_error)?;
                for row in rows
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                    .map_err(db_error)?
                {
                    let (id, data) = row.map_err(db_error)?;
                    let mut summary: Summary = decode(data)?;
                    summary.id = id;
                    summary.reclaimable = Size::default();
                    tx.execute(
                        "UPDATE scans SET history=? WHERE id=?",
                        params![json(&History::from(&summary))?, id],
                    )
                    .map_err(db_error)?;
                }
                drop(rows);
            }
            if version < 3 {
                tx.execute_batch(include_str!("../migrations/003.sql"))
                    .map_err(db_error)?;
            }
            if version < 4 {
                tx.execute_batch(include_str!("../migrations/004.sql"))
                    .map_err(db_error)?;
            }
            if version < 5 {
                tx.execute_batch(include_str!("../migrations/005.sql"))
                    .map_err(db_error)?;
            }
            tx.commit().map_err(db_error)?;
        }
        Ok(Self(db, application_paths))
    }
    pub fn config(&self) -> Result<Config> {
        read_config(&self.0, &self.1)
    }
    pub fn update_config(&mut self, expected: i64, change: ConfigChange) -> Result<Config> {
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let mut config = read_config(&tx, &self.1)?;
        if config.generation != expected {
            return Err(STALE_CONFIG.into());
        }
        let previous = config.clone();
        match change {
            ConfigChange::Approve(paths) => {
                if paths.is_empty() || paths.len() > 32 {
                    return Err("Select 1 to 32 folders".into());
                }
                for path in paths {
                    config.approve_root(&path)?;
                }
            }
            ConfigChange::IncludeEnvironment(location) => config.include_environment(*location)?,
            ConfigChange::RemoveEnvironment(id) => config.remove_environment(&id)?,
            ConfigChange::RemoveRoot(path) => {
                if !config.roots.contains(&path) {
                    return Err("Unknown folder".into());
                }
                config.roots.retain(|p| p != &path);
                config.grants.remove(&path);
                config
                    .environments
                    .retain(|p, _| !Path::new(p).starts_with(&path));
            }
            ConfigChange::Theme(theme) => config.settings.theme = theme,
            ConfigChange::Units(units) => config.settings.units = units,
            ConfigChange::ScanSettings {
                depth,
                concurrency,
                retention,
                exclusions,
            } => {
                config.settings.depth = depth;
                config.settings.concurrency = concurrency;
                config.settings.retention = retention;
                config.settings.exclusions = exclusions;
            }
            ConfigChange::Project {
                scan,
                id,
                policy,
                enabled,
            } => {
                let data: String = tx
                    .query_row("SELECT data FROM scans WHERE id=?", [scan], |r| r.get(0))
                    .optional()
                    .map_err(db_error)?
                    .ok_or("Unknown scan")?;
                let path = decode::<Summary>(data)?
                    .projects
                    .into_iter()
                    .find(|p| p.id == id)
                    .ok_or("Unknown project")?
                    .path;
                let list = policy.paths(&mut config);
                list.retain(|p| p != &path);
                if enabled {
                    list.push(path)
                }
            }
            ConfigChange::SetPolicy { policy, path } => {
                let list = policy.paths(&mut config);
                if !list.contains(&path) {
                    list.push(path)
                }
            }
            ConfigChange::RemovePolicy { policy, path } => {
                let list = policy.paths(&mut config);
                if !list.contains(&path) {
                    return Err("Unknown policy path".into());
                }
                list.retain(|p| p != &path);
            }
        }
        Policy::new(&config)?;
        let changed = previous.roots != config.roots
            || previous.environments != config.environments
            || previous.grants != config.grants
            || previous.protected != config.protected
            || previous.excluded != config.excluded
            || previous.settings.exclusions != config.settings.exclusions
            || previous.settings.depth != config.settings.depth;
        config.generation += 1;
        tx.execute(
            "UPDATE policy_revision SET generation=?, revision=revision+? WHERE id=1",
            params![config.generation, changed],
        )
        .map_err(db_error)?;
        tx.execute(
            "INSERT OR REPLACE INTO config VALUES (1,?)",
            [json(&config)?],
        )
        .map_err(db_error)?;
        if previous.settings.retention != config.settings.retention {
            tx.execute(
                "DELETE FROM scans WHERE id NOT IN (SELECT id FROM scans ORDER BY id DESC LIMIT ?)",
                [config.settings.retention as i64],
            )
            .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)?;
        Ok(config)
    }
    pub fn save_scan(&mut self, mut report: Report) -> Result<Summary> {
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let retention = read_config(&tx, &self.1)?.settings.retention;
        let summary = &mut report.summary;
        tx.execute(
            "INSERT INTO scans(finished,data) VALUES (?,'')",
            [summary.finished],
        )
        .map_err(db_error)?;
        summary.id = tx.last_insert_rowid();
        tx.execute(
            "UPDATE scans SET data=?,history=? WHERE id=?",
            params![json(summary)?, json(&History::from(&*summary))?, summary.id],
        )
        .map_err(db_error)?;
        {
            let mut insert = tx
                .prepare("INSERT INTO nodes(scan,id,parent,name,path,allocated,apparent,direct_allocated,direct_apparent,modified,project,kind,children,partial) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
                .map_err(db_error)?;
            for node in &report.nodes {
                insert
                    .execute(params![
                        summary.id,
                        node.id as i64,
                        node.parent.map(|i| i as i64),
                        node.name,
                        node.path,
                        bytes(node.size.allocated)?,
                        bytes(node.size.apparent)?,
                        bytes(node.direct.allocated)?,
                        bytes(node.direct.apparent)?,
                        node.modified,
                        node.project.map(|i| i as i64),
                        match node.category {
                            Some(Category::Dependencies) => "Dependencies",
                            Some(Category::Build) => "Build",
                            Some(Category::Cache) => "Cache",
                            Some(Category::Environment) => "Environment",
                            None if node.directory => "Folders",
                            None => "Files",
                        },
                        node.children as i64,
                        node.partial
                    ])
                    .map_err(db_error)?;
            }
        }
        tx.execute(
            "DELETE FROM scans WHERE id NOT IN (SELECT id FROM scans ORDER BY id DESC LIMIT ?)",
            [retention as i64],
        )
        .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(report.summary)
    }
    pub(crate) fn plan_revision(&self, scan: i64) -> Result<Option<i64>> {
        self.0.query_row(
            "SELECT revision FROM policy_revision WHERE id=1 AND EXISTS(SELECT 1 FROM scans WHERE id=?)",
            [scan],
            |r|r.get(0),
        ).optional().map_err(db_error)
    }
    #[cfg(test)]
    pub(crate) fn policy_revision(&self) -> Result<i64> {
        self.0
            .query_row("SELECT revision FROM policy_revision WHERE id=1", [], |r| {
                r.get(0)
            })
            .map_err(db_error)
    }
    pub(crate) fn plan_source(&self, scan: i64) -> Result<(i64, Config, Summary)> {
        let tx = self.0.unchecked_transaction().map_err(db_error)?;
        let revision = self
            .plan_revision(scan)?
            .ok_or("Scan is no longer available. Select a retained scan.")?;
        let config = self.config()?;
        let summary = self
            .summary(Some(scan))?
            .ok_or("Scan is no longer available")?;
        tx.commit().map_err(db_error)?;
        Ok((revision, config, summary))
    }
    pub fn summary(&self, scan: Option<i64>) -> Result<Option<Summary>> {
        let sql = if scan.is_some() {
            "SELECT data FROM scans WHERE id=?"
        } else {
            "SELECT data FROM scans ORDER BY id DESC LIMIT 1"
        };
        let data = if let Some(id) = scan {
            self.0.query_row(sql, [id], |r| r.get(0))
        } else {
            self.0.query_row(sql, [], |r| r.get(0))
        }
        .optional()
        .map_err(db_error)?;
        let Some(data) = data else { return Ok(None) };
        let mut summary = decode(data)?;
        Policy::new(&self.config()?)?.apply(&mut summary);
        Ok(Some(summary))
    }
    pub fn node(&self, scan: i64, id: usize) -> Result<Node> {
        self.0
            .prepare_cached(&format!(
                "SELECT {NODE_FIELDS} FROM nodes WHERE scan=? AND id=?"
            ))
            .map_err(db_error)?
            .query_row(params![scan, id as i64], read_node)
            .map_err(db_error)
    }
    pub(crate) fn verification_nodes(
        &self,
        scan: i64,
        paths: &str,
    ) -> Result<std::collections::HashMap<String, Node>> {
        let mut stmt = self.0.prepare_cached(&format!(
            "SELECT {NODE_FIELDS} FROM nodes WHERE scan=? AND path IN (SELECT value FROM json_each(?))"
        )).map_err(db_error)?;
        stmt.query_map(params![scan, paths], read_node)
            .map_err(db_error)?
            .map(|row| row.map(|node| (node.path.clone(), node)).map_err(db_error))
            .collect()
    }
    pub fn children(
        &self,
        scan: i64,
        parent: Option<usize>,
        request: &PageRequest,
    ) -> Result<Page> {
        if request.offset > crate::scanner::MAX_NODES
            || request.query.len() > 256
            || request.category.len() > 24
        {
            return Err("Invalid directory page request".into());
        }
        if !self
            .0
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM scans WHERE id=?)",
                [scan],
                |r| r.get::<_, bool>(0),
            )
            .map_err(db_error)?
        {
            return Err("Snapshot is no longer available".into());
        }
        let order = match request.sort {
            Sort::Size => "allocated DESC,id",
            Sort::Name => "name COLLATE NOCASE,id",
        };
        let filter = "FROM nodes WHERE scan=?1 AND parent IS ?2 AND (?3='' OR kind=?3 OR (?3='Folders' AND kind!='Files')) AND (?4='' OR instr(lower(name),lower(?4))>0)";
        let parent = parent.map(|id| id as i64);
        let (count, allocated) = self
            .0
            .query_row(
                &format!("SELECT count(*), COALESCE(sum(allocated),0) {filter}"),
                params![scan, parent, request.category, request.query],
                |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as u64)),
            )
            .map_err(db_error)?;
        let mut query = self
            .0
            .prepare_cached(&format!(
                "SELECT {NODE_FIELDS} {filter} ORDER BY {order} LIMIT ?5 OFFSET ?6"
            ))
            .map_err(db_error)?;
        let items = query
            .query_map(
                params![
                    scan,
                    parent,
                    request.category,
                    request.query,
                    PAGE_SIZE as i64,
                    request.offset as i64
                ],
                read_node,
            )
            .map_err(db_error)?
            .map(|item| item.map_err(db_error))
            .collect::<Result<Vec<_>>>()?;
        let next = request.offset + items.len();
        Ok(Page {
            items,
            count,
            allocated,
            next: (next < count).then_some(next),
        })
    }
    pub fn ancestors(&self, scan: i64, mut id: usize) -> Result<Vec<Node>> {
        let mut trail = Vec::new();
        loop {
            let item = self.node(scan, id)?;
            let parent = item.parent;
            trail.push(item);
            if let Some(p) = parent.filter(|p| *p < id) {
                id = p;
            } else {
                break;
            }
        }
        trail.reverse();
        Ok(trail)
    }
    pub fn search(&self, scan: i64, query: &str) -> Result<Vec<Node>> {
        if query.is_empty() || query.len() > 256 {
            return Err("Enter 1 to 256 bytes".into());
        }
        let mut stmt = self
            .0
            .prepare(
                &format!("SELECT {NODE_FIELDS} FROM nodes WHERE scan=? AND instr(lower(name), lower(?))>0 LIMIT 80"),
            )
            .map_err(db_error)?;
        stmt.query_map(params![scan, query], read_node)
            .map_err(db_error)?
            .map(|item| item.map_err(db_error))
            .collect()
    }
    pub fn history(&self) -> Result<Vec<History>> {
        let mut query = self
            .0
            .prepare("SELECT history FROM scans ORDER BY id DESC")
            .map_err(db_error)?;
        query
            .query_map([], |row| row.get(0))
            .map_err(db_error)?
            .map(|item| decode(item.map_err(db_error)?))
            .collect()
    }
}
#[derive(Serialize, serde::Deserialize)]
pub struct History {
    pub id: i64,
    finished: i64,
    roots: Vec<String>,
    size: Size,
    projects: usize,
    reclaimable: Size,
}
impl From<&Summary> for History {
    fn from(s: &Summary) -> Self {
        Self {
            id: s.id,
            finished: s.finished,
            roots: s.roots.clone(),
            size: s.size,
            projects: s.projects.len(),
            reclaimable: s.reclaimable,
        }
    }
}

pub const PAGE_SIZE: usize = 200;
#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct PageRequest {
    pub offset: usize,
    pub query: String,
    pub category: String,
    pub sort: Sort,
}
#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Size,
    Name,
}
#[derive(Serialize)]
pub struct Page {
    pub items: Vec<Node>,
    pub count: usize,
    pub allocated: u64,
    pub next: Option<usize>,
}
