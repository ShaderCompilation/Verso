//! crengine's CRC32, which names and checks the cached `.cr3` files, must
//! equal zlib's. On arm64 Android it uses the processor's instructions (see
//! `lStr_crc32` in build.rs), so there this test means something only on a
//! device; everywhere else it is zlib itself.

use std::ffi::{c_int, c_uint, c_ulong, c_void};
use std::ptr::null;

use crengine_sys as _; // links crengine and zlib

unsafe extern "C" {
    /// `lUInt32 lStr_crc32( lUInt32 prevValue, const void * buf, int size )`
    #[cfg_attr(not(target_env = "msvc"), link_name = "_Z10lStr_crc32jPKvi")]
    #[cfg_attr(target_env = "msvc", link_name = "?lStr_crc32@@YAIIPEBXH@Z")]
    fn lstr_crc32(prev: u32, buf: *const c_void, size: c_int) -> u32;
    fn crc32(crc: c_ulong, buf: *const u8, len: c_uint) -> c_ulong;
}

fn crengine(prev: u32, data: &[u8]) -> u32 {
    unsafe { lstr_crc32(prev, data.as_ptr().cast(), data.len() as c_int) }
}

fn zlib(prev: u32, data: &[u8]) -> u32 {
    unsafe { crc32(prev as c_ulong, data.as_ptr(), data.len() as c_uint) as u32 }
}

#[test]
fn crengines_crc32_is_zlibs() {
    #[cfg(all(target_arch = "aarch64", target_os = "android"))]
    {
        unsafe extern "C" {
            fn getauxval(kind: c_ulong) -> c_ulong;
        }
        const AT_HWCAP: c_ulong = 16;
        const HWCAP_CRC32: c_ulong = 1 << 7;
        let hwcap = unsafe { getauxval(AT_HWCAP) };
        assert_ne!(hwcap & HWCAP_CRC32, 0, "no CRC32 instructions here, so this would only test zlib");
    }

    for (data, crc) in [
        (&b""[..], 0),
        (b"a", 0xE8B7_BE43),
        (b"123456789", 0xCBF4_3926),
        (&[0; 32], 0x190A_55AD),
        (&[0xFF; 32], 0xFF6C_AB0B),
    ] {
        assert_eq!(crengine(0, data), crc, "{data:?}");
    }

    let mut seed = 1u32;
    let data: Vec<u8> = std::iter::repeat_with(|| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as u8
    })
    .take(100_003)
    .collect();
    for prev in [0, 1, 0xCBF4_3926, u32::MAX] {
        // zlib answers a missing buffer with 0, whatever came before.
        for size in [0, 9] {
            assert_eq!(unsafe { lstr_crc32(prev, null(), size) }, 0, "no buffer after {prev:#x}");
        }
        for start in 0..16 {
            for len in 0..=80 {
                let part = &data[start..start + len];
                assert_eq!(crengine(prev, part), zlib(prev, part), "{len} bytes from {start} after {prev:#x}");
            }
        }
        let whole = zlib(prev, &data);
        assert_eq!(crengine(prev, &data), whole);
        for split in (0..=80).chain([4_096, 65_537, data.len()]) {
            let (a, b) = data.split_at(split);
            assert_eq!(crengine(crengine(prev, a), b), whole, "split at {split} after {prev:#x}");
        }
    }
}
