//! The current thread's stack as addresses inside each library, for symbols
//! kept elsewhere. Android's library is stripped, so Rust's own backtrace has
//! hardly a name there and no address that means anything outside the process.
//! The lines look like a tombstone's, and `scripts/symbolicate-android.sh`
//! reads them:
//!
//! ```text
//!   #03 pc 00000000012ab9f0  libverso_mobile.so (BuildId: 5f0c…)
//! ```
//!
//! The build ID (from `build.rs`) tells which symbols fit.

use std::ffi::{CStr, c_int, c_void};
use std::fmt::Write;

const MAX_FRAMES: usize = 256;

unsafe extern "C-unwind" {
    fn _Unwind_Backtrace(step: extern "C" fn(*mut c_void, *mut c_void) -> c_int, data: *mut c_void) -> c_int;
    #[cfg(not(target_arch = "arm"))]
    fn _Unwind_GetIP(context: *mut c_void) -> usize;
    #[cfg(target_arch = "arm")]
    fn _Unwind_VRS_Get(context: *mut c_void, class: c_int, register: u32, kind: c_int, value: *mut c_void) -> c_int;
}

/// The address a frame returns to, or 0.
///
/// # Safety
/// `context` is the one the unwinder passed to `step`.
#[cfg(not(target_arch = "arm"))]
unsafe fn instruction(context: *mut c_void) -> usize {
    unsafe { _Unwind_GetIP(context) }
}

/// On 32-bit ARM `_Unwind_GetIP` is only an inline function in the NDK's
/// `unwind.h`, with no symbol to link; this is what it does.
///
/// # Safety
/// `context` is the one the unwinder passed to `step`.
#[cfg(target_arch = "arm")]
unsafe fn instruction(context: *mut c_void) -> usize {
    const CORE_REGISTERS: c_int = 0; // _UVRSC_CORE
    const AS_U32: c_int = 0; // _UVRSD_UINT32
    const PC: u32 = 15;
    let mut pc = 0u32;
    // SAFETY: a core register is written as the u32 `pc` is.
    let result = unsafe { _Unwind_VRS_Get(context, CORE_REGISTERS, PC, AS_U32, (&raw mut pc).cast()) };
    // The lowest bit says the code is Thumb and isn't part of the address.
    if result == 0 { pc as usize & !1 } else { 0 }
}

struct Library {
    name: String,
    /// What the loader added to the addresses in the file.
    base: usize,
    build_id: String,
    /// The stack's addresses that are in it.
    pcs: Vec<usize>,
}

pub(crate) fn capture() -> String {
    let mut pcs: Vec<usize> = Vec::with_capacity(MAX_FRAMES);
    // SAFETY: `step` gets `pcs` back, which outlives the call.
    unsafe { _Unwind_Backtrace(step, (&raw mut pcs).cast()) };
    let mut search = (pcs, Vec::<Library>::new());
    // SAFETY: `visit` gets `search` back, which outlives the call.
    unsafe { libc::dl_iterate_phdr(Some(visit), (&raw mut search).cast()) };
    let (pcs, libraries) = search;

    let mut text = String::new();
    for (index, pc) in pcs.iter().enumerate() {
        let _ = match libraries.iter().find(|library| library.pcs.contains(pc)) {
            Some(Library { name, base, build_id, .. }) => {
                writeln!(text, "  #{index:02} pc {:016x}  {name} (BuildId: {build_id})", pc - base)
            }
            None => writeln!(text, "  #{index:02} pc {pc:016x}  <unknown>"),
        };
    }
    text
}

extern "C" fn step(context: *mut c_void, data: *mut c_void) -> c_int {
    // SAFETY: `data` is `capture`'s vector and `context` the unwinder's own.
    let (pcs, ip) = unsafe { (&mut *data.cast::<Vec<usize>>(), instruction(context)) };
    if ip == 0 || pcs.len() == MAX_FRAMES {
        return 5; // _URC_END_OF_STACK
    }
    // A return address can already be on the next line, or in the next function.
    pcs.push(ip - 1);
    0
}

extern "C" fn visit(info: *mut libc::dl_phdr_info, _size: usize, data: *mut c_void) -> c_int {
    // SAFETY: the loader keeps `info`, its headers and the segments they name
    // mapped during this call, and `data` is `capture`'s pair.
    unsafe {
        let (pcs, libraries) = &mut *data.cast::<(Vec<usize>, Vec<Library>)>();
        let info = &*info;
        if info.dlpi_phdr.is_null() {
            return 0;
        }
        let base = info.dlpi_addr as usize;
        let headers = std::slice::from_raw_parts(info.dlpi_phdr, info.dlpi_phnum as usize);
        let inside = |pc: &usize| {
            headers.iter().any(|h| {
                h.p_type == libc::PT_LOAD && pc.wrapping_sub(base.wrapping_add(h.p_vaddr as usize)) < h.p_memsz as usize
            })
        };
        let pcs: Vec<usize> = pcs.iter().copied().filter(inside).collect();
        if pcs.is_empty() {
            return 0;
        }
        let path = if info.dlpi_name.is_null() { c"" } else { CStr::from_ptr(info.dlpi_name) }.to_string_lossy();
        let name = path.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("<main>").to_owned();
        let build_id = headers
            .iter()
            .filter(|h| h.p_type == libc::PT_NOTE)
            .find_map(|h| {
                let start = base.wrapping_add(h.p_vaddr as usize) as *const u8;
                build_id(std::slice::from_raw_parts(start, h.p_filesz as usize))
            })
            .unwrap_or_else(|| "none".into());
        libraries.push(Library { name, base, build_id, pcs });
    }
    0
}

/// The GNU build ID among a segment's notes.
fn build_id(mut notes: &[u8]) -> Option<String> {
    loop {
        let (header, rest) = notes.split_at_checked(12)?;
        let word = |at: usize| u32::from_ne_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
        let (name, rest) = rest.split_at_checked((word(0) as usize).next_multiple_of(4))?;
        let length = word(4) as usize;
        if word(8) == 3 && name == b"GNU\0" {
            return Some(rest.get(..length)?.iter().map(|byte| format!("{byte:02x}")).collect());
        }
        notes = rest.get(length.next_multiple_of(4)..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[inline(never)]
    fn marked() -> String {
        std::hint::black_box(capture())
    }

    #[test]
    fn frames_are_addresses_inside_their_library() {
        let text = marked();
        let mut found = (vec![marked as fn() -> String as usize], Vec::<Library>::new());
        // SAFETY: as in `capture`.
        unsafe { libc::dl_iterate_phdr(Some(visit), (&raw mut found).cast()) };
        let start = found.0[0] - found.1[0].base;
        let ours = |line: &str| {
            let (pc, library) = line.split_once(" pc ")?.1.split_once("  ")?;
            Some((usize::from_str_radix(pc, 16).ok()?, library.to_owned()))
        };
        let frames: Vec<_> = text.lines().filter_map(ours).collect();
        assert!(
            frames
                .iter()
                .any(|(pc, library)| (start..start + 512).contains(pc) && library.starts_with("<main> (BuildId: ")),
            "{start:x} not in\n{text}"
        );
    }

    #[test]
    fn the_build_id_is_found_among_other_notes() {
        let note = |name: &[u8], kind: u32, value: &[u8]| {
            let mut out = Vec::new();
            for word in [name.len() as u32, value.len() as u32, kind] {
                out.extend(word.to_ne_bytes());
            }
            for part in [name, value] {
                out.extend(part);
                out.resize(out.len().next_multiple_of(4), 0);
            }
            out
        };
        let android = note(b"Android\0", 1, &[26, 0, 0, 0, 1]);
        let id = note(b"GNU\0", 3, &[0x5f, 0x0c, 0xab]);
        assert_eq!(build_id(&[android.clone(), id.clone()].concat()).as_deref(), Some("5f0cab"));
        assert_eq!(build_id(&android), None);
        assert_eq!(build_id(&id[..id.len() - 4]), None);
    }
}
