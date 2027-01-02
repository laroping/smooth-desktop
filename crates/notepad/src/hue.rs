//! What is marked has the colours of our lists. The text field of Windows takes them from the system and can be told no others,
//! so its question for them is answered by us, in this process alone. Where that does not work, it has those of Windows.
use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows_sys::Win32::Graphics::Gdi::{GetSysColor, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT};
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_READWRITE};

static GROUND: AtomicU32 = AtomicU32::new(NONE);
static INK: AtomicU32 = AtomicU32::new(NONE);
const NONE: u32 = u32::MAX;

/// The colours (COLORREF) from now on. `None`: those of Windows.
pub fn set(colors: Option<(u32, u32)>) {
    let (ground, ink) = colors.unwrap_or((NONE, NONE));
    GROUND.store(ground, Relaxed);
    INK.store(ink, Relaxed);
}

unsafe extern "system" fn answer(which: i32) -> u32 {
    let ours = match which {
        COLOR_HIGHLIGHT => GROUND.load(Relaxed),
        COLOR_HIGHLIGHTTEXT => INK.load(Relaxed),
        _ => NONE,
    };
    if ours == NONE { unsafe { GetSysColor(which) } } else { ours }
}

unsafe fn at<T: Copy>(base: *const u8, from: usize) -> T {
    unsafe { base.add(from).cast::<T>().read_unaligned() }
}

/// Where `library` keeps the address of a function it gets from another one, by its name.
unsafe fn place(library: *const u8, name: &CStr) -> Option<*mut *const c_void> {
    unsafe {
        let head = at::<u32>(library, 0x3C) as usize;
        // for 64 bits, and the lists of what is needed at the start and of what is fetched later
        if at::<u32>(library, head) != 0x4550 || at::<u16>(library, head + 24) != 0x20B {
            return None;
        }
        for (list, size, names, places, last) in [(1, 20, 0, 16, 12), (13, 32, 16, 12, 4)] {
            let mut one = at::<u32>(library, head + 24 + 112 + 8 * list) as usize;
            while one != 0 && at::<u32>(library, one + last) != 0 {
                let (names, places) = (at::<u32>(library, one + names) as usize, at::<u32>(library, one + places) as usize);
                let found = (0..).map(|i| (i, at::<u64>(library, names + 8 * i))).take_while(|(_, n)| names != 0 && *n != 0);
                // those without a name have the highest bit
                let found = found.filter(|(_, n)| n >> 63 == 0).find(|(_, n)| CStr::from_ptr(library.add(*n as usize + 2).cast()) == name);
                if let Some((i, _)) = found {
                    return Some(library.add(places + 8 * i) as *mut *const c_void);
                }
                one += size;
            }
        }
        None
    }
}

/// Call it once, when the library is there.
pub unsafe fn answer_for(library: HMODULE) {
    unsafe {
        if cfg!(not(target_pointer_width = "64")) || library.is_null() {
            return;
        }
        let Some(slot) = place(library as *const u8, c"GetSysColor") else { return };
        let mut was = 0;
        if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut was) != 0 {
            slot.write(answer as *const c_void);
            VirtualProtect(slot.cast(), 8, was, &mut was);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_library_of_the_text_field_asks_us() {
        unsafe {
            let library = crate::edit::library();
            let slot = place(library as *const u8, c"GetSysColor").expect("this Windows has it");
            assert!(std::ptr::eq(*slot, answer as *const c_void));
            assert!(place(library as *const u8, c"NoSuchFunction").is_none());
            set(Some((0x123456, 0x654321)));
            assert_eq!((answer(COLOR_HIGHLIGHT), answer(COLOR_HIGHLIGHTTEXT)), (0x123456, 0x654321));
            set(None);
            assert_eq!((answer(COLOR_HIGHLIGHT), answer(5)), (GetSysColor(COLOR_HIGHLIGHT), GetSysColor(5)));
        }
    }
}
