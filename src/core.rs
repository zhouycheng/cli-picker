use std::collections::HashSet;
use std::ffi::OsString;
use std::io;

use std::path::PathBuf;
use std::process::Command;

pub struct Tool {
    pub name: String,
    pub path: PathBuf,
}

pub trait Scanner {
    fn scan(&self) -> io::Result<Vec<Tool>>;
}

pub fn catalog(sources: &[&dyn Scanner]) -> io::Result<Vec<Tool>> {
    let mut tools = Vec::new();
    let mut seen = HashSet::new();
    for source in sources {
        for tool in source.scan()? {
            if seen.insert(tool.path.clone()) {
                tools.push(tool);
            }
        }
    }
    // Stable sorting keeps search-path priority for commands with the same name.
    tools.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(tools)
}

impl Tool {
    pub fn launch(&self, args: &[OsString]) -> io::Result<std::process::Child> {
        Command::new(&self.path).args(args).spawn()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(&'static [&'static str]);

    impl Scanner for Fixture {
        fn scan(&self) -> io::Result<Vec<Tool>> {
            Ok(self
                .0
                .iter()
                .map(|path| {
                    let path = PathBuf::from(path);
                    Tool {
                        name: path.file_name().unwrap().to_string_lossy().into_owned(),
                        path,
                    }
                })
                .collect())
        }
    }

    #[test]
    fn merge_preserves_source_priority_for_distinct_paths() {
        let tools = catalog(&[
            &Fixture(&["/z/git", "/z/bat"]),
            &Fixture(&["/a/git", "/z/git"]),
        ])
        .unwrap();
        let paths: Vec<_> = tools
            .iter()
            .map(|tool| tool.path.to_str().unwrap())
            .collect();
        assert_eq!(paths, ["/z/bat", "/z/git", "/a/git"]);
    }
}
