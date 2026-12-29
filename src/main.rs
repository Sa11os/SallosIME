#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod desktop;
mod hosts;
mod update;

use anyhow::{Result, bail};
use desktop::Desktop;
use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};
use std::{cell::RefCell, rc::Rc};

fn main() -> Result<()> {
    let smoke = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--smoke") => true,
        Some(_) => bail!("用法：sallos-ime.exe [--smoke]"),
    };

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

        let initial = size(px(886.), px(586.));
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Sallos的输入法".into()),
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
                    app.start_updates(cx);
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
