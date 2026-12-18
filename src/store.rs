use crate::core::Tool;
use crate::filter::Filters;
use rusqlite::{Connection, params};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Store(Connection);

impl Store {
    pub fn open(home: Option<&Path>) -> Result<Self> {
        let dir = env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home.map(|p| p.join(".local/state")))
            .ok_or_else(|| io::Error::other("set HOME or XDG_STATE_HOME"))?
            .join("cli-picker");
        fs::create_dir_all(&dir)?;
        Self::init(Connection::open(dir.join("catalog.sqlite3"))?)
    }

    fn init(db: Connection) -> Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS rules (
            kind TEXT, label TEXT, name TEXT, PRIMARY KEY(kind,label,name));
            CREATE TABLE IF NOT EXISTS launches (path BLOB PRIMARY KEY, count INTEGER NOT NULL);",
        )?;
        Ok(Self(db))
    }

    pub fn filters(&self) -> Result<Filters> {
        let mut result = Filters::default();
        let mut stmt = self.0.prepare("SELECT kind,label,name FROM rules")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let kind: String = row.get(0)?;
            let names = match kind.as_str() {
                "hide" => &mut result.hidden,
                "only" => &mut result.only,
                "group" => result.groups.entry(row.get(1)?).or_default(),
                _ => return Err("unknown rule type".into()),
            };
            names.insert(row.get(2)?);
        }
        Ok(result)
    }

    pub fn edit(&mut self, action: &str, label: &str, names: &[String]) -> Result<()> {
        let (kind, remove) = match action {
            "hide" => ("hide", false),
            "unhide" => ("hide", true),
            "only" => ("only", false),
            "add" => ("group", false),
            "remove" => ("group", true),
            _ => return Err("unknown filter action".into()),
        };
        if kind == "group" && (label.trim().is_empty() || label.contains(char::is_control)) {
            return Err("invalid group name".into());
        }
        if (names.is_empty() && kind != "only")
            || names
                .iter()
                .any(|n| n.is_empty() || n.contains('/') || n.contains(char::is_control))
        {
            return Err("supply command names without paths".into());
        }
        let tx = self.0.transaction()?;
        if kind == "only" {
            tx.execute("DELETE FROM rules WHERE kind='only'", [])?;
        }
        let sql = if remove {
            "DELETE FROM rules WHERE kind=?1 AND label=?2 AND name=?3"
        } else {
            "INSERT OR IGNORE INTO rules VALUES (?1,?2,?3)"
        };
        for name in names {
            tx.execute(sql, params![kind, label, name])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn record(&self, tool: &Tool) -> Result<()> {
        self.0.execute(
            "INSERT INTO launches VALUES (?1,1)
            ON CONFLICT(path) DO UPDATE SET count=count+1",
            [tool.path.as_os_str().as_encoded_bytes()],
        )?;
        Ok(())
    }

    pub fn counts(&self) -> Result<BTreeMap<Vec<u8>, i64>> {
        let mut stmt = self.0.prepare("SELECT path,count FROM launches")?;
        Ok(stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_groups_respect_global_filters() -> Result<()> {
        let mut store = Store::init(Connection::open_in_memory()?)?;
        let git = ["git".to_owned()];
        for label in ["work", "daily"] {
            store.edit("add", label, &git)?;
        }
        store.edit("only", "", &git)?;
        let rules = store.filters()?;
        assert!(!rules.visible("rg", None));
        assert!(rules.visible("git", Some("work")) && rules.visible("git", Some("daily")));
        store.edit("hide", "", &git)?;
        assert!(!store.filters()?.visible("git", Some("work")));
        store.edit("unhide", "", &git)?;
        store.edit("remove", "work", &git)?;
        store.edit("only", "", &[])?;
        let rules = store.filters()?;
        assert!(rules.visible("rg", None) && rules.visible("git", Some("daily")));
        assert!(!rules.visible("git", Some("work")));
        Ok(())
    }
}
