use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub struct Filters {
    pub hidden: BTreeSet<String>,
    pub only: BTreeSet<String>,
    pub groups: BTreeMap<String, BTreeSet<String>>,
}

impl Filters {
    pub fn resolve_group(&self, label: &str) -> Result<String, String> {
        if self.groups.contains_key(label) {
            return Ok(label.to_owned());
        }
        let folded = label.to_lowercase();
        let mut matches = self
            .groups
            .keys()
            .filter(|key| key.to_lowercase() == folded);
        let first = matches
            .next()
            .ok_or_else(|| format!("unknown group {label:?}, see cli-picker rules"))?;
        if matches.next().is_some() {
            return Err(format!(
                "ambiguous group {label:?}, use the exact spelling from cli-picker rules"
            ));
        }
        Ok(first.clone())
    }

    pub fn visible(&self, name: &str, group: Option<&str>) -> bool {
        !self.hidden.contains(name)
            && (self.only.is_empty() || self.only.contains(name))
            && group.is_none_or(|key| {
                self.groups
                    .get(key)
                    .is_some_and(|members| members.contains(name))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_preserve_spelling_and_prefer_exact_matches() {
        let mut filters = Filters::default();
        filters.groups.entry("AI".into()).or_default();
        for input in ["ai", "AI", "aI", "Ai"] {
            assert_eq!(filters.resolve_group(input).unwrap(), "AI");
        }
        filters.groups.entry("ai".into()).or_default();
        assert_eq!(filters.resolve_group("ai").unwrap(), "ai");
        assert!(filters.resolve_group("Ai").is_err());
        assert!(filters.resolve_group("missing").is_err());
    }
}
