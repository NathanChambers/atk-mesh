use super::*;
use std::fs::{self, File};
#[cfg(not(windows))]
use std::process::{Command, Stdio};
use std::time::Instant;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[cfg(windows)]
fn launch(executable: &Path, workspace: &Path) -> Result<Option<std::process::Child>> {
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};

    #[repr(C)]
    struct StartupInfo {
        size: u32,
        reserved: *mut u16,
        desktop: *mut u16,
        title: *mut u16,
        position_and_size: [u32; 7],
        flags: u32,
        show_window: u16,
        reserved_bytes: u16,
        reserved_buffer: *mut u8,
        standard_handles: [*mut c_void; 3],
    }

    #[repr(C)]
    struct ProcessInformation {
        process: *mut c_void,
        thread: *mut c_void,
        process_id: u32,
        thread_id: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateProcessW(
            application: *const u16,
            command_line: *mut u16,
            process_attributes: *const c_void,
            thread_attributes: *const c_void,
            inherit_handles: i32,
            flags: u32,
            environment: *const c_void,
            directory: *const u16,
            startup: *const StartupInfo,
            process: *mut ProcessInformation,
        ) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    let application: Vec<_> = executable.as_os_str().encode_wide().chain([0]).collect();
    let mut command_line = Vec::new();
    quote_windows_argument(&mut command_line, executable.as_os_str())?;
    for argument in [
        OsStr::new("--workspace"),
        workspace.as_os_str(),
        OsStr::new("--port"),
        OsStr::new("0"),
        OsStr::new("--headless"),
    ] {
        command_line.push(u16::from(b' '));
        quote_windows_argument(&mut command_line, argument)?;
    }
    command_line.push(0);

    let startup = StartupInfo {
        size: std::mem::size_of::<StartupInfo>() as u32,
        reserved: null_mut(),
        desktop: null_mut(),
        title: null_mut(),
        position_and_size: [0; 7],
        flags: 0,
        show_window: 0,
        reserved_bytes: 0,
        reserved_buffer: null_mut(),
        standard_handles: [null_mut(); 3],
    };
    let mut process = ProcessInformation {
        process: null_mut(),
        thread: null_mut(),
        process_id: 0,
        thread_id: 0,
    };

    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
    // Inheriting handles would keep a disconnected client's output pipes open.
    let created = unsafe {
        CreateProcessW(
            application.as_ptr(),
            command_line.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP,
            null(),
            null(),
            &startup,
            &mut process,
        )
    };
    if created == 0 {
        return Err(std::io::Error::last_os_error().into());
    }

    unsafe {
        CloseHandle(process.thread);
        CloseHandle(process.process);
    }
    Ok(None)
}

#[cfg(windows)]
fn quote_windows_argument(command_line: &mut Vec<u16>, argument: &std::ffi::OsStr) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;

    let quote = u16::from(b'"');
    let slash = u16::from(b'\\');
    let mut slashes = 0;
    command_line.push(quote);
    for character in argument.encode_wide() {
        if character == 0 {
            return Err("editor argument contains a null character".into());
        }
        if character == slash {
            slashes += 1;
            continue;
        }

        let escapes = if character == quote {
            slashes * 2 + 1
        } else {
            slashes
        };
        command_line.extend(std::iter::repeat_n(slash, escapes));
        command_line.push(character);
        slashes = 0;
    }
    command_line.extend(std::iter::repeat_n(slash, slashes * 2));
    command_line.push(quote);
    Ok(())
}

#[cfg(not(windows))]
fn launch(executable: &Path, workspace: &Path) -> Result<Option<std::process::Child>> {
    let child = Command::new(executable)
        .arg("--workspace")
        .arg(workspace)
        .args(["--port", "0", "--headless"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(Some(child))
}

fn running(path: &Path) -> Result<bool> {
    let lock = match File::open(path.join(".mesh-editor.lock")) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    match lock.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(std::fs::TryLockError::WouldBlock) => Ok(true),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(2).collect();
    let [session, action] = args.as_slice() else {
        return Err("expected --editor SESSION ACTION".into());
    };
    let response = lease(&std::env::current_dir()?, session, action)?;
    println!("{response}");
    Ok(())
}

pub(super) fn lease(root: &Path, session: &str, action: &str) -> Result<Value> {
    let standalone = session == "." || session.starts_with("./");
    let name = session.strip_prefix("./").unwrap_or(session);
    if standalone && action == "create" {
        return Err("standalone mesh paths must already exist".into());
    }
    if name.is_empty()
        || (session != "." && name.ends_with(['.', ' ']))
        || name.chars().any(char::is_control)
        || name.contains(['/', '\\', ':'])
    {
        return Err("invalid workspace".into());
    }
    if action == "create" {
        let root = root.canonicalize()?;
        let directory = root.join(".mesh/workspaces");
        for parent in [root.join(".mesh"), directory.clone()] {
            if parent.try_exists()? && !parent.canonicalize()?.starts_with(&root) {
                return Err("workspace directory outside project".into());
            }
        }
        let path = directory.join(session);
        atk_mesh::session::Session::create_tree(&path, &atk_mesh::Document::empty())?;
        return Ok(json!({"ok":true,"result":{"created":path}}));
    }
    if !matches!(
        action,
        "status" | "renew" | "pin" | "unpin" | "close_when_idle"
    ) {
        return Err("invalid editor action".into());
    }
    let root = root.canonicalize()?;
    let directory = if standalone { root.clone() } else { root.join(".mesh/workspaces") };
    let path = directory.join(session).canonicalize()?;
    if !path.starts_with(&root) || !atk_mesh::mesh_tree::storage::entry(&path).is_file() {
        return Err("expected an existing mesh workspace".into());
    }

    let mut child = None;
    if !running(&path)? {
        if matches!(action, "status" | "close_when_idle") {
            return Ok(
                json!({"ok":true,"result":{"editor_running":false,"pinned":false,"job_active":false,"closing":action=="close_when_idle"}})
            );
        }
        let exe = std::env::current_exe()?
            .with_file_name(format!("atk-mesh{}", std::env::consts::EXE_SUFFIX));
        child = launch(&exe, &path)?;
    }

    let request = json!({"action":action,"expected_workspace":path});
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if running(&path)? {
            let port = fs::read_to_string(path.join(".mesh-editor.port"))
                .ok()
                .and_then(|s| s.parse::<u16>().ok());
            if let Some(port) = port {
                if let Ok(mut response) = request_json(
                    "POST",
                    "/editor-lease",
                    Some(&request),
                    port,
                    Some(Duration::from_secs(5)),
                ) {
                    if response["ok"] == true && response["result"]["editor_running"] == true {
                        response["result"]["port"] = json!(port);
                        return Ok(response);
                    }
                    if response["error"] != "editor workspace mismatch" {
                        return Err(format!("editor lease failed: {response}").into());
                    }
                }
            }
        } else if let Some(process) = &mut child {
            if process.try_wait()?.is_some() {
                return Err("mesh editor failed to start".into());
            }
        }
        if Instant::now() >= deadline {
            return Err("mesh editor did not respond, check for a previous version".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
