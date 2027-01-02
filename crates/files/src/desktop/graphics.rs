//! The app that came with the graphics card, for the menu of the desktop.
use std::path::{Path, PathBuf};

pub(super) enum Card { Exe(&'static str, PathBuf), Package(&'static str, &'static str) }

/// By the folder they are installed in.
const PROGRAMS: [(&str, &str); 2] = [("NVIDIA App", r"NVIDIA Corporation\NVIDIA App\CEF\NVIDIA App.exe"), ("AMD Software", r"AMD\CNext\CNext\RadeonSoftware.exe")];
/// From the Store, by family and app.
const PACKAGES: [(&str, &str); 3] = [
    ("NVIDIA Control Panel", "NVIDIACorp.NVIDIAControlPanel_56jybvy8sckqj!NVIDIACorp.NVIDIAControlPanel"),
    ("Intel Graphics Software", "AppUp.IntelArcSoftware_8j3eq9eme6ctt!App"),
    ("Intel Graphics Command Center", "AppUp.IntelGraphicsExperience_8j3eq9eme6ctt!App"),
];

pub(super) fn find() -> Option<Card> {
    let dir = |name| std::env::var_os(name).map(PathBuf::from);
    look(dir("ProgramFiles").as_deref(), dir("LOCALAPPDATA").map(|d| d.join("Packages")).as_deref())
}
fn look(programs: Option<&Path>, packages: Option<&Path>) -> Option<Card> {
    let program = programs.and_then(|d| PROGRAMS.iter().map(|(name, p)| (*name, d.join(p))).find(|p| p.1.is_file()));
    program.map(|(name, p)| Card::Exe(name, p)).or_else(|| {
        let there = |id: &str| packages.is_some_and(|d| d.join(id.split('!').next().unwrap_or(id)).is_dir());
        PACKAGES.iter().find(|p| there(p.1)).map(|(name, id)| Card::Package(name, id))
    })
}
impl Card {
    pub(super) fn name(&self) -> &'static str { match self { Card::Exe(name, _) | Card::Package(name, _) => name } }
    pub(super) fn open(&self) {
        match self {
            Card::Exe(_, p) => { winrust_common::launch::executable_args(p, &[]); }
            Card::Package(_, id) => { winrust_common::launch::program(&format!(r"shell:AppsFolder\{id}")); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_what_is_installed_is_offered() {
        let dir = std::env::temp_dir().join(format!("smooth-card-test-{}", std::process::id()));
        let (programs, packages) = (dir.join("p"), dir.join("k"));
        assert!(look(Some(&programs), Some(&packages)).is_none() && look(None, None).is_none());
        std::fs::create_dir_all(packages.join("AppUp.IntelGraphicsExperience_8j3eq9eme6ctt")).unwrap();
        assert_eq!(look(Some(&programs), Some(&packages)).map(|c| c.name()), Some("Intel Graphics Command Center"));
        let amd = programs.join(PROGRAMS[1].1);
        std::fs::create_dir_all(amd.parent().unwrap()).unwrap();
        std::fs::write(&amd, "").unwrap();
        assert_eq!(look(Some(&programs), Some(&packages)).map(|c| c.name()), Some("AMD Software"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
