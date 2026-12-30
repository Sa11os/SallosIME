//! A top-level hidden window also receives TaskbarCreated after Explorer restarts.
use sallos_ime_ipc::Endpoint;
use sallos_ime_server::{Request, request};
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    ptr::{null, null_mut},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CREATE_NO_WINDOW},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const CALLBACK: u32 = WM_APP + 17;
static CREATED: AtomicU32 = AtomicU32::new(0);

fn icon(hwnd: HWND, add: bool) -> bool {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: CALLBACK,
            hIcon: LoadIconW(GetModuleHandleW(null()), 1usize as *const u16),
            ..Default::default()
        };
        for (slot, c) in data
            .szTip
            .iter_mut()
            .zip("Sallos的输入法 · 右键打开设置".encode_utf16())
        {
            *slot = c;
        }
        if add {
            if data.hIcon.is_null() || Shell_NotifyIconW(NIM_ADD, &data) == 0 {
                return false;
            }
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &data) != 0
        } else {
            Shell_NotifyIconW(NIM_DELETE, &data) != 0
        }
    }
}

const PAGES: [&str; 4] = ["--settings", "--memory", "--dictionaries", "--statistics"];

fn desktop_command(page: &str) -> Option<Command> {
    let dir: PathBuf = std::env::current_exe().ok()?.parent()?.to_owned();
    let mut command = Command::new(dir.join("sallos-ime.exe"));
    // The management UI has its own window. Avoid an extra debug console.
    command
        .arg(page)
        .current_dir(dir)
        .creation_flags(CREATE_NO_WINDOW);
    Some(command)
}

fn open(page: &str) {
    if desktop_command(page).is_some_and(|mut cmd| cmd.spawn().is_ok()) {
        return;
    }
    unsafe {
        MessageBoxW(
            null_mut(),
            w!("请检查安装目录中的 sallos-ime.exe。"),
            w!("无法打开设置"),
            MB_ICONERROR,
        );
    }
}

fn exit() {
    let done = Endpoint::local()
        .ok()
        .and_then(|ep| request(&ep, Request::Exit).ok())
        .is_some();
    if !done {
        unsafe {
            MessageBoxW(
                null_mut(),
                w!("未能保存配置，输入服务继续运行。"),
                w!("Sallos的输入法"),
                MB_ICONWARNING,
            );
        }
    }
}

fn context_menu() -> HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return menu;
        }
        AppendMenuW(menu, MF_STRING, 1, w!("打开设置"));
        AppendMenuW(menu, MF_STRING, 2, w!("姓名与记忆"));
        AppendMenuW(menu, MF_STRING, 3, w!("词库管理"));
        AppendMenuW(menu, MF_STRING, 4, w!("输入统计"));
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, 5, w!("退出输入服务"));
        SetMenuDefaultItem(menu, 1, 0);
        menu
    }
}

fn menu(hwnd: HWND) {
    // Some shells deliver the legacy button-up and WM_CONTEXTMENU together.
    // TrackPopupMenu pumps messages, so prevent nested popup loops.
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    if ACTIVE.swap(true, Ordering::Acquire) {
        return;
    }
    unsafe {
        let menu = context_menu();
        if menu.is_null() {
            ACTIVE.store(false, Ordering::Release);
            return;
        }
        let mut pos = POINT::default();
        GetCursorPos(&mut pos);
        SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            pos.x,
            pos.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        ACTIVE.store(false, Ordering::Release);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        match id {
            1..=4 => open(PAGES[id as usize - 1]),
            5 => exit(),
            _ => {}
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        CALLBACK => {
            match l as u32 & 0xffff {
                WM_CONTEXTMENU | WM_RBUTTONUP => menu(hwnd),
                NIN_SELECT | NIN_KEYSELECT => open("--settings"),
                _ => {}
            }
            0
        }
        WM_ENDSESSION if w != 0 => {
            if let Ok(ep) = Endpoint::local() {
                let _ = request(&ep, Request::Exit);
            }
            0
        }
        WM_CLOSE => {
            exit();
            0
        }
        m if m != 0 && m == CREATED.load(Ordering::Relaxed) => {
            icon(hwnd, true);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

fn window() -> HWND {
    unsafe {
        let module = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: module,
            lpszClassName: w!("SallosIME.Tray"),
            lpfnWndProc: Some(window_proc),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return null_mut();
        }
        CREATED.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::Relaxed,
        );
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.lpszClassName,
            w!("SallosIME.Server"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        )
    }
}

pub fn run(stop: Arc<AtomicBool>) {
    unsafe {
        let hwnd = window();
        if hwnd.is_null() {
            return;
        }
        icon(hwnd, true);
        SetTimer(hwnd, 1, 350, None);
        let mut msg = MSG::default();
        while !stop.load(Ordering::Acquire) && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        KillTimer(hwnd, 1);
        icon(hwnd, false);
        DestroyWindow(hwnd);
    }
}

/// Exercise our actual hidden window, resource, notification area registration,
/// menu strings and launch command. Do not start a profile or process any input.
#[cfg(debug_assertions)]
pub fn check() -> i32 {
    unsafe {
        let hwnd = window();
        if hwnd.is_null() {
            return 2;
        }
        let added = icon(hwnd, true);
        let identifier = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        };
        let mut area = RECT::default();
        let located = Shell_NotifyIconGetRect(&identifier, &mut area) >= 0
            && area.bottom > area.top
            && area.right > area.left;
        let menu = context_menu();
        let is_valid = !menu.is_null()
            && GetMenuItemCount(menu) == 6
            && GetMenuDefaultItem(menu, 0, 0) == 1
            && [
                "打开设置",
                "姓名与记忆",
                "词库管理",
                "输入统计",
                "退出输入服务",
            ]
            .iter()
            .enumerate()
            .all(|(i, expected)| {
                let mut label = [0u16; 64];
                let count = GetMenuStringW(
                    menu,
                    (i + 1) as u32,
                    label.as_mut_ptr(),
                    label.len() as i32,
                    MF_BYCOMMAND,
                );
                count > 0 && String::from_utf16_lossy(&label[..count as usize]) == *expected
            });
        let target = desktop_command(PAGES[0]).is_some_and(|cmd| {
            std::path::Path::new(cmd.get_program()).is_file()
                && cmd.get_args().eq([std::ffi::OsStr::new("--settings")])
        });
        if !menu.is_null() {
            DestroyMenu(menu);
        }
        let removed = icon(hwnd, false);
        DestroyWindow(hwnd);
        if !added {
            3
        } else if !is_valid {
            4
        } else if !target {
            5
        } else if !removed {
            6
        } else if !located {
            7
        } else {
            0
        }
    }
}
