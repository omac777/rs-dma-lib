use crate::RucdProject;
use serde_json;
use std::fs;
use std::path::Path;

const RUCD_EXTENSION: &str = "rucd";

pub fn save_project(project: &RucdProject, path: &Path) -> Result<(), String> {
    let mut full_path = path.to_path_buf();
    if full_path.extension().is_none_or(|ext| ext != RUCD_EXTENSION) {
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

/// Resolve a diagram name typed in the toolbar into a file path next to the
/// executable. Accepts both bare names ("testumldiag12") and names already
/// carrying the extension ("testumldiag12.rucd").
///
/// The executable directory is chosen over the current working directory so
/// saves are deterministic no matter where the app is launched from.
pub fn project_path_from_name(name: &str) -> Result<std::path::PathBuf, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Diagram name is empty".to_string());
    }

    let exe_dir = std::env::current_exe()
        .map_err(|e| format!("Failed to locate executable directory: {}", e))?
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "Executable has no parent directory".to_string())?;

    let mut path = exe_dir;
    path.push(trimmed);
    if path.extension().is_none_or(|ext| ext != RUCD_EXTENSION) {
        path.set_extension(RUCD_EXTENSION);
    }
    Ok(path)
}

/// Save the project as `<name>.rucd` next to the executable.
pub fn save_project_by_name(project: &RucdProject, name: &str) -> Result<std::path::PathBuf, String> {
    let path = project_path_from_name(name)?;
    save_project(project, &path)?;
    Ok(path)
}

/// Load the project stored as `<name>.rucd` next to the executable.
pub fn load_project_by_name(name: &str) -> Result<RucdProject, String> {
    let path = project_path_from_name(name)?;
    load_project(&path)
}
