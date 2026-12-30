use sallos_ime_ipc::Action;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Default)]
struct Modifiers {
    shortcut: bool,
    shift: bool,
    caps: bool,
}

pub(crate) fn action(key: usize, pending: bool) -> Option<Action> {
    let key = VIRTUAL_KEY(u16::try_from(key).ok()?);
    let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) < 0 };
    map(
        key,
        pending,
        Modifiers {
            shortcut: [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
                .into_iter()
                .any(down),
            shift: down(VK_SHIFT),
            caps: unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0 },
        },
    )
}

fn map(key: VIRTUAL_KEY, pending: bool, mods: Modifiers) -> Option<Action> {
    use Action::*;
    if mods.shortcut || mods.caps {
        return None;
    }
    if (VK_A.0..=VK_Z.0).contains(&key.0) && !mods.shift {
        return Some(Type((key.0 as u8 as char).to_ascii_lowercase()));
    }
    if mods.shift {
        return Some(Punctuation(match key {
            VK_1 => '！',
            VK_9 => '（',
            VK_0 => '）',
            VK_OEM_1 => '：',
            VK_OEM_2 => '？',
            VK_OEM_COMMA => '《',
            VK_OEM_PERIOD => '》',
            _ => return None,
        }));
    }
    if pending {
        if (VK_1.0..=VK_5.0).contains(&key.0) {
            return Some(Choose((key.0 - VK_1.0) as usize));
        }
        match key {
            VK_OEM_7 => return Some(Type('\'')),
            VK_SPACE => return Some(Accept),
            VK_TAB => return Some(Singles),
            VK_ESCAPE => return Some(Cancel),
            VK_RETURN => return Some(Raw),
            VK_BACK | VK_DELETE => return Some(Erase),
            VK_LEFT | VK_UP => return Some(Back),
            VK_RIGHT | VK_DOWN => return Some(Forward),
            VK_PRIOR | VK_OEM_MINUS => return Some(Prev),
            VK_NEXT | VK_OEM_PLUS => return Some(Next),
            _ => {}
        }
    }
    Some(Punctuation(match key {
        VK_OEM_COMMA => '，',
        VK_OEM_PERIOD => '。',
        VK_OEM_1 => '；',
        VK_OEM_5 => '、',
        VK_OEM_4 => '【',
        VK_OEM_6 => '】',
        _ => return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_and_english_are_passthrough() {
        for mods in [
            Modifiers {
                shortcut: true,
                ..Default::default()
            },
            Modifiers {
                caps: true,
                ..Default::default()
            },
            Modifiers {
                shift: true,
                ..Default::default()
            },
        ] {
            assert_eq!(map(VK_A, true, mods), None);
        }
        for vk in [
            VK_BACK, VK_DELETE, VK_RETURN, VK_SPACE, VK_1, VK_NEXT, VK_LEFT, VK_ESCAPE, VK_TAB,
        ] {
            assert_eq!(map(vk, false, Modifiers::default()), None);
        }
    }
    #[test]
    fn active_composition_handles_numbers_and_navigation() {
        for vk in [VK_BACK, VK_DELETE] {
            assert_eq!(map(vk, true, Modifiers::default()), Some(Action::Erase));
        }
        assert_eq!(
            map(VK_RETURN, true, Modifiers::default()),
            Some(Action::Raw)
        );
        assert_eq!(
            map(VK_N, false, Modifiers::default()),
            Some(Action::Type('n'))
        );
        assert_eq!(
            map(VK_3, true, Modifiers::default()),
            Some(Action::Choose(2))
        );
        assert_eq!(
            map(VK_TAB, true, Modifiers::default()),
            Some(Action::Singles)
        );
        assert_eq!(map(VK_NEXT, true, Modifiers::default()), Some(Action::Next));
        assert_eq!(
            map(VK_OEM_PERIOD, false, Modifiers::default()),
            Some(Action::Punctuation('。'))
        );
    }
}
