use crate::error::{CpError, Result};
use crate::validate::require_id;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
struct NamingFile {
    #[serde(default)]
    theme: String,
    #[serde(default)]
    golden: Option<NamingEntry>,
    #[serde(default)]
    roles: std::collections::BTreeMap<String, NamingEntry>,
}

#[derive(Debug, Clone, Deserialize)]
struct NamingEntry {
    #[serde(default)]
    prefix: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamingConfig {
    pub theme: String,
    pub prefixes: Vec<String>,
    pub role_prefixes: Vec<String>,
    pub path: PathBuf,
}

pub fn resolve_naming_path(repo_root: &Path) -> PathBuf {
    if let Ok(explicit) = std::env::var("FOUNDRY_NAMING") {
        if !explicit.is_empty() {
            return PathBuf::from(explicit);
        }
    }
    let primary = repo_root.join("config/naming.yaml");
    if primary.is_file() {
        primary
    } else {
        repo_root.join("config/naming.example.yaml")
    }
}

pub fn load_naming(path: &Path) -> Result<NamingConfig> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        CpError::not_found(format!("cannot read naming config {}: {e}", path.display()))
    })?;
    parse_naming(&text, path)
}

pub fn parse_naming(text: &str, path: &Path) -> Result<NamingConfig> {
    let file: NamingFile = serde_yaml::from_str(text)?;
    let mut prefixes = BTreeSet::new();
    let mut role_prefixes = BTreeSet::new();
    if let Some(golden) = &file.golden {
        if !golden.prefix.is_empty() {
            require_id("golden prefix", &golden.prefix)?;
            prefixes.insert(golden.prefix.clone());
        }
    }
    for (key, entry) in &file.roles {
        require_id("naming role key", key)?;
        prefixes.insert(key.clone());
        role_prefixes.insert(key.clone());
        if !entry.prefix.is_empty() {
            require_id("naming prefix", &entry.prefix)?;
            prefixes.insert(entry.prefix.clone());
            role_prefixes.insert(entry.prefix.clone());
        }
    }
    if role_prefixes.is_empty() {
        return Err(CpError::validation(
            "naming config must define at least one runner prefix",
        ));
    }
    Ok(NamingConfig {
        theme: if file.theme.is_empty() {
            "droid".into()
        } else {
            file.theme
        },
        prefixes: prefixes.into_iter().collect(),
        role_prefixes: role_prefixes.into_iter().collect(),
        path: path.to_path_buf(),
    })
}

pub fn prefixes_near_catalog(catalog_path: &Path) -> Result<Vec<String>> {
    let dir = catalog_path.parent().unwrap_or_else(|| Path::new("."));
    let primary = dir.join("naming.yaml");
    let fallback = dir.join("naming.example.yaml");
    let path = if primary.is_file() {
        primary
    } else {
        fallback
    };
    Ok(load_naming(&path)?.role_prefixes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_example_prefixes() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/naming.example.yaml");
        let naming = load_naming(&path).unwrap();
        assert_eq!(naming.theme, "droid");
        for prefix in ["hk", "ig", "ig-11", "id", "fx", "r5", "kx", "tk"] {
            assert!(
                naming.prefixes.iter().any(|p| p == prefix),
                "missing prefix {prefix}"
            );
            assert!(naming.role_prefixes.iter().any(|p| p == prefix));
        }
        assert!(!naming.role_prefixes.iter().any(|p| p == "ct"));
    }

    #[test]
    fn accepts_renamed_theme_prefixes() {
        let yaml = r#"
theme: custom
golden: { prefix: base }
roles:
  rd: { prefix: rd }
  wb: { prefix: wb }
"#;
        let naming = parse_naming(yaml, Path::new("naming.yaml")).unwrap();
        assert!(naming.prefixes.iter().any(|p| p == "rd"));
        assert!(naming.prefixes.iter().any(|p| p == "wb"));
        assert!(!naming.prefixes.iter().any(|p| p == "hk"));
    }
}
