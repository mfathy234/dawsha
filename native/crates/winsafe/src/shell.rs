//! The taskbar jump list, and handing the foreground to another process.

/// One jump list entry that starts this program with `arguments`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JumpEntry {
    pub title: String,
    pub arguments: String,
}

/// Lets process `pid` bring its own window to the front.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn allow_foreground(pid: u32) {
    use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    // Safety: the call takes only a process id.
    let _ = unsafe { AllowSetForegroundWindow(pid) };
}

#[cfg(not(windows))]
pub fn allow_foreground(_pid: u32) {}

/// Replaces this program's jump list with a titled group and the tasks below it. Windows privacy
/// settings may refuse it, which is reported and otherwise harmless.
#[cfg(windows)]
pub fn set_jump_list(
    heading: &str,
    group: &[JumpEntry],
    tasks: &[JumpEntry],
) -> Result<(), String> {
    let heading = heading.to_string();
    let (group, tasks) = (group.to_vec(), tasks.to_vec());
    // A thread of its own, so its COM apartment does not meet the window's.
    std::thread::spawn(move || write_jump_list(&heading, &group, &tasks))
        .join()
        .map_err(|_| "The jump list could not be written.".to_string())?
        .map_err(|error| error.message())
}

#[cfg(not(windows))]
pub fn set_jump_list(_: &str, _: &[JumpEntry], _: &[JumpEntry]) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn write_jump_list(
    heading: &str,
    group: &[JumpEntry],
    tasks: &[JumpEntry],
) -> windows::core::Result<()> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, ShellLink,
    };

    let program = std::env::current_exe().map_err(|_| windows::core::Error::from_win32())?;
    let program = HSTRING::from(program.as_os_str());
    // Safety: COM is started on this thread and every interface is released before it is stopped.
    let collection = |entries: &[JumpEntry]| -> windows::core::Result<IObjectArray> {
        unsafe {
            let all: IObjectCollection =
                CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
            for entry in entries {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&program)?;
                link.SetArguments(&HSTRING::from(entry.arguments.as_str()))?;
                link.SetIconLocation(&program, 0)?;
                let properties: IPropertyStore = link.cast()?;
                properties.SetValue(&PKEY_Title, &PROPVARIANT::from(entry.title.as_str()))?;
                properties.Commit()?;
                all.AddObject(&link)?;
            }
            all.cast()
        }
    };
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let written = (|| {
            let list: ICustomDestinationList =
                CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
            let mut slots = 0;
            let _removed: IObjectArray = list.BeginList(&mut slots)?;
            if !group.is_empty() {
                // Refused when the person removed one of these entries; the tasks still go in.
                let _ = list.AppendCategory(&HSTRING::from(heading), &collection(group)?);
            }
            list.AddUserTasks(&collection(tasks)?)?;
            list.CommitList()
        })();
        CoUninitialize();
        written
    }
}
