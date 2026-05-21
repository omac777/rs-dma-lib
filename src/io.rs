use crate::RucdProject;
use serde_json;
use std::fs;
use std::path::Path;

const RUCD_EXTENSION: &str = "rucd";

pub fn save_project(project: &RucdProject, path: &Path) -> Result<(), String> {
    let mut full_path = path.to_path_buf();
    if full_path.extension().map_or(true, |ext| ext != RUCD_EXTENSION) {
        full_path.set_extension(RUCD_EXTENSION);
    }

    let json = serde_json::to_string_pretty(project)
        .map_err(|e| format!("Failed to serialize project: {}", e))?;

    fs::write(&full_path, json)
        .map_err(|e| format!("Failed to write file: {}", e))?;

    Ok(())
}

pub fn load_project(path: &Path) -> Result<RucdProject, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read file: {}", e))?;

    let project: RucdProject = serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse project: {}", e))?;

    Ok(project)
}
