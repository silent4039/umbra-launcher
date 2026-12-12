//! Real Windows tweaks for gaming sessions: power plans, Game Mode, process priority and
//! temporary file cleanup. Everything here runs on a background thread (see `tasks`).

use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

pub const HIGH_PERFORMANCE: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const ULTIMATE_TEMPLATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";

pub type Outcome<T> = Result<T, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerPlan {
    pub guid: String,
    pub name: String,
    pub active: bool,
}

/// Runs a program without flashing a console window and returns what it printed.
pub fn run(program: &str, args: &[&str]) -> Outcome<String> {
    if !cfg!(windows) {
        return Err("This works in Umbra on Windows.".into());
    }
    let mut command = Command::new(program);
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let output = command
        .output()
        .map_err(|error| format!("Could not run {program}. {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    if output.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let message = if stderr.trim().is_empty() {
            stdout
        } else {
            stderr.into_owned()
        };
        Err(message.trim().to_owned())
    }
}

pub fn powershell(script: &str) -> Outcome<String> {
    run(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ],
    )
}

/// Runs a program with administrator rights. Windows shows its permission prompt first.
pub fn run_elevated(program: &str, arguments: &str) -> Outcome<String> {
    let script = format!(
        "$p = Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -WindowStyle Hidden -Wait -PassThru; exit $p.ExitCode",
        quote(program),
        quote(arguments)
    );
    powershell(&script).map_err(|error| {
        if error.contains("canceled by the user") || error.contains("cancelled") {
            "Windows permission was not given.".to_owned()
        } else {
            error
        }
    })
}

/// Quotes text for PowerShell as a single-quoted literal.
pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

pub fn power_plans() -> Outcome<Vec<PowerPlan>> {
    Ok(parse_power_plans(&run("powercfg", &["/list"])?))
}

/// Reads `powercfg /list`. The labels are translated on non-English Windows, so this
/// only relies on the GUID, the name in brackets and the `*` marking the active plan.
fn parse_power_plans(output: &str) -> Vec<PowerPlan> {
    output
        .lines()
        .filter_map(|line| {
            let guid = line
                .split_whitespace()
                .find(|word| word.len() == 36 && word.matches('-').count() == 4)?;
            let name = line.split_once('(')?.1.rsplit_once(')')?.0.trim();
            Some(PowerPlan {
                guid: guid.to_lowercase(),
                name: name.to_owned(),
                active: line.trim_end().ends_with('*'),
            })
        })
        .collect()
}

pub fn set_power_plan(guid: &str) -> Outcome<()> {
    run("powercfg", &["/setactive", guid]).map(|_| ())
}

/// Adds Windows' hidden Ultimate Performance plan and switches to it.
pub fn unlock_ultimate() -> Outcome<String> {
    let output = run("powercfg", &["-duplicatescheme", ULTIMATE_TEMPLATE])?;
    let plan = parse_power_plans(&output)
        .into_iter()
        .next()
        .ok_or("Windows did not add the Ultimate Performance plan.")?;
    set_power_plan(&plan.guid)?;
    Ok(plan.name)
}

const GAME_BAR: &str = r"HKCU\Software\Microsoft\GameBar";

pub fn game_mode() -> Outcome<bool> {
    match run("reg", &["query", GAME_BAR, "/v", "AutoGameModeEnabled"]) {
        Ok(output) => Ok(!output.contains("0x0")),
        // Missing means Windows' default, which is on.
        Err(_) if cfg!(windows) => Ok(true),
        Err(error) => Err(error),
    }
}

pub fn set_game_mode(on: bool) -> Outcome<()> {
    let value = if on { "1" } else { "0" };
    run(
        "reg",
        &[
            "add",
            GAME_BAR,
            "/v",
            "AutoGameModeEnabled",
            "/t",
            "REG_DWORD",
            "/d",
            value,
            "/f",
        ],
    )
    .map(|_| ())
}

/// Gives a running game more CPU time than background apps.
pub fn raise_priority(pid: u32) -> Outcome<()> {
    powershell(&format!(
        "$p = Get-Process -Id {pid} -ErrorAction Stop; $p.PriorityClass = 'High'"
    ))
    .map(|_| ())
}

/// Deletes temporary files older than a day. Files that are in use are skipped.
pub fn clean_temp() -> Outcome<u64> {
    if !cfg!(windows) {
        return Err("This works in Umbra on Windows.".into());
    }
    let cutoff = SystemTime::now() - Duration::from_secs(24 * 60 * 60);
    Ok(clean_directory(&std::env::temp_dir(), cutoff))
}

fn clean_directory(directory: &Path, cutoff: SystemTime) -> u64 {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return 0;
    };
    let mut freed = 0;
    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let old = metadata.modified().is_ok_and(|time| time < cutoff);
        let path = entry.path();
        if metadata.is_dir() {
            freed += clean_directory(&path, cutoff);
            if old {
                let _ = std::fs::remove_dir(&path);
            }
        } else if old && std::fs::remove_file(&path).is_ok() {
            freed += metadata.len();
        }
    }
    freed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_power_plans_in_any_language() {
        let output = "Existing Power Schemes (* Active)\n-----------------------------------\n\
            Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced) *\n\
            GUID du mode de gestion de l’alimentation : 8C5E7FDA-E8BF-4A96-9A85-A6E23A8C635C  (Performances élevées)\n";
        let plans = parse_power_plans(output);
        assert_eq!(plans.len(), 2);
        assert_eq!(plans[0].name, "Balanced");
        assert!(plans[0].active);
        assert_eq!(plans[1].guid, HIGH_PERFORMANCE);
        assert_eq!(plans[1].name, "Performances élevées");
        assert!(!plans[1].active);
    }

    #[test]
    fn quotes_for_powershell() {
        assert_eq!(
            quote(r"C:\Games\Bob's VPN.conf"),
            r"'C:\Games\Bob''s VPN.conf'"
        );
    }

    #[test]
    fn cleans_only_old_files() -> std::io::Result<()> {
        let directory = tempfile::tempdir()?;
        std::fs::write(directory.path().join("old.tmp"), b"12345")?;
        std::fs::create_dir(directory.path().join("nested"))?;
        std::fs::write(directory.path().join("nested").join("new.tmp"), b"1")?;
        let future = SystemTime::now() + Duration::from_secs(60);
        let past = SystemTime::now() - Duration::from_secs(60);
        assert_eq!(clean_directory(directory.path(), past), 0);
        assert_eq!(clean_directory(directory.path(), future), 6);
        assert!(!directory.path().join("nested").exists());
        Ok(())
    }
}
