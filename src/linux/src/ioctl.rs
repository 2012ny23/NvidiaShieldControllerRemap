//! `_IOC` encoding for the asm-generic ioctl layout (x86, x86_64, arm, aarch64, riscv).
//!
//! The request type is `libc::Ioctl`: `unsigned long` on glibc but `int` on musl. Values above
//! `i32::MAX` are reinterpreted bit-for-bit on musl, which is what the kernel expects.

pub const IOC_NONE: u32 = 0;
pub const IOC_WRITE: u32 = 1;
pub const IOC_READ: u32 = 2;

pub const fn ioc(dir: u32, ty: u8, nr: u8, size: usize) -> libc::Ioctl {
    ((dir << 30) | ((size as u32 & 0x3FFF) << 16) | ((ty as u32) << 8) | nr as u32) as libc::Ioctl
}
pub const fn io(ty: u8, nr: u8) -> libc::Ioctl {
    ioc(IOC_NONE, ty, nr, 0)
}
pub const fn iow<T>(ty: u8, nr: u8) -> libc::Ioctl {
    ioc(IOC_WRITE, ty, nr, std::mem::size_of::<T>())
}
pub const fn iowr<T>(ty: u8, nr: u8) -> libc::Ioctl {
    ioc(IOC_READ | IOC_WRITE, ty, nr, std::mem::size_of::<T>())
}

// uinput (linux/uinput.h)
pub const UI_DEV_CREATE: libc::Ioctl = io(b'U', 1);
pub const UI_DEV_DESTROY: libc::Ioctl = io(b'U', 2);
pub const UI_DEV_SETUP: libc::Ioctl = iow::<libc::uinput_setup>(b'U', 3);
pub const UI_ABS_SETUP: libc::Ioctl = iow::<libc::uinput_abs_setup>(b'U', 4);
pub const UI_SET_EVBIT: libc::Ioctl = iow::<libc::c_int>(b'U', 100);
pub const UI_SET_KEYBIT: libc::Ioctl = iow::<libc::c_int>(b'U', 101);
pub const UI_SET_ABSBIT: libc::Ioctl = iow::<libc::c_int>(b'U', 103);
pub const UI_SET_FFBIT: libc::Ioctl = iow::<libc::c_int>(b'U', 107);
pub const UI_SET_PHYS: libc::Ioctl = iow::<*const libc::c_char>(b'U', 108);
pub const UI_BEGIN_FF_UPLOAD: libc::Ioctl = iowr::<libc::uinput_ff_upload>(b'U', 200);
pub const UI_END_FF_UPLOAD: libc::Ioctl = iow::<libc::uinput_ff_upload>(b'U', 201);
pub const UI_BEGIN_FF_ERASE: libc::Ioctl = iowr::<libc::uinput_ff_erase>(b'U', 202);
pub const UI_END_FF_ERASE: libc::Ioctl = iow::<libc::uinput_ff_erase>(b'U', 203);

// evdev (linux/input.h)
pub const EVIOCGRAB: libc::Ioctl = iow::<libc::c_int>(b'E', 0x90);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values() {
        // Values from linux/uinput.h and linux/input.h on x86_64 / aarch64.
        assert_eq!(UI_DEV_CREATE as u32, 0x5501);
        assert_eq!(UI_DEV_DESTROY as u32, 0x5502);
        assert_eq!(UI_DEV_SETUP as u32, 0x405c_5503);
        assert_eq!(UI_ABS_SETUP as u32, 0x401c_5504);
        assert_eq!(UI_SET_EVBIT as u32, 0x4004_5564);
        assert_eq!(UI_SET_KEYBIT as u32, 0x4004_5565);
        assert_eq!(UI_SET_ABSBIT as u32, 0x4004_5567);
        assert_eq!(UI_SET_FFBIT as u32, 0x4004_556b);
        assert_eq!(EVIOCGRAB as u32, 0x4004_4590);
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(UI_SET_PHYS as u32, 0x4008_556c);
            assert_eq!(UI_BEGIN_FF_UPLOAD as u32, 0xc068_55c8);
            assert_eq!(UI_END_FF_UPLOAD as u32, 0x4068_55c9);
            assert_eq!(UI_BEGIN_FF_ERASE as u32, 0xc00c_55ca);
        }
    }

    #[test]
    fn struct_sizes_match_kernel_abi() {
        assert_eq!(std::mem::size_of::<libc::uinput_setup>(), 92);
        assert_eq!(std::mem::size_of::<libc::uinput_abs_setup>(), 28);
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(std::mem::size_of::<libc::input_event>(), 24);
            assert_eq!(std::mem::size_of::<libc::ff_effect>(), 48);
            assert_eq!(std::mem::size_of::<libc::uinput_ff_upload>(), 104);
        }
    }
}
