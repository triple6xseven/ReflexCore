use super::*;
use ::windows::core::{Interface, PCWSTR};
use ::windows::Win32::{
    Foundation::HWND,
    System::{
        Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IServiceProvider,
            CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED,
        },
        Variant::VARIANT,
    },
    UI::{
        Shell::{
            Common::ITEMIDLIST, IFolderView2, IPersistFolder2, IShellBrowser, IShellItem,
            IShellWindows, IWebBrowserApp, SHCreateItemFromIDList, SHOpenFolderAndSelectItems,
            SHParseDisplayName, SID_STopLevelBrowser, ShellWindows, SIGDN_FILESYSPATH,
        },
        WindowsAndMessaging::{
            GetClassNameW, GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId, IsChild,
            IsWindowVisible,
        },
    },
};
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};

const OBSERVE_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reveal {
    scope: i64,
    generation: i64,
    root: String,
    scanned_utc_ms: i64,
    id: i64,
    path: String,
    file_id: String,
    volume_id: String,
}

struct Apartment;

impl Apartment {
    fn enter() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct ShellAllocation<T>(*mut T);

impl<T> Drop for ShellAllocation<T> {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}

fn filesystem_path(item: &IShellItem) -> Option<PathBuf> {
    let path = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH).ok()? };
    let _memory = ShellAllocation(path.0);
    if path.0.is_null() {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(unsafe {
        path.as_wide()
    })))
}

fn foreground_explorer() -> Option<HWND> {
    let hwnd = unsafe { GetForegroundWindow() };
    let shell = unsafe { GetShellWindow() };
    let mut foreground_pid = 0;
    let mut shell_pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut foreground_pid));
        GetWindowThreadProcessId(shell, Some(&mut shell_pid));
    }
    if foreground_pid == 0 || foreground_pid != shell_pid {
        return None;
    }
    let mut class = [0; 32];
    let len = unsafe { GetClassNameW(hwnd, &mut class) };
    if len <= 0 || String::from_utf16_lossy(&class[..len as usize]) != "CabinetWClass" {
        return None;
    }
    Some(hwnd)
}

fn visible_view(browser: &IShellBrowser, hwnd: HWND) -> Option<(HWND, IFolderView2)> {
    let view = unsafe { browser.QueryActiveShellView().ok()? };
    let view_hwnd = unsafe { view.GetWindow().ok()? };
    if !unsafe { IsChild(hwnd, view_hwnd).as_bool() && IsWindowVisible(view_hwnd).as_bool() } {
        return None;
    }
    Some((view_hwnd, view.cast().ok()?))
}

fn selected_target(shell: &IShellWindows, target: &PinnedEntry) -> Option<()> {
    let hwnd = foreground_explorer()?;
    let count = unsafe { shell.Count().ok()? };
    if !(1..=64).contains(&count) {
        return None;
    }
    let mut active = None;
    for index in 0..count {
        let Some(window) = (unsafe { shell.Item(&VARIANT::from(index)).ok() }) else {
            continue;
        };
        let Ok(front) = window.cast::<IWebBrowserApp>() else {
            continue;
        };
        if unsafe { front.HWND().ok().map(|value| value.0) } != Some(hwnd.0 as isize) {
            continue;
        }
        let Ok(service) = window.cast::<IServiceProvider>() else {
            continue;
        };
        let Some(browser) = (unsafe {
            service
                .QueryService::<IShellBrowser>(&SID_STopLevelBrowser)
                .ok()
        }) else {
            continue;
        };
        let Some((view_hwnd, view)) = visible_view(&browser, hwnd) else {
            continue;
        };
        match active.as_ref() {
            Some((previous, _, _)) if previous == &view_hwnd => {}
            Some(_) => return None,
            None => active = Some((view_hwnd, browser, view)),
        }
    }
    let (view_hwnd, browser, view) = active?;
    let folder = unsafe { view.GetFolder::<IPersistFolder2>().ok()? };
    let folder_pidl = ShellAllocation(unsafe { folder.GetCurFolder().ok()? });
    if folder_pidl.0.is_null() {
        return None;
    }
    let folder_item = unsafe { SHCreateItemFromIDList::<IShellItem>(folder_pidl.0).ok()? };
    if filesystem_path(&folder_item)? != target.parent.path {
        return None;
    }
    let items = unsafe { view.GetSelection(false).ok()? };
    if unsafe { items.GetCount().ok()? } != 1 {
        return None;
    }
    let item = unsafe { items.GetItemAt(0).ok()? };
    let path = filesystem_path(&item)?;
    if path != Path::new(&target.entry.path) {
        return None;
    }
    let observed = local_files::open(&path, false, 1).ok()?;
    if local_files::file_identity(&observed).ok()?
        != local_files::file_identity(&target.file).ok()?
        || foreground_explorer()? != hwnd
        || visible_view(&browser, hwnd)?.0 != view_hwnd
    {
        return None;
    }
    Some(())
}

fn checked_scope(db: &Connection, request: &Reveal) -> Result<(Option<String>, Option<String>)> {
    let scope = load_scope(db, request.scope)?;
    if scope.generation != request.generation
        || scope.root != request.root
        || scope.scanned_utc_ms != request.scanned_utc_ms
        || scope.root_volume.is_none()
        || scope.root_file.is_none()
    {
        return Err("The selected index snapshot changed. Search again.".into());
    }
    Ok((scope.root_volume, scope.root_file))
}

fn reveal(db: &mut Connection, request: &Reveal, stop: &AtomicBool) -> Result<&'static str> {
    let deadline = Instant::now() + PREVIEW_TIMEOUT;
    check_preview(stop, deadline)?;
    let scope = checked_scope(db, request)?;
    let target = inspect_pinned(
        db,
        Inspect {
            scope: request.scope,
            generation: request.generation,
            id: request.id,
        },
        1,
    )?;
    if !target.matches_snapshot
        || target.entry.kind != "file"
        || target.entry.path != request.path
        || target.entry.file_id.as_deref() != Some(request.file_id.as_str())
        || target.entry.volume_id.as_deref() != Some(request.volume_id.as_str())
    {
        return Err(
            "The verified file changed. Search again before showing it in Explorer.".into(),
        );
    }
    let _com = Apartment::enter()?;
    let shell: IShellWindows =
        unsafe { CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)? };
    if selected_target(&shell, &target).is_some() {
        return Ok(
            if checked_scope(db, request).is_ok_and(|observed| observed == scope)
                && Instant::now() < deadline
                && !stop.load(Ordering::Acquire)
            {
                "already_selected"
            } else {
                "unconfirmed"
            },
        );
    }
    let name: Vec<_> = Path::new(&target.entry.path)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
    let parsed = unsafe { SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None) };
    let pidl = ShellAllocation(pidl);
    parsed?;
    if pidl.0.is_null() {
        return Err("The selected file is unavailable to Explorer.".into());
    }
    let shell_item: IShellItem = unsafe { SHCreateItemFromIDList(pidl.0)? };
    if filesystem_path(&shell_item).as_deref() != Some(Path::new(&target.entry.path)) {
        return Err("Explorer resolved a different path for the selected file.".into());
    }
    if checked_scope(db, request)? != scope {
        return Err("The selected index snapshot changed. Search again.".into());
    }
    check_preview(stop, deadline)?;
    // This is the single effect request. A failed call may still have
    // changed Explorer, so confirmation is independent and there is no retry.
    let _ = unsafe { SHOpenFolderAndSelectItems(pidl.0, None, 0) };
    let observe_until = deadline.min(Instant::now() + OBSERVE_TIMEOUT);
    while Instant::now() < observe_until && !stop.load(Ordering::Acquire) {
        if selected_target(&shell, &target).is_some()
            && checked_scope(db, request).is_ok_and(|observed| observed == scope)
            && Instant::now() < observe_until
            && !stop.load(Ordering::Acquire)
        {
            return Ok("selected");
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok("unconfirmed")
}

pub(super) fn run(input: &[u8]) -> Result<()> {
    let request: Reveal = decode(input)?;
    let stop = until_input_closes();
    let path = store::existing_path()?.ok_or("The selected index is unavailable.")?;
    let (_parent, _pin, mut db) = store::open_read_only(&path)?;
    let confirmation = reveal(&mut db, &request, &stop)?;
    println!(
        "{}",
        json!({
            "scope": request.scope, "generation": request.generation, "root": request.root,
            "scanned_utc_ms": request.scanned_utc_ms, "id": request.id, "path": request.path,
            "confirmation": confirmation
        })
    );
    Ok(())
}
