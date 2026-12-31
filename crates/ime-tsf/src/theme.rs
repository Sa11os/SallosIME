//! Native TSF popup colors. The desktop app owns the optional appearance file.
//! Read one short preference at composition start, never the document contents.
use std::{fs::File, io::Read, path::PathBuf};
use windows::{
    Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    core::w,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Text,
    Spelling,
    Accent,
    Selected,
    Secondary,
    Disabled,
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub surface: u32,
    pub separator: u32,
    pub selection: u32,
    pub hover: u32,
    text: u32,
    accent: u32,
    secondary: u32,
    disabled: u32,
}

pub(crate) const LIGHT: Palette = Palette {
    surface: 0xffffff,
    separator: 0xdedfe4,
    selection: 0x0071e3,
    hover: 0xeaf3ff,
    text: 0x1d1d1f,
    accent: 0x0067d8,
    secondary: 0x62656d,
    disabled: 0xb4b4bc,
};
const DARK: Palette = Palette {
    surface: 0x2c2c2e,
    separator: 0x444448,
    selection: 0x026bd3,
    hover: 0x39495e,
    text: 0xf5f5f7,
    accent: 0x69b4ff,
    secondary: 0xb3b3ba,
    disabled: 0x75757c,
};

impl Palette {
    pub fn current() -> Self {
        let mut bytes = [0u8; 16];
        let n = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .and_then(|root| File::open(root.join(r"SallosIME\appearance")).ok())
            .and_then(|mut file| file.read(&mut bytes).ok())
            .unwrap_or(0);
        Self::resolve(
            std::str::from_utf8(&bytes[..n]).unwrap_or_default(),
            system_dark,
        )
    }

    pub(crate) fn resolve(mode: &str, system: impl FnOnce() -> bool) -> Self {
        match mode {
            "light" => LIGHT,
            "dark" => DARK,
            _ if system() => DARK,
            _ => LIGHT,
        }
    }

    pub fn color(self, tone: Tone) -> u32 {
        match tone {
            Tone::Selected => 0xffffff,
            Tone::Text => self.text,
            Tone::Spelling | Tone::Accent => self.accent,
            Tone::Secondary => self.secondary,
            Tone::Disabled => self.disabled,
        }
    }
}

fn system_dark() -> bool {
    let mut value = 1u32;
    let mut len = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut len),
        )
    };
    status.is_ok() && value == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overrides_and_system_fallback() {
        for (mode, system_dark, expected) in [
            ("light", true, LIGHT),
            ("dark", false, DARK),
            ("system", true, DARK),
            ("", false, LIGHT),
            ("invalid", true, DARK),
        ] {
            let theme = Palette::resolve(mode, || system_dark);
            assert_eq!(theme.surface, expected.surface);
            assert_eq!(theme.color(Tone::Text), expected.text);
            assert_ne!(theme.color(Tone::Selected), theme.selection);
        }
    }
}
