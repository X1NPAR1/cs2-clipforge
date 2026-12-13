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
}

#[cfg(not(windows))]
mod imp {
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

pub use imp::{foreground, mute, send_to_back};
