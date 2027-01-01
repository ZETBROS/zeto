const INPUT_MOUSE: u32 = 0;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    dw_extra_info: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    input_type: u32,
    mi: MouseInput,
}

#[link(name = "user32")]
extern "system" {
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
}

fn send_flag(dw_flags: u32) -> Result<(), String> {
    let input = Input {
        input_type: INPUT_MOUSE,
        mi: MouseInput {
            dx: 0,
            dy: 0,
            mouse_data: 0,
            dw_flags,
            time: 0,
            dw_extra_info: 0,
        },
    };
    let sent = unsafe { SendInput(1, &input, std::mem::size_of::<Input>() as i32) };
    if sent == 1 {
        Ok(())
    } else {
        let err = std::io::Error::last_os_error();
        Err(format!(
            "Click was blocked by Windows (the target app may be running as administrator): {err}"
        ))
    }
}

pub fn perform_mouse_click(action: &str, px: i32, py: i32) -> Result<(), String> {
    let moved = unsafe { SetCursorPos(px, py) };
    if moved == 0 {
        let err = std::io::Error::last_os_error();
        return Err(format!("Could not move cursor to ({px}, {py}): {err}"));
    }
    std::thread::sleep(std::time::Duration::from_millis(30));
    match action {
        "right_click" => {
            send_flag(MOUSEEVENTF_RIGHTDOWN)?;
            std::thread::sleep(std::time::Duration::from_millis(20));
            send_flag(MOUSEEVENTF_RIGHTUP)?;
        }
        "double_click" => {
            send_flag(MOUSEEVENTF_LEFTDOWN)?;
            std::thread::sleep(std::time::Duration::from_millis(18));
            send_flag(MOUSEEVENTF_LEFTUP)?;
            std::thread::sleep(std::time::Duration::from_millis(55));
            send_flag(MOUSEEVENTF_LEFTDOWN)?;
            std::thread::sleep(std::time::Duration::from_millis(18));
            send_flag(MOUSEEVENTF_LEFTUP)?;
        }
        _ => {
            send_flag(MOUSEEVENTF_LEFTDOWN)?;
            std::thread::sleep(std::time::Duration::from_millis(20));
            send_flag(MOUSEEVENTF_LEFTUP)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win32_input_struct_matches_abi() {
        #[cfg(target_pointer_width = "64")]
        assert_eq!(std::mem::size_of::<Input>(), 40);
        #[cfg(target_pointer_width = "32")]
        assert_eq!(std::mem::size_of::<Input>(), 28);
    }
}
