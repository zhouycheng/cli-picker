use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const DEFAULTS: &str = "path\nuser\ncargo\nhomebrew";

pub fn directories(home: Option<&Path>) -> io::Result<Vec<PathBuf>> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.map(|dir| dir.join(".config")))
        .map(|dir| dir.join("cli-picker/sources"));
    if let Some(file) = config {
        match fs::read_to_string(file) {
            Ok(text) => return parse(&text, home),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("cli-picker/sources: {error}"),
                ));
            }
        }
    }
    parse(DEFAULTS, home)
}

fn parse(text: &str, home: Option<&Path>) -> io::Result<Vec<PathBuf>> {
    let mut dirs = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let source = line.trim();
        let relative = match source {
            "" => continue,
            value if value.starts_with('#') => continue,
            "path" => {
                if let Some(path) = env::var_os("PATH") {
                    dirs.extend(env::split_paths(&path));
                }
                continue;
            }
            "homebrew" => {
                dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
                continue;
            }
            "user" => {
                if let Some(home) = home {
                    dirs.extend([home.join("bin"), home.join(".local/bin")]);
                }
                continue;
            }
            "cargo" => ".cargo/bin",
            "go" => "go/bin",
            "pnpm" => "Library/pnpm",
            value if value.starts_with("~/") => &value[2..],
            value if Path::new(value).is_absolute() => {
                dirs.push(PathBuf::from(value));
                continue;
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "cli-picker/sources line {}: expected a source name, /path or ~/path",
                        index + 1
                    ),
                ));
            }
        };
        if let Some(home) = home {
            dirs.push(home.join(relative));
        }
    }
    if dirs.is_empty() {
        return Err(io::Error::other(
            "cli-picker/sources: no scan directories configured",
        ));
    }
    Ok(dirs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_sources_replace_defaults_in_order() {
        let dirs = parse(
            "# tools\n~/my tools\n/opt/bin\ncargo",
            Some(Path::new("/example")),
        )
        .unwrap();
        assert_eq!(
            dirs,
            ["/example/my tools", "/opt/bin", "/example/.cargo/bin"].map(PathBuf::from)
        );
        assert!(
            parse("user\nunknown", None)
                .unwrap_err()
                .to_string()
                .contains("line 2")
        );
    }
}
