mod core;
mod filter;
mod presentation;
mod scanner;
mod store;

use presentation::Action;
use std::env;
use std::io;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::ExitCode;
use store::{Result, Store};

fn run() -> Result<ExitCode> {
    let Some(action) = presentation::parse(env::args_os().skip(1))? else {
        return Ok(ExitCode::SUCCESS);
    };
    let home = env::var_os("HOME").map(PathBuf::from);
    let mut store = Store::open(home.as_deref())?;
    match action {
        Action::Edit(op, label, names) => store.edit(&op, &label, &names)?,
        Action::Rules => presentation::print_rules(&store.filters()?)?,
        Action::List {
            keyword,
            group,
            stats,
        } => {
            let filters = store.filters()?;
            if group
                .as_ref()
                .is_some_and(|key| !filters.groups.contains_key(key))
            {
                return Err("unknown group, see cli-picker rules".into());
            }
            let tools = core::catalog(&[&scanner::Directories::local(home.as_deref())?])?;
            let counts = stats.then(|| store.counts()).transpose()?;
            let rows = presentation::rows(
                &tools,
                home.as_deref(),
                &filters,
                group.as_deref(),
                counts.as_ref(),
            );
            presentation::list(&rows, &keyword)?;
        }
        Action::Pick { group, args } => {
            let tools = core::catalog(&[&scanner::Directories::local(home.as_deref())?])?;
            if let Some(tool) = presentation::choose(&tools, home.as_deref(), &mut store, group)? {
                let _indicator = presentation::LaunchIndicator::start(&tool.name);
                let mut child = tool
                    .launch(&args)
                    .map_err(|error| format!("could not run {}: {error}", tool.name))?;
                if let Err(error) = store.record(tool) {
                    eprintln!("cli-picker: failed to record launch: {error}");
                }
                let status = child.wait()?;
                let code = status
                    .code()
                    .unwrap_or_else(|| 128 + status.signal().unwrap_or(1));
                return Ok(ExitCode::from(code as u8));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error)
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cli-picker: {error}");
            ExitCode::FAILURE
        }
    }
}
