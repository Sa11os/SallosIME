#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ai;
mod desktop;
mod dictionaries;

gpui::actions!(
    sallos,
    [OpenSettings, OpenMemory, OpenDictionaries, OpenStatistics]
);
mod hosts;
mod update;

use anyhow::{Result, bail};
use desktop::Desktop;
use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use std::{cell::RefCell, rc::Rc};

fn main() -> Result<()> {
    let arg = std::env::args().nth(1).unwrap_or_default();
    #[cfg(debug_assertions)]
    if arg == "--check-backup" {
        return desktop::check_backup();
    }
    if arg == "--help" {
        println!("sallos-ime.exe [--settings|--memory|--statistics|--dictionaries|--smoke]");
        return Ok(());
    }
    let preview = cfg!(debug_assertions) && arg == "--preview";
    let _temp = if preview {
        Some(sallos_ime_server::Isolated::local(
            std::env::current_exe()?.as_os_str(),
        )?)
    } else {
        None
    };
    let arg = if preview { "--memory".to_owned() } else { arg };
    let arg = if arg == "--dock-action" {
        let i = std::env::args()
            .nth(2)
            .unwrap_or_default()
            .parse::<usize>()?;
        ["--settings", "--memory", "--dictionaries", "--statistics"]
            .get(i)
            .copied()
            .unwrap_or("")
            .to_string()
    } else {
        arg
    };
    let smoke = match arg.as_str() {
        "--smoke" => true,
        "" | "--settings" | "--memory" | "--dictionaries" | "--statistics" => false,
        _ => {
            bail!("用法：sallos-ime.exe [--smoke|--settings|--memory|--statistics|--dictionaries]")
        }
    };

    // A debug build launched from Explorer gets its own otherwise empty
    // console. Never detach from a developer's terminal or a CLI self-check.
    #[cfg(all(debug_assertions, windows))]
    if !smoke && !preview {
        use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
        let mut id = 0u32;
        unsafe {
            if GetConsoleProcessList(&mut id, 1) == 1 && id == std::process::id() {
                FreeConsole();
            }
        }
    }

    let result = Rc::new(RefCell::new(if smoke {
        Err(anyhow::anyhow!("GPUI 自检提前退出"))
    } else {
        Ok(())
    }));
    let report = Rc::clone(&result);
    Application::new().run(move |cx: &mut App| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        if !smoke && sallos_ime_ipc::isolated_dir().is_none() {
            cx.set_dock_menu(vec![
                gpui::MenuItem::action("打开设置", OpenSettings),
                gpui::MenuItem::action("姓名与记忆", OpenMemory),
                gpui::MenuItem::action("词库管理", OpenDictionaries),
                gpui::MenuItem::action("输入统计", OpenStatistics),
            ]);
        }
        let initial = size(px(986.), px(674.));
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(
                    if preview {
                        "SallosIME · 隔离验收"
                    } else if cfg!(debug_assertions) {
                        "Sallos的输入法 · 开发版"
                    } else {
                        "Sallos的输入法"
                    }
                    .into(),
                ),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, initial, cx))),
            window_min_size: Some(size(px(692.), px(470.))),
            show: !smoke,
            focus: !smoke,
            ..Default::default()
        };
        let window_report = Rc::clone(&report);
        if let Err(error) = cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let mut app = Desktop::new(window, cx, smoke);
                if smoke {
                    window.resize(initial);
                    app.smoke(window, cx, window_report);
                } else {
                    app.start_profile(&arg, cx);
                    if !preview {
                        app.start_updates(cx);
                    }
                }
                app
            })
        }) {
            *report.borrow_mut() = Err(error.context("GPUI 窗口初始化失败"));
            cx.quit();
        }
    });
    result.replace(Ok(()))?;
    if smoke {
        println!("SallosIME GPUI smoke passed");
    }
    Ok(())
}
