use crate::core::Tool;
use crate::filter::Filters;
use crate::store::{Result, Store};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const USAGE: &str =
    "Usage: cli-picker [GROUP] [-- arguments...]
       cli-picker --group NAME [-- arguments...]\n       cli-picker list [keyword] [--group NAME]
       cli-picker stats [--group NAME]
       cli-picker hide|unhide COMMAND...
       cli-picker only [COMMAND...]  (replace allowlist, no names clears it)
       cli-picker group add|remove NAME COMMAND...
       cli-picker rules

Ctrl-G: switch group   Ctrl-X: hide   Ctrl-A: add to group (choose New to create one)   Ctrl-D: remove from current group
Group add creates a group. Removing the last member drops the group.
Filters match exact command names. Hidden commands always take priority.
Counts track launches per path via cli-picker.

Sources: ~/.config/cli-picker/sources (or $XDG_CONFIG_HOME/cli-picker/sources)
One per line, in priority order. A file replaces the defaults. Use # for comments.
Defaults: path, user (~/bin and ~/.local/bin), cargo (~/.cargo/bin), homebrew
Optional: go (~/go/bin), pnpm (~/Library/pnpm), /absolute/path, ~/path
Directories already in PATH are included whenever path is enabled.";

// OSC 9;4 leaves the cursor and the child's terminal streams alone.
const PROGRESS_START: &str = "\x1b]9;4;3\x1b\\";
const PROGRESS_END: &str = "\x1b]9;4;0\x1b\\";

pub struct LaunchIndicator(Option<thread::JoinHandle<()>>);

impl LaunchIndicator {
    pub fn start(name: &str) -> Self {
        if !io::stderr().is_terminal() {
            return Self(None);
        }
        let name = name.replace(char::is_control, "�");
        let _ = writeln!(io::stderr(), "正在启动 {name}…");
        if std::env::var_os("TERM").is_none_or(|term| term == "dumb") {
            return Self(None);
        }
        let _ = write!(io::stderr(), "{PROGRESS_START}");
        // Interactive programs can stay alive long after their startup finishes.
        match thread::Builder::new().spawn(|| {
            thread::park_timeout(Duration::from_secs(2));
            let _ = write!(io::stderr(), "{PROGRESS_END}");
        }) {
            Ok(timer) => Self(Some(timer)),
            Err(_) => {
                let _ = write!(io::stderr(), "{PROGRESS_END}");
                Self(None)
            }
        }
    }
}

impl Drop for LaunchIndicator {
    fn drop(&mut self) {
        if let Some(timer) = self.0.take() {
            timer.thread().unpark();
            let _ = timer.join();
        }
    }
}

pub enum Action {
    List {
        keyword: String,
        group: Option<String>,
        stats: bool,
    },
    Pick {
        group: Option<String>,
        args: Vec<OsString>,
    },
    Rules,
    Edit(String, String, Vec<String>),
}

pub fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Option<Action>> {
    let Some(first) = args.next() else {
        return Ok(Some(Action::Pick {
            group: None,
            args: vec![],
        }));
    };
    if first == "--" {
        return Ok(Some(Action::Pick {
            group: None,
            args: args.collect(),
        }));
    }
    let action = first.into_string().map_err(|_| USAGE)?;
    let group = match action.as_str() {
        "--group" => Some(args.next().ok_or(USAGE)?.into_string().map_err(|_| USAGE)?),
        "-h" | "--help" | "list" | "stats" | "rules" | "hide" | "unhide" | "only" | "group" => None,
        name if name.starts_with('-') => return Err(USAGE.into()),
        _ => Some(action.clone()),
    };
    if group.is_some() {
        if args.next().is_some_and(|separator| separator != "--") {
            return Err(USAGE.into());
        }
        return Ok(Some(Action::Pick {
            group,
            args: args.collect(),
        }));
    }
    let values = args
        .map(|arg| arg.into_string().map_err(|_| USAGE))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let parsed = match (action.as_str(), values.as_slice()) {
        ("-h" | "--help", _) => {
            writeln!(io::stdout().lock(), "{USAGE}")?;
            return Ok(None);
        }
        ("list" | "stats", args) => {
            let (args, group) = match args {
                [rest @ .., flag, name] if flag == "--group" => (rest, Some(name.clone())),
                _ => (args, None),
            };
            let keyword = match args {
                [] => String::new(),
                [word] if action == "list" && word != "--group" => word.to_lowercase(),
                _ => return Err(USAGE.into()),
            };
            Action::List {
                keyword,
                group,
                stats: action == "stats",
            }
        }
        ("rules", []) => Action::Rules,
        ("hide" | "unhide" | "only", _) => Action::Edit(action, String::new(), values),
        ("group", [op, label, names @ ..]) if matches!(op.as_str(), "add" | "remove") => {
            Action::Edit(op.clone(), label.clone(), names.to_vec())
        }
        _ => return Err(USAGE.into()),
    };
    Ok(Some(parsed))
}

pub fn print_rules(filters: &Filters) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for (label, names) in [("hide", &filters.hidden), ("only", &filters.only)] {
        writeln!(
            out,
            "{label}\t{}",
            names.iter().cloned().collect::<Vec<_>>().join(", ")
        )?;
    }
    for (group, names) in &filters.groups {
        writeln!(
            out,
            "group\t{group}\t{}",
            names.iter().cloned().collect::<Vec<_>>().join(", ")
        )?;
    }
    Ok(())
}

pub struct ToolRow<'a> {
    pub tool: &'a Tool,
    pub label: String,
    count: i64,
}

pub fn rows<'a>(
    tools: &'a [Tool],
    home: Option<&Path>,
    filters: &Filters,
    group: Option<&str>,
    counts: Option<&BTreeMap<Vec<u8>, i64>>,
) -> Vec<ToolRow<'a>> {
    let mut rows: Vec<_> = tools
        .iter()
        .filter(|tool| filters.visible(&tool.name, group))
        .map(|tool| {
            let count = counts
                .and_then(|map| map.get(tool.path.as_os_str().as_encoded_bytes()))
                .copied()
                .unwrap_or(0);
            let mut label = row(tool, home);
            if counts.is_some() {
                label = format!("{count}\t{label}");
            }
            ToolRow { tool, label, count }
        })
        .collect();
    if counts.is_some() {
        rows.sort_by_key(|item| std::cmp::Reverse(item.count));
    }
    rows
}

pub fn list(rows: &[ToolRow], keyword: &str) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    for row in rows {
        if row.label.to_lowercase().contains(keyword) {
            writeln!(stdout, "{}", row.label)?;
        }
    }
    Ok(())
}

fn row(tool: &Tool, home: Option<&Path>) -> String {
    let path = home
        .and_then(|home| tool.path.strip_prefix(home).ok())
        .map(|path| Path::new("~").join(path))
        .unwrap_or_else(|| tool.path.clone());
    let readable = |text: &str| text.replace(char::is_control, "�");
    format!(
        "{}\t{}",
        readable(&tool.name),
        readable(&path.to_string_lossy())
    )
}

struct Selection {
    key: String,
    index: Option<usize>,
}

fn select<'a>(
    labels: impl Iterator<Item = &'a str>,
    prompt: &str,
    header: &str,
    keys: &str,
) -> io::Result<Option<Selection>> {
    if !io::stdin().is_terminal() {
        return Err(io::Error::other("a terminal is required to select a tool"));
    }
    let mut finder = Command::new("fzf")
        .args([
            "--layout=reverse",
            "--no-multi",
            &format!("--prompt={prompt} > "),
            &format!("--header={header}"),
            &format!("--expect={keys}"),
            "--delimiter=\t",
            "--with-nth=2..",
        ])
        .env_remove("FZF_DEFAULT_OPTS")
        .env_remove("FZF_DEFAULT_OPTS_FILE")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| io::Error::new(error.kind(), format!("could not start fzf: {error}")))?;

    let written = (|| {
        let mut input = finder.stdin.take().expect("fzf stdin is piped");
        for (index, row) in labels.enumerate() {
            writeln!(input, "{index}\t{row}")?;
        }
        Ok::<_, io::Error>(())
    })();
    let output = finder.wait_with_output()?;
    match output.status.code() {
        Some(1 | 130) => return Ok(None),
        Some(0) => {
            if let Err(error) = written
                && error.kind() != io::ErrorKind::BrokenPipe
            {
                return Err(error);
            }
        }
        _ => {
            return Err(io::Error::other(format!(
                "fzf exited with {}",
                output.status
            )));
        }
    }
    let text = std::str::from_utf8(&output.stdout).map_err(io::Error::other)?;
    let mut lines = text.lines();
    let key = lines
        .next()
        .ok_or_else(|| io::Error::other("missing selection"))?;
    let index = lines
        .next()
        .and_then(|line| line.split_once('\t'))
        .and_then(|(index, _)| index.parse().ok());
    Ok(Some(Selection {
        key: key.to_owned(),
        index,
    }))
}

fn group_menu(filters: &Filters, all: bool) -> Result<Option<String>> {
    let mut labels: Vec<_> = filters.groups.keys().cloned().collect();
    labels.insert(
        0,
        if all {
            "全部可见命令"
        } else {
            "＋ 新建分组"
        }
        .to_owned(),
    );
    let Some(Selection {
        index: Some(index), ..
    }) = select(
        labels.iter().map(String::as_str),
        "分组",
        "Enter 选择  Esc 返回",
        "enter",
    )?
    else {
        return Ok(None);
    };
    if index == 0 {
        if all {
            return Ok(Some(String::new()));
        }
        eprint!("分组名称（留空取消）> ");
        io::stderr().flush()?;
        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let name = input.trim();
        return Ok((!name.is_empty()).then(|| name.to_owned()));
    }
    Ok(labels.get(index).cloned())
}

pub fn choose<'a>(
    tools: &'a [Tool],
    home: Option<&Path>,
    store: &mut Store,
    mut group: Option<String>,
) -> Result<Option<&'a Tool>> {
    let counts = store.counts()?;
    if let Some(label) = &mut group {
        *label = store.filters()?.resolve_group(label)?;
    }
    loop {
        let filters = store.filters()?;
        if group
            .as_ref()
            .is_some_and(|label| !filters.groups.contains_key(label))
        {
            group = None;
        }
        let items = rows(tools, home, &filters, group.as_deref(), Some(&counts));
        let prompt = group.as_deref().unwrap_or("CLI");
        let header =
            "次数  命令  路径   Enter 启动   ^G 分组   ^A 加入组   ^D 移出组   ^X 屏蔽   Esc 退出";
        let Some(Selection { key, index, .. }) = select(
            items.iter().map(|item| item.label.as_str()),
            prompt,
            header,
            "ctrl-g,ctrl-a,ctrl-d,ctrl-x",
        )?
        else {
            return Ok(None);
        };
        if key == "ctrl-g" {
            if let Some(label) = group_menu(&filters, true)? {
                group = (!label.is_empty()).then_some(label);
            }
            continue;
        }
        let Some(index) = index else { continue };
        let tool = items.get(index).ok_or("invalid tool selection")?.tool;
        let name = std::slice::from_ref(&tool.name);
        match key.as_str() {
            "" | "enter" => return Ok(Some(tool)),
            "ctrl-x" => store.edit("hide", "", name)?,
            "ctrl-a" => {
                if let Some(label) = group_menu(&filters, false)? {
                    store.edit("add", &label, name)?;
                }
            }
            "ctrl-d" => {
                if let Some(label) = &group {
                    store.edit("remove", label, name)?;
                }
            }
            _ => return Err("invalid selection key".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_group_with_forwarded_args() {
        let input = ["开发 工具", "--", "--version"]
            .into_iter()
            .map(OsString::from);
        let Some(Action::Pick { group, args }) = parse(input).unwrap() else {
            panic!()
        };
        assert_eq!(group.as_deref(), Some("开发 工具"));
        assert_eq!(args, ["--version"]);
    }

    #[test]
    fn catalog_rows_stay_on_one_line_and_hide_the_home_prefix() {
        let tool = Tool {
            name: "a\tb\nc".into(),
            path: "/example/user/bin/a\tb\nc".into(),
        };
        assert_eq!(
            row(&tool, Some(Path::new("/example/user"))),
            "a�b�c\t~/bin/a�b�c"
        );
    }
}
