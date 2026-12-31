//! Windows Phone Link (`PhoneExperienceHost.exe`): the phone app that comes with Windows.

/// Whether Windows Phone Link is running on this computer.
pub fn running() -> bool {
    crate::stats::running("PhoneExperienceHost.exe").is_some()
}
