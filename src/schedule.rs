use std::path::Path;
use std::process::Command;

const TASK_NAME: &str = "TempSweep Auto Clean";

pub fn is_registered() -> bool {
    Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn register(exe: &Path, minutes: u64) -> Result<(), String> {
    let tr = format!("\"{}\" --silent", exe.display());
    let mo = minutes.clamp(1, 1439).to_string();
    let out = Command::new("schtasks")
        .args([
            "/Create", "/TN", TASK_NAME, "/TR", &tr, "/SC", "MINUTE", "/MO", &mo, "/F",
        ])
        .output()
        .map_err(|e| format!("schtasks failed: {e}"))?;

    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn unregister() -> Result<(), String> {
    let out = Command::new("schtasks")
        .args(["/Delete", "/TN", TASK_NAME, "/F"])
        .output()
        .map_err(|e| format!("schtasks failed: {e}"))?;

    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
