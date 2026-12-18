mod sources;

use crate::core::{Scanner, Tool};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub struct Directories {
    dirs: Vec<PathBuf>,
    own_path: PathBuf,
}

impl Directories {
    pub fn local(home: Option<&Path>) -> io::Result<Self> {
        let cwd = env::current_dir()?;
        let dirs = sources::directories(home)?;
        Ok(Self {
            dirs: dirs.into_iter().map(|dir| cwd.join(dir)).collect(),
            own_path: env::current_exe()?,
        })
    }
}

impl Scanner for Directories {
    fn scan(&self) -> io::Result<Vec<Tool>> {
        let mut tools = Vec::new();
        let mut seen = HashSet::new();

        for dir in &self.dirs {
            let Ok(dir) = dir.canonicalize() else {
                continue;
            };
            if !seen.insert(dir.clone()) {
                continue;
            }
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path == self.own_path {
                    continue;
                }
                let Ok(metadata) = fs::metadata(&path) else {
                    continue;
                };
                if metadata.is_file() && metadata.permissions().mode() & 0o111 != 0 {
                    tools.push(Tool {
                        name: entry.file_name().to_string_lossy().into_owned(),
                        path,
                    });
                }
            }
        }

        Ok(tools)
    }
}
