use crate::RucdProject;
use serde_json;
use std::fs;
use std::path::Path;

const RUCD_EXTENSION: &str = "rucd";

/// Write the project as JSON, refreshing the embedded RTM first.
///
/// `derived_trace` is derived from the messages, so recomputing it here is the
/// one place that can guarantee the matrix in the file describes the diagram in
/// the file. Any other arrangement — writing it from the UI, or caching it on
/// edit — leaves open the case where a save path forgot to refresh it and the
/// audit record silently describes an older diagram.
///
/// The write is atomic: the bytes go to a sibling `*.rucd.tmp` which is then
/// renamed over the target. A plain `fs::write` truncates the existing file
/// before filling it, so a crash or an out-of-memory kill part way through
/// leaves a half-written file that no longer loads. Since `.rucd` files are the
/// deliverable and are meant to be committed and diffed, losing one to a
/// truncated save is the worst available failure. Renaming within one directory
/// stays on one filesystem, which is what makes the swap atomic.
pub fn save_project(project: &RucdProject, path: &Path) -> Result<std::path::PathBuf, String> {
    let mut full_path = path.to_path_buf();
    if full_path
        .extension()
        .is_none_or(|ext| ext != RUCD_EXTENSION)
    {
        full_path.set_extension(RUCD_EXTENSION);
    }

    let mut out = project.clone();
    out.derived_trace = out.trace_report();

    let json = serde_json::to_string_pretty(&out)
        .map_err(|e| format!("Failed to serialize project: {}", e))?;

    // Sibling temp file, so the rename cannot cross a filesystem boundary.
    let file_name = full_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("Cannot derive file name from: {}", full_path.display()))?;
    let tmp_path = full_path.with_file_name(format!("{file_name}.tmp"));

    fs::write(&tmp_path, &json)
        .map_err(|e| format!("Failed to write {}: {}", tmp_path.display(), e))?;

    fs::rename(&tmp_path, &full_path).map_err(|e| {
        // Leave the temp file for recovery rather than deleting it blind.
        format!(
            "Failed to replace {} with {}: {} (partial data kept in {})",
            full_path.display(),
            tmp_path.display(),
            e,
            tmp_path.display()
        )
    })?;

    Ok(full_path)
}

pub fn load_project(path: &Path) -> Result<RucdProject, String> {
    let content = fs::read_to_string(path).map_err(|e| format!("Failed to read file: {}", e))?;

    let mut project: RucdProject =
        serde_json::from_str(&content).map_err(|e| format!("Failed to parse project: {}", e))?;

    // The stored snapshot is ignored on read (see `RucdProject::derived_trace`), so
    // rebuild it from the messages, which are the authority. Callers therefore see a
    // report that matches the diagram they just loaded even though the file's copy
    // was never trusted.
    project.derived_trace = project.trace_report();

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

/// Save the project as `<name>.rucd` next to the executable, returning the path
/// actually written (the name may have had its extension coerced).
pub fn save_project_by_name(
    project: &RucdProject,
    name: &str,
) -> Result<std::path::PathBuf, String> {
    let path = project_path_from_name(name)?;
    save_project(project, &path)
}

/// Load the project stored as `<name>.rucd` next to the executable.
pub fn load_project_by_name(name: &str) -> Result<RucdProject, String> {
    let path = project_path_from_name(name)?;
    load_project(&path)
}
