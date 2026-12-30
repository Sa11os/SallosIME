//! The native candidate window and the GPUI app share one per-user preference.
use anyhow::{Context as _, Result};
use gpui::WindowAppearance;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(super) fn local_dir() -> Result<PathBuf> {
    if let Some(dir) = sallos_ime_ipc::isolated_dir() {
        return Ok(dir);
    }
    let path = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .context("请检查 LOCALAPPDATA 路径")?;
    Ok(path.join("SallosIME"))
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Appearance {
    Light,
    Dark,
    #[default]
    System,
}

impl Appearance {
    pub const OPTIONS: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "日间",
            Self::Dark => "夜间",
            Self::System => "跟随系统",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    pub fn load(root: &Path) -> Self {
        match fs::read_to_string(root.join("appearance")).as_deref() {
            Ok("light") => Self::Light,
            Ok("dark") => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn save(self, root: &Path) -> Result<()> {
        fs::create_dir_all(root)?;
        // Atomic replacement lets other processes see only a complete, BOM-free value.
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        file.write_all(self.key().as_bytes())?;
        file.persist(root.join("appearance"))?;
        Ok(())
    }

    pub fn palette(self, system: WindowAppearance) -> Palette {
        match self {
            Self::Dark => DARK,
            Self::Light => LIGHT,
            Self::System => match system {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => DARK,
                _ => LIGHT,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub canvas: u32,
    pub sidebar: u32,
    pub surface: u32,
    pub inset: u32,
    pub line: u32,
    pub ink: u32,
    pub secondary: u32,
    pub accent: u32,
    pub selected: u32,
    pub tint: u32,
    pub hover: u32,
}

pub(super) const LIGHT: Palette = Palette {
    canvas: 0xf8f8fa,
    sidebar: 0xedeff3,
    surface: 0xffffff,
    inset: 0xf5f6f8,
    line: 0xdedfe4,
    ink: 0x1d1d1f,
    secondary: 0x62656d,
    accent: 0x0067d8,
    selected: 0x0071e3,
    tint: 0xd9e8fc,
    hover: 0xe3e6eb,
};

pub(super) const DARK: Palette = Palette {
    canvas: 0x1c1c1e,
    sidebar: 0x242427,
    surface: 0x2c2c2e,
    inset: 0x333336,
    line: 0x444448,
    ink: 0xf5f5f7,
    secondary: 0xb3b3ba,
    accent: 0x69b4ff,
    selected: 0x026bd3,
    tint: 0x233f60,
    hover: 0x3e3e43,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_file_is_exact_and_recovers_from_unknown_values() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().join("SallosIME");
        assert_eq!(Appearance::load(&root), Appearance::System);
        for setting in Appearance::OPTIONS {
            setting.save(&root)?;
            assert_eq!(fs::read(root.join("appearance"))?, setting.key().as_bytes());
            assert_eq!(Appearance::load(&root), setting);
        }
        fs::write(root.join("appearance"), "dark\n")?;
        assert_eq!(Appearance::load(&root), Appearance::System);
        fs::write(root.join("appearance"), [0xff, 0xfe])?;
        assert_eq!(Appearance::load(&root), Appearance::System);
        Ok(())
    }

    #[test]
    fn explicit_mode_wins_while_system_tracks_the_platform() {
        use WindowAppearance::*;
        for system in [Light, VibrantLight, Dark, VibrantDark] {
            assert_eq!(Appearance::Light.palette(system).ink, LIGHT.ink);
            assert_eq!(Appearance::Dark.palette(system).ink, DARK.ink);
            let expected = if matches!(system, Dark | VibrantDark) {
                DARK
            } else {
                LIGHT
            };
            assert_eq!(Appearance::System.palette(system).ink, expected.ink);
        }
    }
}
