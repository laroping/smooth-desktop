//! Graphics cards: how busy they are, their memory and their temperature. Asked from the kernel of Windows directly: the performance
//! counters say the same, but list every engine of every program each time.
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LUID};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_REMOTE, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION};

/// What a card is at this moment.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Gpu {
    pub name: String,
    /// How much of the time its busiest engine was at work, 0–1.
    pub load: f32,
    /// Its own memory, or what it takes of that of the computer if it has none.
    pub used: u64,
    pub total: u64,
    /// In degrees Celsius, where the driver tells.
    pub heat: Option<f32>,
}

struct Card {
    name: String,
    luid: LUID,
    dedicated: u64,
    shared: u64,
    nodes: u32,
    segments: u32,
}
#[derive(Default)]
pub struct Cards {
    all: Vec<Card>,
    looked: Option<Instant>,
    /// The running time of each engine of a card, and when that was.
    was: Vec<(LUID, Vec<u64>, Instant)>,
    turn: u32,
    /// What of it takes longer to find out: the memory in use, and how hot it is.
    more: Vec<(LUID, u64, Option<f32>)>,
    programs: HashMap<(u32, u32), u64>,
    programs_at: Option<(LUID, Instant)>,
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn D3DKMTQueryStatistics(q: *mut Query) -> i32;
    fn D3DKMTOpenAdapterFromLuid(p: *mut Open) -> i32;
    fn D3DKMTQueryAdapterInfo(p: *mut Info) -> i32;
    fn D3DKMTCloseAdapter(p: *const u32) -> i32;
}
#[repr(C)]
struct Open {
    luid: LUID,
    handle: u32,
}
#[repr(C)]
struct Info {
    handle: u32,
    kind: u32,
    data: *mut c_void,
    size: u32,
}
/// `D3DKMT_QUERYSTATISTICS`. What comes back is read as numbers of 64 bits.
#[repr(C)]
struct Query {
    kind: u32,
    luid: LUID,
    process: HANDLE,
    result: [u64; 97],
    id: u32,
    more: u32,
}
const _: () = assert!(size_of::<Query>() == 0x328);
const ADAPTER: u32 = 0;
const SEGMENT: u32 = 3;
const NODE: u32 = 5;
const PROCESS_NODE: u32 = 6;

fn ask(kind: u32, luid: LUID, process: HANDLE, id: u32) -> Option<[u64; 97]> {
    let mut q = Query { kind, luid, process, result: [0; 97], id, more: 0 };
    (unsafe { D3DKMTQueryStatistics(&mut q) } >= 0).then_some(q.result)
}
/// Something that is known of the adapter itself.
fn info<T: Default>(luid: LUID, kind: u32) -> Option<T> {
    unsafe {
        let mut o = Open { luid, handle: 0 };
        if D3DKMTOpenAdapterFromLuid(&mut o) < 0 {
            return None;
        }
        let mut out = T::default();
        let ok = D3DKMTQueryAdapterInfo(&mut Info { handle: o.handle, kind, data: &mut out as *mut T as _, size: size_of::<T>() as u32 }) >= 0;
        D3DKMTCloseAdapter(&o.handle);
        ok.then_some(out)
    }
}
/// `D3DKMT_ADAPTER_PERFDATA`, `KMTQAITYPE_ADAPTERPERFDATA`
fn heat(luid: LUID) -> Option<f32> {
    #[repr(C)]
    #[derive(Default)]
    struct Perf {
        index: u32,
        numbers: [u64; 5],
        fan: u32,
        power: u32,
        tenths: u32,
        state: u8,
    }
    info::<Perf>(luid, 62).map(|p| p.tenths).filter(|t| (1..1500).contains(t)).map(|t| t as f32 / 10.0)
}

/// The cards that draw, each once. One can be listed several times, at the same place of the computer.
fn cards() -> Vec<Card> {
    let mut out: Vec<Card> = vec![];
    let mut places = vec![];
    let Ok(f) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return out };
    for i in 0.. {
        let Ok(d) = (unsafe { f.EnumAdapters1(i).and_then(|a| a.GetDesc1()) }) else { break };
        if d.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 | DXGI_ADAPTER_FLAG_REMOTE.0) as u32 != 0 {
            continue;
        }
        // `KMTQAITYPE_ADAPTERADDRESS`
        let place = info::<[u32; 3]>(d.AdapterLuid, 6);
        let Some(a) = ask(ADAPTER, d.AdapterLuid, HANDLE::default(), 0).filter(|_| place.is_none() || !places.contains(&place)) else { continue };
        places.push(place);
        let plain = crate::util::text(&d.Description).trim().to_string();
        let same = out.iter().filter(|c| c.name == plain || c.name.strip_prefix(&plain).is_some_and(|r| r.starts_with(" #"))).count();
        let name = if same > 0 { format!("{plain} #{}", same + 1) } else { plain };
        out.push(Card { name, luid: d.AdapterLuid, dedicated: d.DedicatedVideoMemory as u64, shared: d.SharedSystemMemory as u64, segments: a[0] as u32, nodes: (a[0] >> 32) as u32 });
    }
    out
}
/// The card that is meant. None was chosen, or that one is gone: the one with the most memory of its own.
fn pick<'a>(all: &'a [Card], name: &str) -> Option<&'a Card> {
    all.iter().find(|c| c.name == name).or_else(|| all.iter().rev().max_by_key(|c| c.dedicated))
}
fn two(all: &[Card], first: &str, second: &str) -> [Option<String>; 2] {
    let a = pick(all, first).map(|c| c.name.clone());
    let rest = || all.iter().filter(|c| Some(&c.name) != a.as_ref());
    let b = rest().find(|c| c.name == second).or_else(|| rest().rev().max_by_key(|c| c.dedicated)).map(|c| c.name.clone());
    [a, b]
}
/// The share of the time between two looks in which the busiest of them worked. Times are in units of 100 ns; one of nothing may be from long ago.
fn busiest(was: &[u64], now: &[u64], secs: f64) -> f32 {
    let most = was.iter().zip(now).filter(|(a, _)| **a > 0).map(|(a, b)| b.saturating_sub(*a)).max().unwrap_or(0);
    if secs <= 0.0 { 0.0 } else { (most as f64 / 1e7 / secs).clamp(0.0, 1.0) as f32 }
}

impl Cards {
    fn look(&mut self) {
        // One can come or go, and has another number after its driver was started again.
        if self.looked.is_none_or(|t| t.elapsed().as_secs() > 60) {
            (self.all, self.looked) = (cards(), Some(Instant::now()));
        }
    }
    /// The names of the two that are meant: never the same one twice, and no second where there is none.
    pub fn two(&mut self, first: &str, second: &str) -> [Option<String>; 2] {
        self.look();
        two(&self.all, first, second)
    }
    pub fn names(&mut self) -> Vec<String> {
        self.look();
        self.all.iter().map(|c| c.name.clone()).collect()
    }
    /// `all`: also what nobody sees on the bar, for the driver takes its time to tell. Otherwise that stays as it was.
    pub fn sample(&mut self, name: &str, all: bool) -> Option<Gpu> {
        self.look();
        let c = pick(&self.all, name)?;
        let none = HANDLE::default();
        // Some drivers take half a millisecond for each engine, and most of those never do anything: they are asked now and then.
        self.turn = self.turn.wrapping_add(1);
        let old = self.was.iter().find(|w| w.0 == c.luid && !self.turn.is_multiple_of(15)).map(|w| &w.1);
        let now: Option<Vec<u64>> = (0..c.nodes).map(|n| match old.and_then(|o| o.get(n as usize)) {
            Some(0) => Some(0),
            _ => ask(NODE, c.luid, none, n).map(|r| r[0]),
        }).collect();
        let Some(now) = now else {
            self.looked = None;
            return None;
        };
        let at = Instant::now();
        let load = self.was.iter().find(|w| w.0 == c.luid).map_or(0.0, |w| busiest(&w.1, &now, (at - w.2).as_secs_f64()));
        let own = c.dedicated >= 512 << 20;
        let (_, used, hot) = match self.more.iter().find(|m| !all && m.0 == c.luid) {
            Some(m) => *m,
            None => {
                // What is in use of a segment, and if that is memory of the computer.
                let parts = (0..c.segments).filter_map(|s| ask(SEGMENT, c.luid, none, s)).map(|r| (r[2], r[5] as u32 != 0));
                (c.luid, parts.filter(|p| p.1 != own).map(|p| p.0).sum(), heat(c.luid))
            }
        };
        let id = c.luid;
        self.more.retain(|m| m.0 != id);
        self.more.push((id, used, hot));
        let out = Gpu { name: c.name.clone(), load, used, total: if own { c.dedicated } else { c.shared }, heat: hot };
        self.was.retain(|w| w.0 != id);
        self.was.push((id, now, at));
        Some(out)
    }
    /// How much each of these programs has the card do. Two looks are needed for that.
    pub fn programs(&mut self, name: &str, pids: impl Iterator<Item = u32>) -> HashMap<u32, f32> {
        self.look();
        let Some(c) = pick(&self.all, name) else { return HashMap::new() };
        let at = Instant::now();
        let secs = self.programs_at.filter(|w| w.0 == c.luid).map(|w| (at - w.1).as_secs_f64());
        let (mut seen, mut out) = (HashMap::new(), HashMap::new());
        for pid in pids {
            let Ok(p) = (unsafe { OpenProcess(PROCESS_QUERY_INFORMATION, false, pid).or_else(|_| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)) }) else { continue };
            let mut most = 0;
            for n in 0..c.nodes {
                // One that does not use the card at all says so at once.
                let Some(r) = ask(PROCESS_NODE, c.luid, p, n) else { break };
                if r[0] > 0 {
                    seen.insert((pid, n), r[0]);
                    most = most.max(r[0].saturating_sub(self.programs.get(&(pid, n)).copied().unwrap_or(r[0])));
                }
            }
            let _ = unsafe { CloseHandle(p) };
            if let Some(s) = secs.filter(|s| most > 0 && *s > 0.0) {
                out.insert(pid, (most as f64 / 1e7 / s).min(1.0) as f32);
            }
        }
        (self.programs, self.programs_at) = (seen, Some((c.luid, at)));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(name: &str, own: u64) -> Card {
        Card { name: name.into(), luid: LUID::default(), dedicated: own, shared: 0, nodes: 1, segments: 1 }
    }
    #[test]
    fn the_chosen_card_or_the_one_with_the_most_memory() {
        let all = [card("Intel", 128), card("NVIDIA", 8192), card("NVIDIA #2", 8192)];
        assert_eq!(pick(&all, "Intel").unwrap().name, "Intel");
        assert_eq!(pick(&all, "").unwrap().name, "NVIDIA");
        assert_eq!(pick(&all, "gone").unwrap().name, "NVIDIA");
        assert!(pick(&[], "").is_none());
        let of = |a: &str, b: &str| two(&all, a, b).map(|n| n.unwrap_or_default());
        assert_eq!(of("", ""), ["NVIDIA", "NVIDIA #2"]);
        assert_eq!(of("Intel", ""), ["Intel", "NVIDIA"]);
        assert_eq!(of("Intel", "Intel"), ["Intel", "NVIDIA"], "not the same twice");
        assert_eq!(of("", "Intel"), ["NVIDIA", "Intel"]);
        assert_eq!(two(&all[..1], "", "")[1], None);
    }
    #[test]
    fn the_busiest_engine_counts_and_not_all_together() {
        assert_eq!(busiest(&[10, 10], &[5_000_010, 2_500_010], 1.0), 0.5);
        assert_eq!(busiest(&[9], &[5], 1.0), 0.0);
        assert_eq!(busiest(&[1], &[50_000_000], 1.0), 1.0);
        assert_eq!(busiest(&[0], &[50_000_000], 1.0), 0.0, "it began at some time since");
        assert_eq!(busiest(&[], &[], 1.0), 0.0);
    }
    /// For a look by hand, beside what the task manager says.
    #[test]
    #[ignore]
    fn what_this_computer_says() {
        let mut c = Cards::default();
        for n in c.names() {
            let _ = c.sample(&n, false);
            let t = Instant::now();
            let _ = c.sample(&n, false);
            println!("for the bar: {:?}", t.elapsed());
            c.programs(&n, crate::stats::pids().into_iter());
            std::thread::sleep(std::time::Duration::from_secs(2));
            let t = Instant::now();
            let s = c.sample(&n, true);
            let one = t.elapsed();
            let p = c.programs(&n, crate::stats::pids().into_iter());
            println!("{s:?} in {one:?}; {} programs, {:.3} all together, in {:?}", p.len(), p.values().sum::<f32>(), t.elapsed() - one);
        }
    }
}
