//! Hard-wired network block: whenever this DLL is loaded, the game's own import table entries for
//! `ws2_32!WSAStartup`, `socket` and `WSASocketW` are pointed at stubs that always fail, so the game cannot open a
//! socket, even when another module in the process (an overlay such as Discord's) has already initialized Winsock.
//! ws2_32 itself is not modified, so those other modules keep working. There is no switch to turn it off. If the
//! block cannot be installed, the game is terminated.

use std::{
    ffi::{CStr, c_void},
    sync::atomic::{AtomicBool, Ordering},
};

use windows_sys::Win32::{
    Foundation::SetLastError,
    System::{
        Diagnostics::Debug::{IMAGE_DIRECTORY_ENTRY_IMPORT, IMAGE_NT_HEADERS64},
        LibraryLoader::{GetModuleHandleW, GetProcAddress},
        Memory::{PAGE_READWRITE, VirtualProtect},
        SystemServices::{IMAGE_DOS_HEADER, IMAGE_IMPORT_DESCRIPTOR},
    },
};

use crate::patch::{fail, log_line};

const WSASYSNOTREADY: i32 = 10091;
const WSAENETDOWN: u32 = 10050;
const INVALID_SOCKET: usize = usize::MAX;

fn refused(name: &str, logged: &AtomicBool) {
    if !logged.swap(true, Ordering::Relaxed) {
        log_line(&format!("network blocked: {name} call refused (further calls are refused silently)"));
    }
}

extern "system" fn refuse_wsastartup(_version: u16, _data: *mut c_void) -> i32 {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    refused("WSAStartup", &LOGGED);
    WSASYSNOTREADY
}

extern "system" fn refuse_socket(_af: i32, _kind: i32, _protocol: i32) -> usize {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    refused("socket", &LOGGED);
    unsafe { SetLastError(WSAENETDOWN) };
    INVALID_SOCKET
}

extern "system" fn refuse_wsasocketw(
    _af: i32,
    _kind: i32,
    _protocol: i32,
    _info: *const c_void,
    _g: u32,
    _flags: u32,
) -> usize {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    refused("WSASocketW", &LOGGED);
    unsafe { SetLastError(WSAENETDOWN) };
    INVALID_SOCKET
}

/// Import address table slots of `module` that ws2_32.dll bound to `target`.
fn iat_slots(module: usize, target: usize) -> Vec<*mut usize> {
    let at = |rva: u32| module + rva as usize;
    let dos = unsafe { &*(module as *const IMAGE_DOS_HEADER) };
    let nt = unsafe { &*(at(dos.e_lfanew as u32) as *const IMAGE_NT_HEADERS64) };
    let dir = nt.OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT as usize];
    let mut slots = Vec::new();
    let mut desc = at(dir.VirtualAddress) as *const IMAGE_IMPORT_DESCRIPTOR;
    while unsafe { (*desc).Name } != 0 {
        let d = unsafe { &*desc };
        let dll = unsafe { CStr::from_ptr(at(d.Name) as *const _) };
        if dll.to_bytes().eq_ignore_ascii_case(b"ws2_32.dll") {
            let mut slot = at(d.FirstThunk) as *mut usize;
            while unsafe { *slot } != 0 {
                if unsafe { *slot } == target {
                    slots.push(slot);
                }
                slot = unsafe { slot.add(1) };
            }
        }
        desc = unsafe { desc.add(1) };
    }
    slots
}

fn redirect(slot: *mut usize, to: usize) {
    let mut old = 0;
    if unsafe { VirtualProtect(slot as *const c_void, size_of::<usize>(), PAGE_READWRITE, &mut old) } == 0 {
        fail(format!("network block: VirtualProtect import slot @{:#x}", slot as usize));
    }
    unsafe { slot.write_volatile(to) };
    let mut tmp = 0;
    unsafe { VirtualProtect(slot as *const c_void, size_of::<usize>(), old, &mut tmp) };
    if unsafe { slot.read_volatile() } != to {
        fail(format!("network block: read-back mismatch @{:#x}", slot as usize));
    }
}

/// Install the block. Called synchronously from DllMain: the game imports WS2_32.dll statically, so it is already
/// mapped and the game's import table is already bound, and no game code has run yet.
pub fn block() {
    let ws2 = unsafe { GetModuleHandleW(windows_sys::w!("ws2_32.dll")) };
    if ws2.is_null() {
        fail("network block: ws2_32.dll is not loaded".into());
    }
    let game = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let stubs: [(&CStr, usize); 3] = [
        (c"WSAStartup", refuse_wsastartup as *const () as usize),
        (c"socket", refuse_socket as *const () as usize),
        (c"WSASocketW", refuse_wsasocketw as *const () as usize),
    ];
    for (name, stub) in stubs {
        let name_str = name.to_str().unwrap();
        let Some(real) = (unsafe { GetProcAddress(ws2, name.as_ptr().cast()) }) else {
            fail(format!("network block: ws2_32!{name_str} not found"));
        };
        let slots = iat_slots(game, real as usize);
        if slots.is_empty() {
            fail(format!("network block: no import of ws2_32!{name_str} in the game"));
        }
        for &slot in &slots {
            redirect(slot, stub);
        }
        log_line(&format!(
            "network blocked: the game's import of ws2_32!{name_str} always fails ({} slot)",
            slots.len()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCK_STREAM, WSADATA, WSASocketW, WSAStartup, socket};

    /// The test executable imports the three functions itself (through windows-sys), so `block()` redirects its
    /// own import table the same way it redirects the game's. One test only: `block()` runs once per process.
    #[test]
    fn block_refuses_main_module_imports_and_leaves_ws2_32_intact() {
        type Startup = unsafe extern "system" fn(u16, *mut WSADATA) -> i32;
        block();
        let mut data: WSADATA = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { WSAStartup(0x0202, &mut data) }, WSASYSNOTREADY);
        assert_eq!(unsafe { socket(AF_INET as i32, SOCK_STREAM, 0) }, INVALID_SOCKET);
        assert_eq!(unsafe { WSASocketW(AF_INET as i32, SOCK_STREAM, 0, std::ptr::null(), 0, 0) }, INVALID_SOCKET);
        let ws2 = unsafe { GetModuleHandleW(windows_sys::w!("ws2_32.dll")) };
        let real: Startup = unsafe { std::mem::transmute(GetProcAddress(ws2, c"WSAStartup".as_ptr().cast()).unwrap()) };
        assert_eq!(unsafe { real(0x0202, &mut data) }, 0);
    }
}
