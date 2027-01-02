//! A shell behind a Windows pseudo console: what it writes arrives as window messages, what is typed is sent to it.
use std::io;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile};
use windows_sys::Win32::System::Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// New output waits; `wparam` says in which tab.
pub const WM_OUTPUT: u32 = WM_APP + 1;
/// The shell of a tab has ended.
pub const WM_ENDED: u32 = WM_APP + 2;
/// A shell that writes faster than it is shown waits beyond this.
const MOST: usize = 1 << 20;

pub struct Pty {
    console: HPCON,
    process: HANDLE,
    input: Sender<Vec<u8>>,
    pub output: Arc<Mutex<Vec<u8>>>,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

impl Pty {
    /// `dir`: the folder it starts in, or the one of the user.
    pub fn spawn(command: &str, dir: Option<&str>, cols: u16, rows: u16, window: HWND, id: usize) -> io::Result<Pty> {
        unsafe {
            let (mut in_read, mut in_write, mut out_read, mut out_write): (HANDLE, HANDLE, HANDLE, HANDLE) = (null_mut(), null_mut(), null_mut(), null_mut());
            if CreatePipe(&mut in_read, &mut in_write, null(), 0) == 0 {
                return Err(io::Error::last_os_error());
            }
            if CreatePipe(&mut out_read, &mut out_write, null(), 0) == 0 {
                let e = io::Error::last_os_error();
                CloseHandle(in_read);
                CloseHandle(in_write);
                return Err(e);
            }
            let mut console: HPCON = std::mem::zeroed();
            let made = CreatePseudoConsole(COORD { X: cols as i16, Y: rows as i16 }, in_read, out_write, 0, &mut console);
            // the console keeps its own copies of these ends
            CloseHandle(in_read);
            CloseHandle(out_write);
            if made < 0 {
                CloseHandle(in_write);
                CloseHandle(out_read);
                return Err(io::Error::from_raw_os_error(made));
            }
            let mut size = 0usize;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
            let mut list = vec![0usize; size.div_ceil(size_of::<usize>())];
            let attributes = list.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
            let mut startup: STARTUPINFOEXW = std::mem::zeroed();
            startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // none of our own handles, so that the shell takes those of the console
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.lpAttributeList = attributes;
            let mut info: PROCESS_INFORMATION = std::mem::zeroed();
            let mut line = wide(command);
            let home = dir.map(str::to_string).or_else(|| std::env::var("USERPROFILE").ok()).map(|h| wide(&h));
            let started = InitializeProcThreadAttributeList(attributes, 1, 0, &mut size) != 0
                && UpdateProcThreadAttribute(attributes, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, console as *const _, size_of::<HPCON>(), null_mut(), null()) != 0
                && CreateProcessW(null(), line.as_mut_ptr(), null(), null(), 0, EXTENDED_STARTUPINFO_PRESENT, null(), home.as_ref().map_or(null(), |h| h.as_ptr()), &startup.StartupInfo, &mut info) != 0;
            if !started {
                let e = io::Error::last_os_error();
                ClosePseudoConsole(console);
                CloseHandle(in_write);
                CloseHandle(out_read);
                return Err(e);
            }
            DeleteProcThreadAttributeList(attributes);
            CloseHandle(info.hThread);

            let output = Arc::new(Mutex::new(Vec::new()));
            let (window, read, shared) = (window as usize, out_read as usize, output.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 16 * 1024];
                loop {
                    let mut n = 0u32;
                    if ReadFile(read as HANDLE, buf.as_mut_ptr(), buf.len() as u32, &mut n, null_mut()) == 0 || n == 0 {
                        break;
                    }
                    let (empty, long) = {
                        let mut o = shared.lock().unwrap();
                        let empty = o.is_empty();
                        o.extend_from_slice(&buf[..n as usize]);
                        (empty, o.len() > MOST)
                    };
                    // one message for all that has gathered
                    if empty {
                        PostMessageW(window as HWND, WM_OUTPUT, id, 0);
                    }
                    if long {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                CloseHandle(read as HANDLE);
            });

            let (input, typed) = channel::<Vec<u8>>();
            let write = in_write as usize;
            std::thread::spawn(move || {
                for bytes in typed {
                    let mut at = 0;
                    while at < bytes.len() {
                        let mut n = 0u32;
                        if WriteFile(write as HANDLE, bytes[at..].as_ptr(), (bytes.len() - at) as u32, &mut n, null_mut()) == 0 {
                            break;
                        }
                        at += n as usize;
                    }
                }
                CloseHandle(write as HANDLE);
            });

            // its own handle to wait on, as the tab may close first
            let process = info.hProcess;
            let waited = OpenProcess(PROCESS_SYNCHRONIZE, 0, info.dwProcessId) as usize;
            std::thread::spawn(move || {
                if waited != 0 {
                    WaitForSingleObject(waited as HANDLE, INFINITE);
                    CloseHandle(waited as HANDLE);
                    // what it wrote last is still on its way
                    std::thread::sleep(Duration::from_millis(150));
                    PostMessageW(window as HWND, WM_ENDED, id, 0);
                }
            });
            Ok(Pty { console, process, input, output })
        }
    }

    pub fn send(&self, bytes: &[u8]) {
        let _ = self.input.send(bytes.to_vec());
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        unsafe { ResizePseudoConsole(self.console, COORD { X: cols as i16, Y: rows as i16 }) };
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        let console = self.console as usize;
        // older versions of Windows wait here until the output is read, which must not hold up the window
        std::thread::spawn(move || unsafe { ClosePseudoConsole(console as HPCON) });
        unsafe { CloseHandle(self.process) };
    }
}
