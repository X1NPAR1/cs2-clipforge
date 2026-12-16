//! "Record in background": keep the CS2 capture window behind other windows without focus and
//! mute its speaker output. Capture is unaffected: HLAE takes frames from the game's renderer
//! and audio from the engine mix (before Windows' per-app volume), so only what *you* hear is
//! silenced. CS2's own focus throttling (`engine_no_focus_sleep`, `snd_mute_losefocus`) is
//! disabled in the session cfg so an unfocused game records at full speed with sound.

#[cfg(windows)]
mod imp {
    use windows::core::{Interface, BOOL};
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow, SetWindowPos, GetForegroundWindow, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE,
    };

    struct Find {
        pid: u32,
        hwnd: Option<HWND>,
    }

    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let f = &mut *(l.0 as *mut Find);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == f.pid && IsWindowVisible(h).as_bool() {
            f.hwnd = Some(h);
            return BOOL(0);
        }
        BOOL(1)
    }

    pub fn foreground() -> isize {
        unsafe { GetForegroundWindow().0 as isize }
    }

    /// Pushes the process' main window to the bottom of the Z-order and gives focus back to
    /// `restore` (the window the user was using). Returns false until the window exists.
    pub fn send_to_back(pid: u32, restore: isize) -> bool {
        let mut f = Find { pid, hwnd: None };
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut f as *mut Find as isize));
            let Some(h) = f.hwnd else { return false };
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            if restore != 0 && restore != h.0 as isize {
                let _ = SetForegroundWindow(HWND(restore as *mut _));
            }
        }
        true
    }

    /// Mutes the process' audio session on the default output device. Returns false until
    /// the game has opened its audio session.
    pub fn mute(pid: u32) -> bool {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let run = || -> windows::core::Result<bool> {
                let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
                let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
                let mgr: IAudioSessionManager2 = dev.Activate(CLSCTX_ALL, None)?;
                let list = mgr.GetSessionEnumerator()?;
                let mut hit = false;
                for i in 0..list.GetCount()? {
                    let s = list.GetSession(i)?;
                    let s2: IAudioSessionControl2 = s.cast()?;
                    if s2.GetProcessId().unwrap_or(0) == pid {
                        let v: ISimpleAudioVolume = s.cast()?;
                        v.SetMute(true, std::ptr::null())?;
                        hit = true;
                    }
                }
                Ok(hit)
            };
            run().unwrap_or(false)
        }
    }

    /// Windows remembers a per-app mute for the game's exe (audio policy store), so the mute set
    /// while recording would carry over to normal play. Clears it for cs2.exe on every device,
    /// leaving the user's own per-app volume as it is.
    pub fn unmute_saved() {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
        use winreg::RegKey;
        const STORE: &str = r"Software\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore";
        const PROPS: &str = "{219ED5A0-9CBF-4F3A-B927-37C9E5C5F14F}";
        let Ok(store) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(STORE, KEY_READ) else { return };
        for name in store.enum_keys().flatten() {
            let Ok(k) = store.open_subkey_with_flags(&name, KEY_READ) else { continue };
            let id: String = k.get_value("").unwrap_or_default();
            if !id.to_ascii_lowercase().contains(r"\cs2.exe") {
                continue;
            }
            let Ok(p) = k.open_subkey_with_flags(PROPS, KEY_READ | KEY_SET_VALUE) else { continue };
            if let Ok(mut v) = p.get_raw_value("5") {
                // PROPVARIANT VT_BOOL: type 11, value at byte 8 (0 = not muted).
                if v.bytes.len() >= 10 && v.bytes[0] == 11 && v.bytes[8..10] != [0, 0] {
                    v.bytes[8] = 0;
                    v.bytes[9] = 0;
                    let _ = p.set_raw_value("5", &v);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn unmute_saved() {}
    pub fn foreground() -> isize {
        0
    }
    pub fn send_to_back(_: u32, _: isize) -> bool {
        true
    }
    pub fn mute(_: u32) -> bool {
        true
    }
}

pub use imp::{foreground, mute, send_to_back, unmute_saved};
