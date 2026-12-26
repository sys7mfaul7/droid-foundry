use crate::error::{CpError, Result};
use crate::validate::require_id;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

const NETWORK_POLICIES: &[&str] = &[
    "segmented",
    "internet-recon",
    "management",
    "isolated-evidence",
    "none",
    "scoped-target-only",
    "lab-only",
];
const REASONING: &[&str] = &["low", "medium", "medium-high", "high"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RoleCatalog {
    pub schema_version: u32,
    #[serde(default)]
    pub model_tiers: Value,
    #[serde(default)]
    pub roles: Vec<Role>,
    #[serde(default)]
    pub custom_roles: Vec<Role>,
    #[serde(default)]
    pub control_plane: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Role {
    pub id: String,
    pub display_name: String,
    pub source: String,
    #[serde(default)]
    pub athena_module: Option<String>,
    pub droid_prefix: String,
    #[serde(default)]
    pub droid_instances: Vec<String>,
    #[serde(default)]
    pub alternate_prefix: Option<String>,
    #[serde(default)]
    pub scope: String,
    pub model_alias: String,
    #[serde(default)]
    pub everyday_local: Option<String>,
    #[serde(default)]
    pub dedicated_local: Option<String>,
    #[serde(default)]
    pub secondary_local: Option<String>,
    #[serde(default)]
    pub hosted_optional: Vec<String>,
    #[serde(default)]
    pub context_window: u32,
    #[serde(default)]
    pub reasoning_effort: String,
    #[serde(default)]
    pub network_policy: String,
    #[serde(default)]
    pub airgap: bool,
    #[serde(default)]
    pub payloads: Vec<String>,
    #[serde(default)]
    pub prompt_profile: String,
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

impl RoleCatalog {
    pub fn all_roles(&self) -> Vec<&Role> {
        self.roles.iter().chain(self.custom_roles.iter()).collect()
    }

    pub fn enabled_roles(&self) -> Vec<&Role> {
        self.all_roles()
            .into_iter()
            .filter(|r| r.enabled)
            .collect()
    }

    pub fn find(&self, id: &str) -> Option<&Role> {
        self.all_roles().into_iter().find(|r| r.id == id)
    }
}

pub fn load_catalog(path: &Path) -> Result<RoleCatalog> {
    let prefixes = crate::naming::prefixes_near_catalog(path)?;
    load_catalog_with_prefixes(path, &prefixes)
}

pub fn load_catalog_with_prefixes(path: &Path, prefixes: &[String]) -> Result<RoleCatalog> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        CpError::not_found(format!("cannot read role catalog {}: {e}", path.display()))
    })?;
    parse_catalog_with_prefixes(&text, prefixes)
}

pub fn parse_catalog(text: &str) -> Result<RoleCatalog> {
    let prefixes = crate::naming::prefixes_near_catalog(Path::new("config/roles.example.yaml"))
        .or_else(|_| {
            crate::naming::load_naming(
                &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/naming.example.yaml"),
            )
            .map(|n| n.role_prefixes)
        })?;
    parse_catalog_with_prefixes(text, &prefixes)
}

pub fn parse_catalog_with_prefixes(text: &str, prefixes: &[String]) -> Result<RoleCatalog> {
    let catalog: RoleCatalog = serde_yaml::from_str(text)?;
    validate_catalog(&catalog, prefixes)?;
    Ok(catalog)
}

pub fn validate_catalog(catalog: &RoleCatalog, prefixes: &[String]) -> Result<()> {
    if catalog.schema_version != 1 {
        return Err(CpError::validation(format!(
            "unsupported role schema_version {}",
            catalog.schema_version
        )));
    }
    let mut seen = std::collections::BTreeSet::new();
    for role in catalog.all_roles() {
        validate_role(role, prefixes)?;
        if !seen.insert(role.id.clone()) {
            return Err(CpError::validation(format!(
                "duplicate role id: {}",
                role.id
            )));
        }
    }
    for role in &catalog.roles {
        if role.source != "athena-nix" {
            return Err(CpError::validation(format!(
                "built-in role {} must have source athena-nix",
                role.id
            )));
        }
    }
    for role in &catalog.custom_roles {
        if role.source != "custom" {
            return Err(CpError::validation(format!(
                "custom role {} must have source custom",
                role.id
            )));
        }
        if role.athena_module.is_some() {
            return Err(CpError::validation(format!(
                "custom role {} must have athena_module null",
                role.id
            )));
        }
    }
    Ok(())
}

pub fn validate_role(role: &Role, prefixes: &[String]) -> Result<()> {
    require_id("role id", &role.id)?;
    if role.display_name.trim().is_empty() {
        return Err(CpError::validation("display_name is required"));
    }
    if role.source != "athena-nix" && role.source != "custom" {
        return Err(CpError::validation(
            "source must be athena-nix or custom",
        ));
    }
    if !prefixes.iter().any(|p| p == &role.droid_prefix) {
        return Err(CpError::validation(format!(
            "droid_prefix must be one of the prefixes in config/naming.yaml: {}",
            prefixes.join(", ")
        )));
    }
    if let Some(alt) = &role.alternate_prefix {
        if !prefixes.iter().any(|p| p == alt) {
            return Err(CpError::validation(format!(
                "alternate_prefix {alt} is not a prefix in the naming config"
            )));
        }
    }
    require_id("model_alias", &role.model_alias)?;
    if !role.reasoning_effort.is_empty() && !REASONING.contains(&role.reasoning_effort.as_str()) {
        return Err(CpError::validation(
            "reasoning_effort must be low, medium, medium-high, or high",
        ));
    }
    if !role.network_policy.is_empty() && !NETWORK_POLICIES.contains(&role.network_policy.as_str())
    {
        return Err(CpError::validation(format!(
            "network_policy must be one of: {}",
            NETWORK_POLICIES.join(", ")
        )));
    }
    Ok(())
}

pub fn save_catalog(path: &Path, catalog: &RoleCatalog) -> Result<()> {
    let prefixes = crate::naming::prefixes_near_catalog(path)?;
    save_catalog_with_prefixes(path, catalog, &prefixes)
}

pub fn save_catalog_with_prefixes(
    path: &Path,
    catalog: &RoleCatalog,
    prefixes: &[String],
) -> Result<()> {
    validate_catalog(catalog, prefixes)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let yaml = serde_yaml::to_string(catalog)?;
    let header = "# droid-foundry role catalog\n# Written by foundry-cp. Built-in roles stay under `roles`; custom roles under `custom_roles`.\n";
    std::fs::write(path, format!("{header}{yaml}"))?;
    Ok(())
}

pub fn upsert_custom_role(
    catalog: &mut RoleCatalog,
    mut role: Role,
    prefixes: &[String],
) -> Result<()> {
    require_id("role id", &role.id)?;
    if catalog.roles.iter().any(|r| r.id == role.id) {
        return Err(CpError::conflict_role(&role.id));
    }
    role.source = "custom".into();
    role.athena_module = None;
    if role.model_alias.is_empty() {
        role.model_alias = format!("runner-{}", role.id);
    }
    validate_role(&role, prefixes)?;
    if let Some(existing) = catalog.custom_roles.iter_mut().find(|r| r.id == role.id) {
        *existing = role;
    } else {
        catalog.custom_roles.push(role);
    }
    validate_catalog(catalog, prefixes)
}

pub fn delete_custom_role(catalog: &mut RoleCatalog, id: &str) -> Result<()> {
    require_id("role id", id)?;
    if catalog.roles.iter().any(|r| r.id == id) {
        return Err(CpError::validation(
            "built-in Athena OS roles cannot be deleted; disable them instead",
        ));
    }
    let before = catalog.custom_roles.len();
    catalog.custom_roles.retain(|r| r.id != id);
    if catalog.custom_roles.len() == before {
        return Err(CpError::not_found(format!("custom role not found: {id}")));
    }
    Ok(())
}

impl CpError {
    fn conflict_role(id: &str) -> Self {
        CpError::Conflict(format!(
            "role id {id} is a built-in Athena OS role and cannot be replaced as custom"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn example_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/roles.example.yaml")
    }

    fn example_prefixes() -> Vec<String> {
        crate::naming::load_naming(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../config/naming.example.yaml"),
        )
        .unwrap()
        .role_prefixes
    }

    #[test]
    fn loads_example_catalog() {
        let catalog = load_catalog(&example_path()).unwrap();
        assert_eq!(catalog.schema_version, 1);
        assert!(catalog.roles.iter().any(|r| r.id == "red"));
        assert!(catalog.roles.iter().any(|r| r.id == "web"));
        assert!(catalog.custom_roles.iter().any(|r| r.id == "cloud-audit"));
        assert_eq!(catalog.roles.len(), 12);
    }

    #[test]
    fn save_roundtrip_and_custom_crud() {
        let mut catalog = load_catalog(&example_path()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("roles.yaml");
        save_catalog_with_prefixes(&path, &catalog, &example_prefixes()).unwrap();
        let loaded = load_catalog_with_prefixes(&path, &example_prefixes()).unwrap();
        assert_eq!(loaded.roles.len(), catalog.roles.len());

        let role = Role {
            id: "lab-notes".into(),
            display_name: "Lab Notes Reviewer".into(),
            source: "custom".into(),
            athena_module: None,
            droid_prefix: "kx".into(),
            droid_instances: vec!["kx".into()],
            alternate_prefix: None,
            scope: "Review collected notes".into(),
            model_alias: "runner-lab-notes".into(),
            everyday_local: None,
            dedicated_local: None,
            secondary_local: None,
            hosted_optional: vec![],
            context_window: 32768,
            reasoning_effort: "medium".into(),
            network_policy: "management".into(),
            airgap: false,
            payloads: vec![],
            prompt_profile: "blue".into(),
            allowed_tools: vec![],
            enabled: true,
        };
        upsert_custom_role(&mut catalog, role, &example_prefixes()).unwrap();
        assert!(catalog.find("lab-notes").is_some());
        save_catalog_with_prefixes(&path, &catalog, &example_prefixes()).unwrap();
        delete_custom_role(&mut catalog, "lab-notes").unwrap();
        assert!(catalog.find("lab-notes").is_none());
        assert!(delete_custom_role(&mut catalog, "red").is_err());
    }

    #[test]
    fn rejects_invalid_prefix() {
        let mut catalog = load_catalog(&example_path()).unwrap();
        catalog.custom_roles[0].droid_prefix = "zz".into();
        assert!(validate_catalog(&catalog, &example_prefixes()).is_err());
    }
}
