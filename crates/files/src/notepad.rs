//! Our notepad, where it is switched on: in the menu of a text file, and in the place of the Notepad of Windows for files that
//! would open in that one. Nothing is written to Windows for it: only this file manager does so.
use crate::*;
use windows_sys::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR, ASSOCSTR_APPID, ASSOCSTR_EXECUTABLE, AssocQueryStringW};

pub(crate) const NAME: &str = "Smooth Notepad";

fn on() -> bool { winrust_common::home::look().is_some_and(|l| l.notepad) }

/// What Windows knows about the program that opens files with this ending.
fn known(ending: &str, what: ASSOCSTR) -> String {
    let (mut buf, mut n) = ([0u16; 600], 600u32);
    let found = unsafe { AssocQueryStringW(ASSOCF_NONE, what, w(ending).as_ptr(), w("open").as_ptr(), buf.as_mut_ptr(), &mut n) };
    if found == 0 { String::from_utf16_lossy(&buf[..(n as usize).clamp(1, 600) - 1]) } else { String::new() }
}
/// The Notepad that comes with Windows: the old one in its folder, or the newer one from the Store.
fn of_windows(exe: &str, app: &str, windows: &str) -> bool {
    let (exe, windows) = (exe.to_lowercase(), windows.to_lowercase());
    app.to_lowercase().starts_with("microsoft.windowsnotepad_")
        || exe.ends_with(r"\notepad.exe") && (exe.starts_with(&format!(r"{}\", windows.trim_end_matches('\\'))) || exe.contains(r"\windowsapps\microsoft.windowsnotepad_"))
}
fn ending(p: &Path) -> Option<String> { p.extension().map(|e| format!(".{}", e.to_string_lossy())) }

/// Would this file open in the Notepad of Windows? Then it opens in ours.
pub(crate) fn takes(p: &Path) -> bool {
    on() && ending(p).is_some_and(|e| of_windows(&known(&e, ASSOCSTR_EXECUTABLE), &known(&e, ASSOCSTR_APPID), &winrust_common::launch::windows_dir()))
}
/// Is ours offered for this file? For what is text, whatever opens it.
pub(crate) fn offered(p: &Path) -> bool {
    const TEXT: [&str; 34] = ["txt", "log", "md", "ini", "cfg", "conf", "csv", "tsv", "json", "xml", "yaml", "yml", "toml", "html", "htm", "css", "js", "ts", "py", "rs", "c", "h", "cpp", "cs", "java", "sql", "sh", "ps1", "bat", "cmd", "reg", "srt", "inf", "env"];
    on() && (p.extension().is_none_or(|e| TEXT.iter().any(|t| e.eq_ignore_ascii_case(t))) || takes(p))
}
pub(crate) fn open(p: &Path) -> bool {
    env::current_exe().is_ok_and(|exe| std::process::Command::new(exe).arg("--notepad").arg(p).spawn().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_notepad_of_windows_is_replaced() {
        let yes = [(r"C:\Windows\system32\NOTEPAD.EXE", ""), (r"C:\WINDOWS\notepad.exe", ""), (r"C:\Program Files\WindowsApps\Microsoft.WindowsNotepad_11.2410.21.0_x64__8wekyb3d8bbwe\Notepad\Notepad.exe", ""), ("", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App")];
        let no = [(r"C:\Tools\notepad.exe", ""), (r"C:\Program Files\Notepad++\notepad++.exe", ""), ("", ""), (r"C:\Windows2\notepad.exe", ""), (r"C:\Windows\regedit.exe", "")];
        assert!(yes.iter().all(|(e, a)| of_windows(e, a, r"C:\Windows")) && !no.iter().any(|(e, a)| of_windows(e, a, r"C:\Windows")));
    }
    /// It changes the look for all tests and depends on what this computer opens texts with: `--ignored`, and alone.
    #[test]
    #[ignore]
    fn switched_on_it_takes_what_the_notepad_of_windows_would_open() {
        winrust_common::home::set_look(|| winrust_common::home::Look { light: false, accent: 0, lang: winrust_common::Lang::En, clear: false, glass: false, tint: 0.6, corners: 1.0, typing_filters: false, flies: false, notepad: true });
        println!("{:?}", ["a.txt", "a.log", "a.md", "a.png", "a.exe", "a"].map(|f| (f, takes(Path::new(f)), offered(Path::new(f)))));
    }
    #[test]
    fn nothing_happens_while_it_is_switched_off() {
        assert!(!takes(Path::new(r"C:\a.txt")) && !offered(Path::new(r"C:\a.txt")));
    }
}
