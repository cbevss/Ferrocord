//! Registered games: programs you've added, shown as "Playing ..." while they run.

use crate::settings::Game;
use std::collections::HashSet;

/// The file names of every running program, lower case.
#[cfg(windows)]
pub fn running() -> HashSet<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let mut out = HashSet::new();
    // SAFETY: the snapshot handle is checked and closed; `entry` is zeroed with its size set as the API requires.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            out.insert(String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase());
            more = Process32NextW(snap, &mut entry) != 0;
        }
        CloseHandle(snap);
    }
    out
}

#[cfg(not(windows))]
pub fn running() -> HashSet<String> {
    HashSet::new()
}

/// The first registered game that is running.
pub fn detect<'a>(games: &'a [Game], running: &HashSet<String>) -> Option<&'a Game> {
    games.iter().find(|g| running.contains(&g.exe.to_lowercase()))
}

/// A game entry for a program file: "C:\Games\Hollow Knight\hollow_knight.exe" is "Hollow Knight".
pub fn from_path(path: &std::path::Path) -> Option<Game> {
    let exe = path.file_name()?.to_str()?.to_owned();
    let stem = path.file_stem()?.to_str()?;
    let name: Vec<String> = stem
        .split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect();
    Some(Game { name: name.join(" "), exe })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_are_named_from_their_file() {
        let g = from_path(std::path::Path::new("hollow_knight.exe")).unwrap();
        assert_eq!((g.name.as_str(), g.exe.as_str()), ("Hollow Knight", "hollow_knight.exe"));
    }

    #[test]
    fn a_running_game_is_found_whatever_its_case() {
        let games = vec![Game { name: "A".into(), exe: "A.exe".into() }, Game { name: "B".into(), exe: "b.EXE".into() }];
        let running: HashSet<String> = ["explorer.exe", "b.exe"].iter().map(|s| s.to_string()).collect();
        assert_eq!(detect(&games, &running).map(|g| g.name.as_str()), Some("B"));
        assert!(detect(&games, &HashSet::new()).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn this_program_is_in_the_list_of_running_ones() {
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_str().unwrap().to_lowercase();
        assert!(running().contains(&me));
    }
}
