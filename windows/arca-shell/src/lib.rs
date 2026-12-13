use std::ffi::{c_void, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::{ReleaseStgMedium, CF_HDROP};
use windows::Win32::System::Registry::HKEY;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, DrawIconEx, GetForegroundWindow,
    GetWindowThreadProcessId, InsertMenuItemW, DI_FLAGS, DI_MASK, DI_NORMAL, HICON, HMENU,
    MENUITEMINFOW, MF_SEPARATOR, MF_STRING, MIIM_BITMAP, MIIM_STRING, MIIM_SUBMENU, SM_CXSMICON,
};

const CLSID_ARCA: GUID = GUID::from_u128(0xe075ad96_f5bd_4bff_8c33_a29d05352efa);
const CLSID_ARCA_CLASSIC: GUID = GUID::from_u128(0xb528a7f3_c889_4c98_b052_5d7f7f778e14);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Open,
    ExtractHere,
    ExtractToFolder,
    AddToArchive,
    CompressZip,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

impl Action {
    // Owned rather than a static string, because one of these has to name the
    // folder it is about to create.
    fn title(self, paths: &[PathBuf]) -> Vec<u16> {
        match self {
            Action::Open => wide("Open with Arca"),
            Action::ExtractHere => wide("Extract here"),
            // The one that opens the window to choose format, level and
            // password. The ellipsis is the usual promise that a dialog
            // follows rather than the thing happening straight away.
            Action::AddToArchive => wide("Add to archive…"),
            Action::CompressZip => wide(&format!("Add to \"{}\"", quick_output_name(paths))),
            // Saying which folder saves the user guessing, which is what
            // WinRAR does. Only with one archive selected: with several there
            // is more than one answer and the generic wording is the honest
            // one.
            Action::ExtractToFolder => match one_per_set(paths).as_slice() {
                [only] => wide(&format!("Extract to \"{}\\\"", archive_stem(only))),
                _ => wide("Extract to a new folder"),
            },
        }
    }

    fn applies_to(self, paths: &[PathBuf]) -> bool {
        match self {
            Action::AddToArchive | Action::CompressZip => !paths.is_empty(),
            _ => paths.iter().any(|p| is_archive(p)),
        }
    }
}

// Has to agree with quick_output in arca-gui, which is what actually names the
// file: this only writes the label. Same standing arrangement as archive_stem
// below.
fn quick_output_name(paths: &[PathBuf]) -> String {
    let Some(first) = paths.first() else {
        return "archive.zip".into();
    };
    let stem = if paths.len() == 1 {
        let name = first
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into());
        // A folder keeps its whole name, a file drops its extension. Telling
        // them apart asks the filesystem for the attributes and nothing else:
        // no file is opened here either.
        if first.is_dir() {
            name
        } else {
            std::path::Path::new(&name)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or(name)
        }
    } else {
        // Several things selected: the archive is named after the folder they
        // sit in.
        first
            .parent()
            .and_then(|d| d.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "archive".into())
    };
    format!("{stem}.zip")
}

// arca_core::Format::SUFFIXES, in the same order: the shell lives outside the
// workspace and cannot depend on it. The installer's tests read this array and
// fail when the two differ. Order matters, as there: tar.xz before xz, or the
// label for backup.tar.xz would promise a folder called backup.tar.
const SUFFIXES: [&str; 44] = [
    "zip", "7z", "tar.gz", "tgz", "gz", "tar.xz", "txz", "xz", "tar.bz2", "tbz2", "tbz", "bz2",
    "tar.zst", "tzst", "zst", "tar", "rar", "cbr", "apk", "aar", "jar", "war", "ear", "epub",
    "cbz", "xpi", "whl", "nupkg", "ipa", "iso", "cpio", "ar", "a", "deb", "udeb", "rpm", "cab",
    "lzh", "lha", "vhd", "vhdx", "vmdk", "dmg", "img",
];

// arca_core::Format::split_name, returning the stem.
fn split_name(name: &str) -> Option<&str> {
    let lower = name.to_ascii_lowercase();
    SUFFIXES.iter().find_map(|suffix| {
        let stem = lower.strip_suffix(suffix)?.strip_suffix('.')?;
        Some(&name[..stem.len()])
    })
}

// arca_core::volumes::whole_name: backup.zip for backup.zip.001. Three digits
// up to 999, then the number as it is, never zero.
fn whole(name: &str) -> &str {
    let Some((stem, suffix)) = name.rsplit_once('.') else {
        return name;
    };
    let part = (3..=5).contains(&suffix.len())
        && suffix.bytes().all(|b| b.is_ascii_digit())
        && suffix
            .parse::<u32>()
            .is_ok_and(|n| n > 0 && format!("{n:03}") == suffix);
    if part && !stem.is_empty() {
        stem
    } else {
        name
    }
}

// arca_rar::set_stem: backup for backup.partN.rar, old for old.rar and old.r00
// to old.z99. The second value tells the two namings apart, and for the newer
// one how many digits it uses.
fn rar_set(name: &str) -> Option<(&str, usize)> {
    let lower = name.to_ascii_lowercase();
    if let Some(stem) = lower.strip_suffix(".rar") {
        if let Some((prefix, digits)) = stem.rsplit_once(".part") {
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                return Some((&name[..prefix.len()], digits.len()));
            }
        }
        return Some((&name[..stem.len()], 0));
    }
    let (stem, ext) = lower.rsplit_once('.')?;
    let ext = ext.as_bytes();
    let legacy = ext.len() == 3
        && (b'r'..=b'z').contains(&ext[0])
        && ext[1..].iter().all(u8::is_ascii_digit);
    legacy.then(|| (&name[..stem.len()], 0))
}

// Has to agree with archive_stem in arca-gui, which is what actually creates
// the folder: this only writes the label.
fn archive_stem(p: &std::path::Path) -> String {
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let name = whole(&name);
    rar_set(name)
        .map(|(stem, _)| stem)
        .or_else(|| split_name(name))
        .unwrap_or(name)
        .to_string()
}

// Every part of a split or multivolume archive selected together is one
// archive: it is extracted or opened once, not once per part, as arca-gui's
// one_per_set does.
fn one_per_set(paths: &[PathBuf]) -> Vec<&PathBuf> {
    let mut seen = std::collections::HashSet::new();
    paths
        .iter()
        .filter(|p| is_archive(p))
        .filter(|p| {
            let name = p
                .file_name()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let set = if whole(&name).len() < name.len() {
                format!("split:{}", whole(&name))
            } else if let Some((stem, digits)) = rar_set(&name) {
                format!("rar{digits}:{stem}")
            } else {
                format!("one:{name}")
            };
            let dir = p.parent().map(|d| d.to_string_lossy().to_ascii_lowercase());
            seen.insert((dir, set))
        })
        .collect()
}

// The name is all this looks at. Nothing here opens a file, let alone parses
// one: this DLL runs inside Explorer, and the only thing it is allowed to do
// with an archive is hand its path to arca.exe. Same answer as
// arca_core::Format::detect, legacy RAR volumes (.r00 to .z99) included.
fn is_archive(p: &std::path::Path) -> bool {
    let Some(name) = p.file_name().map(|s| s.to_string_lossy()) else {
        return false;
    };
    let name = whole(&name);
    split_name(name).is_some() || rar_set(name).is_some()
}

fn to_pwstr(s: PCWSTR) -> Result<PWSTR> {
    unsafe { SHStrDupW(s) }
}

fn paths_from(items: Option<&IShellItemArray>) -> Vec<PathBuf> {
    let Some(items) = items else {
        return Vec::new();
    };
    let mut v = Vec::new();
    unsafe {
        let Ok(n) = items.GetCount() else {
            return v;
        };
        for i in 0..n {
            let Ok(item) = items.GetItemAt(i) else {
                continue;
            };
            let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) else {
                continue;
            };
            if let Ok(s) = name.to_string() {
                v.push(PathBuf::from(s));
            }
            CoTaskMemFree(Some(name.0 as *const c_void));
        }
    }
    v
}

// arca-gui.exe sits next to this DLL, so the path is derived from where the DLL
// itself was loaded from rather than from the registry or the PATH.
//
// The window and not the CLI: it shows a progress bar, asks what to do when a
// file is already there, and says so when something fails. The CLI would run
// with no console window, so a failed extraction was silent.
fn exe_path() -> Result<PathBuf> {
    use windows::Win32::System::LibraryLoader::*;
    let mut buf = [0u16; 32_768];
    unsafe {
        let mut module = HMODULE::default();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(exe_path as *const u16),
            &mut module,
        )?;
        let n = GetModuleFileNameW(module, &mut buf) as usize;
        if n == 0 || n >= buf.len() {
            return Err(E_FAIL.into());
        }
        let dll = PathBuf::from(OsString::from_wide(&buf[..n]));
        Ok(dll.with_file_name("arca-gui.exe"))
    }
}

// The shell splits an icon location at its last comma, so commas inside the
// path need no quoting.
fn icon_location(file: &Path) -> Vec<u16> {
    file.as_os_str()
        .encode_wide()
        .chain(",0".encode_utf16())
        .chain(std::iter::once(0))
        .collect()
}

fn modern_icon() -> Result<PWSTR> {
    let location = icon_location(&exe_path()?);
    to_pwstr(PCWSTR(location.as_ptr()))
}

#[cfg(not(test))]
fn icon_source() -> Result<PathBuf> {
    exe_path()
}

#[cfg(test)]
fn icon_source() -> Result<PathBuf> {
    let root = std::env::var_os("SystemRoot").ok_or_else(|| Error::from(E_FAIL))?;
    Ok(PathBuf::from(root).join(r"System32\shell32.dll"))
}

fn small_icon_size() -> i32 {
    unsafe {
        let mut dpi = 0;
        let window = GetForegroundWindow();
        if !window.0.is_null() {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            if process == GetCurrentProcessId() {
                dpi = GetDpiForWindow(window);
            }
        }
        if dpi == 0 {
            dpi = GetDpiForSystem();
        }
        let size = GetSystemMetricsForDpi(SM_CXSMICON, if dpi == 0 { 96 } else { dpi });
        if size > 0 {
            size
        } else {
            16
        }
    }
}

// A menu only borrows the bitmap of an item: DestroyMenu leaves it alone, and
// a menu built by an earlier QueryContextMenu may still be on screen after the
// object that built it is gone. So the bitmaps are made once per size and never
// deleted; DllCanUnloadNow keeps this DLL, and with it this cache, for the life
// of the process, and the number of entries is bounded by the DPIs in use.
static MENU_BITMAPS: Mutex<Vec<(i32, usize)>> = Mutex::new(Vec::new());

fn cached_menu_bitmap(size: i32) -> Option<HBITMAP> {
    let mut cache = MENU_BITMAPS.lock().ok()?;
    if let Some(&(_, bitmap)) = cache.iter().find(|(s, _)| *s == size) {
        return Some(HBITMAP(bitmap as *mut c_void));
    }
    let bitmap = menu_bitmap(&icon_source().ok()?, size)?;
    cache.push((size, bitmap.0 as usize));
    Some(bitmap)
}

fn menu_bitmap(source: &Path, size: i32) -> Option<HBITMAP> {
    let file: Vec<u16> = source
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let wanted = (size as u32 & 0xFFFF) * 0x1_0001;
    let mut icon = HICON::default();
    unsafe {
        let found = SHDefExtractIconW(PCWSTR(file.as_ptr()), 0, 0, Some(&mut icon), None, wanted);
        if found != S_OK || icon.0.is_null() {
            return None;
        }
        let bitmap = icon_to_pargb(icon, size);
        let _ = DestroyIcon(icon);
        bitmap
    }
}

// A 32bpp top-down DIB section, deleted on drop unless handed over.
struct Dib {
    bitmap: HBITMAP,
    bits: *mut u32,
    len: usize,
}

impl Dib {
    fn new(size: i32, fill: u32) -> Option<Dib> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = unsafe {
            CreateDIBSection(HDC::default(), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?
        };
        let mut dib = Dib {
            bitmap,
            bits: bits as *mut u32,
            len: (size * size) as usize,
        };
        if dib.bits.is_null() {
            return None;
        }
        dib.pixels().fill(fill);
        Some(dib)
    }

    // The bits belong to the bitmap, which this value keeps alive, and
    // nothing draws into it while the slice is borrowed: draw flushes
    // GDI before returning.
    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.len) }
    }

    fn into_bitmap(self) -> HBITMAP {
        std::mem::ManuallyDrop::new(self).bitmap
    }

    fn draw(&mut self, icon: HICON, size: i32, how: DI_FLAGS) -> bool {
        unsafe {
            let dc = CreateCompatibleDC(HDC::default());
            if dc.0.is_null() {
                return false;
            }
            let previous = SelectObject(dc, self.bitmap);
            let drawn = DrawIconEx(dc, 0, 0, icon, size, size, 0, None, how).is_ok();
            SelectObject(dc, previous);
            let _ = DeleteDC(dc);
            let _ = GdiFlush();
            drawn
        }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.bitmap);
        }
    }
}

// Menus with visual styles want a 32bpp top-down premultiplied ARGB bitmap.
// DrawIconEx onto transparent black produces exactly that for an icon with an
// alpha channel; one without leaves alpha at zero, so the mask decides.
fn icon_to_pargb(icon: HICON, size: i32) -> Option<HBITMAP> {
    let mut image = Dib::new(size, 0)?;
    if !image.draw(icon, size, DI_NORMAL) {
        return None;
    }
    if image.pixels().iter().all(|p| p >> 24 == 0) {
        let mut mask = Dib::new(size, 0x00FF_FFFF)?;
        if !mask.draw(icon, size, DI_MASK) {
            return None;
        }
        for (p, m) in image.pixels().iter_mut().zip(mask.pixels().iter()) {
            *p = if m & 0x00FF_FFFF == 0 {
                *p | 0xFF00_0000
            } else {
                0
            };
        }
    }
    Some(image.into_bitmap())
}

// Explorer is waiting on this thread. Spawning the work elsewhere keeps the
// menu from freezing if starting the process takes a moment.
fn launch(action: Action, paths: &[PathBuf]) -> Result<()> {
    let copy: Vec<PathBuf> = paths.to_vec();
    std::thread::spawn(move || {
        let _ = run(action, &copy);
    });
    Ok(())
}

// One process for the whole selection rather than one per file, which is what
// the CLI needed. Requirement R5 gives this 16 ms and a CreateProcess costs
// around 5, so four selected archives used to be most of the budget.
fn run(action: Action, paths: &[PathBuf]) -> Result<()> {
    // Opening is the one case that wants a window per archive, because each is
    // a separate thing to look at. The rest hand the whole selection to one
    // process on purpose.
    if action == Action::Open {
        for p in one_per_set(paths) {
            std::process::Command::new(exe_path()?)
                .arg(p)
                .spawn()
                .map_err(|_| Error::from(E_FAIL))?;
        }
        return Ok(());
    }

    let mut cmd = std::process::Command::new(exe_path()?);
    match action {
        Action::Open => unreachable!("handled above"),
        Action::ExtractHere => {
            cmd.arg("--extract-here");
            for p in one_per_set(paths) {
                cmd.arg(p);
            }
        }
        Action::ExtractToFolder => {
            cmd.arg("--extract-to-folder");
            for p in one_per_set(paths) {
                cmd.arg(p);
            }
        }
        Action::AddToArchive => {
            cmd.arg("--add");
            for p in paths {
                cmd.arg(p);
            }
        }
        Action::CompressZip => {
            cmd.arg("--add-quick");
            for p in paths {
                cmd.arg(p);
            }
        }
    }
    cmd.spawn().map_err(|_| Error::from(E_FAIL))?;
    Ok(())
}

#[implement(IExplorerCommand)]
struct Item(Action);

impl IExplorerCommand_Impl for Item_Impl {
    fn GetTitle(&self, items: Option<&IShellItemArray>) -> Result<PWSTR> {
        let text = self.0.title(&paths_from(items));
        to_pwstr(PCWSTR(text.as_ptr()))
    }

    fn GetIcon(&self, _items: Option<&IShellItemArray>) -> Result<PWSTR> {
        modern_icon()
    }

    fn GetToolTip(&self, _items: Option<&IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(GUID::zeroed())
    }

    fn GetState(&self, items: Option<&IShellItemArray>, _hide: BOOL) -> Result<u32> {
        let paths = paths_from(items);
        Ok(if self.0.applies_to(&paths) {
            ECS_ENABLED.0 as u32
        } else {
            ECS_HIDDEN.0 as u32
        })
    }

    fn Invoke(&self, items: Option<&IShellItemArray>, _ctx: Option<&IBindCtx>) -> Result<()> {
        let paths = paths_from(items);
        if paths.is_empty() {
            return Ok(());
        }
        launch(self.0, &paths)
    }

    fn GetFlags(&self) -> Result<u32> {
        // Opening is a different kind of act from the four that change
        // something on disk, so it gets a line under it. WinRAR separates the
        // same one.
        if self.0 == Action::Open {
            return Ok(ECF_SEPARATORAFTER.0 as u32);
        }
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IExplorerCommand)]
struct Root;

impl IExplorerCommand_Impl for Root_Impl {
    fn GetTitle(&self, _items: Option<&IShellItemArray>) -> Result<PWSTR> {
        to_pwstr(w!("Arca"))
    }

    fn GetIcon(&self, _items: Option<&IShellItemArray>) -> Result<PWSTR> {
        modern_icon()
    }

    fn GetToolTip(&self, _items: Option<&IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(GUID::zeroed())
    }

    fn GetState(&self, items: Option<&IShellItemArray>, _hide: BOOL) -> Result<u32> {
        let paths = paths_from(items);
        Ok(if paths.is_empty() {
            ECS_HIDDEN.0 as u32
        } else {
            ECS_ENABLED.0 as u32
        })
    }

    fn Invoke(&self, _items: Option<&IShellItemArray>, _ctx: Option<&IBindCtx>) -> Result<()> {
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_HASSUBCOMMANDS.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        let children: Vec<IExplorerCommand> = vec![
            Item(Action::Open).into(),
            Item(Action::ExtractHere).into(),
            Item(Action::ExtractToFolder).into(),
            Item(Action::AddToArchive).into(),
            Item(Action::CompressZip).into(),
        ];
        Ok(Enumerator::new(children).into())
    }
}

#[implement(IEnumExplorerCommand)]
struct Enumerator {
    items: Vec<IExplorerCommand>,
    pos: std::cell::Cell<usize>,
}

impl Enumerator {
    fn new(items: Vec<IExplorerCommand>) -> Self {
        Enumerator {
            items,
            pos: std::cell::Cell::new(0),
        }
    }
}

impl IEnumExplorerCommand_Impl for Enumerator_Impl {
    fn Next(
        &self,
        wanted: u32,
        out: *mut Option<IExplorerCommand>,
        delivered: *mut u32,
    ) -> HRESULT {
        let mut n = 0u32;
        unsafe {
            while n < wanted && self.pos.get() < self.items.len() {
                let item = self.items[self.pos.get()].clone();
                *out.add(n as usize) = Some(item);
                self.pos.set(self.pos.get() + 1);
                n += 1;
            }
            if !delivered.is_null() {
                *delivered = n;
            }
        }
        if n == wanted {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn Skip(&self, count: u32) -> Result<()> {
        self.pos
            .set((self.pos.get() + count as usize).min(self.items.len()));
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        self.pos.set(0);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        let copy = Enumerator::new(self.items.clone());
        copy.pos.set(self.pos.get());
        Ok(copy.into())
    }
}

fn applicable_actions(paths: &[PathBuf]) -> Vec<Action> {
    [
        Action::Open,
        Action::ExtractHere,
        Action::ExtractToFolder,
        Action::AddToArchive,
        Action::CompressZip,
    ]
    .into_iter()
    .filter(|a| a.applies_to(paths))
    .collect()
}

#[implement(IShellExtInit, IContextMenu)]
struct ClassicMenu {
    paths: std::cell::RefCell<Vec<PathBuf>>,
}

impl ClassicMenu {
    fn new() -> Self {
        ClassicMenu {
            paths: std::cell::RefCell::new(Vec::new()),
        }
    }
}

impl IShellExtInit_Impl for ClassicMenu_Impl {
    fn Initialize(
        &self,
        _folder: *const ITEMIDLIST,
        data: Option<&IDataObject>,
        _key: HKEY,
    ) -> Result<()> {
        let Some(data) = data else {
            return Err(E_INVALIDARG.into());
        };
        let format = FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        unsafe {
            let mut medium = data.GetData(&format)?;
            let drop = HDROP(medium.u.hGlobal.0);
            let count = DragQueryFileW(drop, u32::MAX, None);
            let mut v = Vec::with_capacity(count as usize);
            for i in 0..count {
                let len = DragQueryFileW(drop, i, None) as usize;
                if len == 0 {
                    continue;
                }
                let mut buf = vec![0u16; len + 1];
                let written = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
                if written > 0 && written <= buf.len() {
                    v.push(PathBuf::from(String::from_utf16_lossy(&buf[..written])));
                }
            }
            ReleaseStgMedium(&mut medium);
            *self.paths.borrow_mut() = v;
        }
        Ok(())
    }
}

impl IContextMenu_Impl for ClassicMenu_Impl {
    fn QueryContextMenu(
        &self,
        menu: HMENU,
        position: u32,
        first_id: u32,
        last_id: u32,
        flags: u32,
    ) -> Result<()> {
        if flags & CMF_DEFAULTONLY != 0 {
            return Ok(());
        }
        let paths = self.paths.borrow();
        let actions = applicable_actions(&paths);
        if actions.is_empty() {
            return Ok(());
        }
        if first_id.saturating_add(actions.len() as u32) > last_id {
            return Ok(());
        }
        unsafe {
            let submenu = CreatePopupMenu()?;
            for (i, a) in actions.iter().enumerate() {
                let text = a.title(&paths);
                AppendMenuW(
                    submenu,
                    MF_STRING,
                    (first_id + i as u32) as usize,
                    PCWSTR(text.as_ptr()),
                )?;
                // The line goes after Open, and carries no command id of its
                // own: InvokeCommand indexes into the actions, and a separator
                // that took an id would shift every one of them by one.
                if *a == Action::Open {
                    AppendMenuW(submenu, MF_SEPARATOR, 0, PCWSTR::null())?;
                }
            }
            let mut root = MENUITEMINFOW {
                cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_SUBMENU | MIIM_STRING,
                hSubMenu: submenu,
                dwTypeData: PWSTR(w!("Arca").as_ptr() as *mut u16),
                ..Default::default()
            };
            if let Some(icon) = cached_menu_bitmap(small_icon_size()) {
                root.fMask |= MIIM_BITMAP;
                root.hbmpItem = icon;
            }
            if let Err(e) = InsertMenuItemW(menu, position, true, &root) {
                let _ = DestroyMenu(submenu);
                return Err(e);
            }
        }
        // Not a failure. QueryContextMenu returns how many items it added
        // inside the HRESULT itself, and in this crate the trait returns
        // Result<()>, so the count can only leave through the Err side.
        Err(Error::from(HRESULT(actions.len() as i32)))
    }

    fn InvokeCommand(&self, info: *const CMINVOKECOMMANDINFO) -> Result<()> {
        if info.is_null() {
            return Err(E_INVALIDARG.into());
        }
        let verb = unsafe { (*info).lpVerb.0 } as usize;
        if verb >> 16 != 0 {
            return Err(E_INVALIDARG.into());
        }
        let paths = self.paths.borrow();
        let actions = applicable_actions(&paths);
        let Some(action) = actions.get(verb & 0xFFFF) else {
            return Err(E_INVALIDARG.into());
        };
        launch(*action, &paths)
    }

    fn GetCommandString(
        &self,
        _id: usize,
        _kind: u32,
        _reserved: *const u32,
        _name: PSTR,
        _max: u32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

// One factory serves both class IDs: `true` for the classic menu, `false` for
// the modern one.
#[implement(IClassFactory)]
struct Factory(bool);

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Option<&IUnknown>,
        iid: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        if object.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe {
            *object = std::ptr::null_mut();
            if self.0 {
                let classic: IUnknown = ClassicMenu::new().into();
                classic.query(iid, object).ok()
            } else {
                let root: IExplorerCommand = Root.into();
                root.query(iid, object).ok()
            }
        }
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

// Clippy wants a function that dereferences raw pointers to be `unsafe fn`. It
// cannot be: this is a COM entry point and its signature is fixed by the ABI
// Explorer calls it through. The three pointers are null-checked first.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
#[no_mangle]
pub extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    if clsid.is_null() || iid.is_null() || object.is_null() {
        return E_POINTER;
    }
    unsafe {
        *object = std::ptr::null_mut();
        let classic = match *clsid {
            c if c == CLSID_ARCA => false,
            c if c == CLSID_ARCA_CLASSIC => true,
            _ => return CLASS_E_CLASSNOTAVAILABLE,
        };
        let factory: IClassFactory = Factory(classic).into();
        factory.query(iid, object)
    }
}

// Explorer keeps this DLL loaded for the life of the process on purpose.
// Saying it can be unloaded invites Explorer to drop it while a menu is still
// on screen, and the crash that follows is Explorer's, not ours.
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(a: Action, paths: &[&str]) -> String {
        let owned: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let w = a.title(&owned);
        String::from_utf16_lossy(&w[..w.len() - 1])
    }

    // The label promises a folder name and arca-gui is what creates it. If
    // these two ever disagree the menu lies about where the files went, so the
    // cases the GUI's archive_stem handles are pinned here as well.
    #[test]
    fn the_folder_in_the_label_is_the_one_that_gets_created() {
        for (file, folder) in [
            (r"C:\x\game.zip", "game"),
            (r"C:\x\game.7z", "game"),
            (r"C:\x\UPPER.7Z", "UPPER"),
            (r"C:\x\backup.tar.gz", "backup"),
            (r"C:\x\backup.tgz", "backup"),
            (r"C:\x\plain.tar", "plain"),
            (r"C:\x\UPPER.ZIP", "UPPER"),
            (r"C:\x\dots.in.name.zip", "dots.in.name"),
            (r"C:\x\backup.tar.xz", "backup"),
            (r"C:\x\notes.txt.xz", "notes.txt"),
            (r"C:\x\backup.TBZ2", "backup"),
            (r"C:\x\notes.txt.bz2", "notes.txt"),
            (r"C:\x\access.log.gz", "access.log"),
            (r"C:\x\backup.tar.zst", "backup"),
            (r"C:\x\backup.tzst", "backup"),
            (r"C:\x\notes.txt.ZST", "notes.txt"),
            (r"C:\x\backup.part1.rar", "backup"),
            (r"C:\x\backup.part2.rar", "backup"),
            (r"C:\x\old.r00", "old"),
            (r"C:\x\backup.zip.001", "backup"),
            (r"C:\x\backup.tar.gz.002", "backup"),
            (r"C:\x\comic.CBR", "comic"),
            (r"C:\x\My.Book.EPUB", "My.Book"),
            (r"C:\x\app-release.apk", "app-release"),
            (
                r"C:\x\ubuntu-24.04-desktop-amd64.iso",
                "ubuntu-24.04-desktop-amd64",
            ),
        ] {
            assert_eq!(archive_stem(std::path::Path::new(file)), folder, "{file}");
            assert_eq!(
                text(Action::ExtractToFolder, &[file]),
                format!("Extract to \"{folder}\\\"")
            );
        }
    }

    // The quick entry promises a file name and arca-gui is what picks it, the
    // same standing arrangement as the folder above.
    #[test]
    fn the_file_in_the_quick_label_is_the_one_that_gets_made() {
        // Nothing at these paths, so they count as files: extension dropped.
        assert_eq!(
            quick_output_name(&[PathBuf::from(r"C:\x\notes.txt")]),
            "notes.zip"
        );
        assert_eq!(
            quick_output_name(&[PathBuf::from(r"C:\x\a.b.c.txt")]),
            "a.b.c.zip"
        );
        assert_eq!(
            text(Action::CompressZip, &[r"C:\x\notes.txt"]),
            "Add to \"notes.zip\""
        );

        // A real folder keeps its whole name, dots included, which is the case
        // that made this worth pinning down.
        let dir = std::env::temp_dir().join("arca test folder.com");
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            quick_output_name(std::slice::from_ref(&dir)),
            "arca test folder.com.zip"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn several_things_are_named_after_the_folder_holding_them() {
        let two = [
            PathBuf::from(r"C:\projects\one.txt"),
            PathBuf::from(r"C:\projects\two.txt"),
        ];
        assert_eq!(quick_output_name(&two), "projects.zip");
    }

    #[test]
    fn several_archives_get_the_generic_wording() {
        let two = [r"C:\x\one.zip", r"C:\x\two.zip"];
        assert_eq!(
            text(Action::ExtractToFolder, &two),
            "Extract to a new folder"
        );
    }

    // A folder alongside the archive must not change the label: only archives
    // are going to be extracted.
    #[test]
    fn a_folder_in_the_selection_is_not_counted() {
        let mixed = [r"C:\x\game.zip", r"C:\x\some folder"];
        assert_eq!(
            text(Action::ExtractToFolder, &mixed),
            "Extract to \"game\\\""
        );
    }

    #[test]
    fn the_other_titles_do_not_depend_on_the_selection() {
        let one = [r"C:\x\game.zip"];
        assert_eq!(text(Action::Open, &one), "Open with Arca");
        assert_eq!(text(Action::ExtractHere, &one), "Extract here");
        assert_eq!(text(Action::AddToArchive, &one), "Add to archive…");
    }

    #[test]
    fn opening_and_extracting_are_offered_only_for_archives() {
        let folder = [PathBuf::from(r"C:\x\some folder")];
        assert!(!Action::Open.applies_to(&folder));
        assert!(!Action::ExtractHere.applies_to(&folder));
        assert!(!Action::ExtractToFolder.applies_to(&folder));
        // Adding is what makes sense for anything at all.
        assert!(Action::AddToArchive.applies_to(&folder));
        assert!(Action::CompressZip.applies_to(&folder));
        assert_eq!(
            applicable_actions(&folder),
            vec![Action::AddToArchive, Action::CompressZip]
        );
    }

    #[test]
    fn an_archive_gets_them_all_with_open_first() {
        let zip = [PathBuf::from(r"C:\x\game.zip")];
        assert_eq!(
            applicable_actions(&zip),
            vec![
                Action::Open,
                Action::ExtractHere,
                Action::ExtractToFolder,
                Action::AddToArchive,
                Action::CompressZip
            ]
        );
    }

    #[test]
    fn sevenz_offers_read_actions_and_creates_new_archives() {
        let archive = [PathBuf::from(r"C:\x\backup.7Z")];
        assert_eq!(
            applicable_actions(&archive),
            vec![
                Action::Open,
                Action::ExtractHere,
                Action::ExtractToFolder,
                Action::AddToArchive,
                Action::CompressZip
            ]
        );
        assert_eq!(quick_output_name(&archive), "backup.zip");
    }

    #[test]
    fn the_parts_of_one_set_are_one_archive() {
        let set = [
            r"C:\x\t.part1.rar",
            r"C:\x\t.part2.rar",
            r"C:\x\T.PART3.RAR",
        ];
        assert_eq!(text(Action::ExtractToFolder, &set), "Extract to \"t\\\"");
        let owned: Vec<PathBuf> = set.iter().map(PathBuf::from).collect();
        assert_eq!(one_per_set(&owned), [&owned[0]]);

        let mixed: Vec<PathBuf> = [
            r"C:\x\a.zip.001",
            r"C:\x\a.zip.002",
            r"C:\x\old.rar",
            r"C:\x\old.r00",
            r"C:\x\t.part1.rar",
            r"C:\x\notes.txt",
            r"C:\y\a.zip.003",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        assert_eq!(
            one_per_set(&mixed),
            [&mixed[0], &mixed[2], &mixed[4], &mixed[6]]
        );
        assert_eq!(
            text(Action::ExtractToFolder, &[r"C:\x\a.zip.001", r"C:\x\b.zip"]),
            "Extract to a new folder"
        );
    }

    #[test]
    fn every_format_arca_reads_gets_the_archive_actions() {
        for name in [
            "a.zip",
            "a.7z",
            "a.tar",
            "a.tgz",
            "a.tar.gz",
            "a.txz",
            "a.xz",
            "a.tbz",
            "a.bz2",
            "a.tzst",
            "a.zst",
            "a.gz",
            "a.txt.gz",
            "a.RAR",
            "a.r00",
            "a.z99",
            "a.cbr",
            "a.jar",
            "a.epub",
            "a.iso",
            "a.zip.001",
            "a.7z.002",
            "a.tar.gz.003",
            "a.zip.1000",
        ] {
            assert!(is_archive(std::path::Path::new(name)), "{name}");
        }
        for name in [
            "a.txt",
            "a.r0",
            "a.rev",
            "zip",
            "a.q00",
            "movie.mkv.001",
            "a.zip.000",
            "a.zip.01",
            ".001",
        ] {
            assert!(!is_archive(std::path::Path::new(name)), "{name}");
        }
    }

    #[test]
    fn the_icon_location_survives_commas_and_accents() {
        for path in [
            r"C:\Program Files\Arca\arca-gui.exe",
            r"C:\a,b ñ\Ünïcode, 1\arca-gui.exe",
            r"D:\año,2026\日本\arca-gui.exe",
        ] {
            let mut location = icon_location(std::path::Path::new(path));
            let index = unsafe { PathParseIconLocationW(PWSTR(location.as_mut_ptr())) };
            let end = location.iter().position(|&c| c == 0).unwrap();
            assert_eq!(index, 0, "{path}");
            assert_eq!(String::from_utf16(&location[..end]).unwrap(), path);
        }
    }

    mod classic_menu_icon {
        use super::super::*;
        use std::cell::RefCell;
        use windows::Win32::Graphics::Gdi::{CreateBitmap, GetObjectW, DIBSECTION};
        use windows::Win32::System::Threading::{
            GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateIconIndirect, GetMenuItemCount, GetMenuItemInfoW, ICONINFO, MFT_SEPARATOR,
            MIIM_FTYPE, MIIM_ID,
        };

        fn classic(paths: &[&str]) -> IContextMenu {
            ClassicMenu {
                paths: RefCell::new(paths.iter().map(PathBuf::from).collect()),
            }
            .into()
        }

        // Straight through the vtable: the wrapper calls .ok() on the
        // HRESULT, and the item count it carries would be lost.
        fn query(menu: &IContextMenu, target: HMENU, first_id: u32) -> HRESULT {
            unsafe {
                (Interface::vtable(menu).QueryContextMenu)(
                    Interface::as_raw(menu),
                    target,
                    0,
                    first_id,
                    0x7FFF,
                    CMF_NORMAL,
                )
            }
        }

        fn item(menu: HMENU, at: u32) -> MENUITEMINFOW {
            let mut info = MENUITEMINFOW {
                cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_BITMAP | MIIM_SUBMENU | MIIM_ID | MIIM_FTYPE,
                ..Default::default()
            };
            unsafe { GetMenuItemInfoW(menu, at, true, &mut info).unwrap() };
            info
        }

        fn pixels(bitmap: HBITMAP, size: i32) -> Vec<u32> {
            let mut section = DIBSECTION::default();
            let len = std::mem::size_of::<DIBSECTION>() as i32;
            unsafe {
                let got = GetObjectW(
                    bitmap,
                    len,
                    Some(&mut section as *mut DIBSECTION as *mut c_void),
                );
                assert_eq!(got, len);
                assert_eq!(section.dsBm.bmWidth, size);
                assert_eq!(section.dsBm.bmHeight, size);
                assert_eq!(section.dsBm.bmBitsPixel, 32);
                std::slice::from_raw_parts(
                    section.dsBm.bmBits as *const u32,
                    (size * size) as usize,
                )
                .to_vec()
            }
        }

        fn gui_objects() -> (u32, u32) {
            unsafe {
                let me = GetCurrentProcess();
                (
                    GetGuiResources(me, GR_GDIOBJECTS),
                    GetGuiResources(me, GR_USEROBJECTS),
                )
            }
        }

        // Red on the left half, transparent on the right, and no alpha
        // channel: the kind of icon only the mask can describe.
        fn icon_without_alpha() -> HICON {
            let colour = vec![0x00FF_0000u32; 16 * 16];
            let mask: Vec<u8> = (0..16).flat_map(|_| [0x00u8, 0xFF]).collect();
            unsafe {
                let colour = CreateBitmap(16, 16, 1, 32, Some(colour.as_ptr() as *const c_void));
                let mask = CreateBitmap(16, 16, 1, 1, Some(mask.as_ptr() as *const c_void));
                let icon = CreateIconIndirect(&ICONINFO {
                    fIcon: TRUE,
                    xHotspot: 0,
                    yHotspot: 0,
                    hbmMask: mask,
                    hbmColor: colour,
                })
                .unwrap();
                let _ = DeleteObject(colour);
                let _ = DeleteObject(mask);
                icon
            }
        }

        // All in one test: GDI and USER counters are per process, and tests
        // in other threads would move them.
        #[test]
        fn the_root_item_gets_the_icon_and_nothing_leaks() {
            let source = icon_source().unwrap();

            for size in [16, 20, 24, 32, 48] {
                let bitmap = menu_bitmap(&source, size).expect("shell32 has icon 0");
                let px = pixels(bitmap, size);
                let alpha: Vec<u32> = px.iter().map(|p| p >> 24).collect();
                assert!(alpha.contains(&0), "{size}: some of it is transparent");
                assert!(alpha.contains(&0xFF), "{size}: some of it is opaque");
                for p in px {
                    let a = p >> 24;
                    let premultiplied = [16, 8, 0].iter().all(|shift| (p >> shift) & 0xFF <= a);
                    assert!(premultiplied, "{size}: {p:#010x} is not premultiplied");
                }
                unsafe {
                    let _ = DeleteObject(bitmap);
                }
            }

            let icon = icon_without_alpha();
            let bitmap = icon_to_pargb(icon, 16).unwrap();
            let px = pixels(bitmap, 16);
            assert_eq!(px[0], 0xFFFF_0000);
            assert_eq!(px[15], 0);
            unsafe {
                let _ = DeleteObject(bitmap);
                let _ = DestroyIcon(icon);
            }

            let missing = std::path::Path::new(r"C:\nowhere\arca-gui.exe");
            assert!(menu_bitmap(missing, 16).is_none());
            let no_icons = std::env::current_exe().unwrap();
            assert!(menu_bitmap(&no_icons, 16).is_none());

            let menu = classic(&[r"C:\x\game.zip"]);
            unsafe {
                let target = CreatePopupMenu().unwrap();
                let started = std::time::Instant::now();
                assert_eq!(query(&menu, target, 100).0, 5);
                eprintln!("first QueryContextMenu: {:?}", started.elapsed());
                assert_eq!(GetMenuItemCount(target), 1);
                let root = item(target, 0);
                assert!(!root.hbmpItem.0.is_null());
                assert!(!root.hSubMenu.0.is_null());
                assert!(!(100..105).contains(&root.wID));

                let sub = root.hSubMenu;
                assert_eq!(GetMenuItemCount(sub), 6);
                assert_eq!(item(sub, 0).wID, 100);
                let line = item(sub, 1);
                assert!(line.fType.0 & MFT_SEPARATOR.0 != 0);
                assert_eq!(line.wID, 0);
                for (at, id) in [(2, 101), (3, 102), (4, 103), (5, 104)] {
                    assert_eq!(item(sub, at).wID, id);
                    assert!(item(sub, at).hbmpItem.0.is_null());
                }
                DestroyMenu(target).unwrap();

                let target = CreatePopupMenu().unwrap();
                assert_eq!(query(&classic(&[r"C:\x\notes.txt"]), target, 1).0, 2);
                assert!(!item(target, 0).hbmpItem.0.is_null());
                DestroyMenu(target).unwrap();
            }

            let before = gui_objects();
            let started = std::time::Instant::now();
            for _ in 0..200 {
                let menu = classic(&[r"C:\x\game.zip"]);
                unsafe {
                    for _ in 0..2 {
                        let target = CreatePopupMenu().unwrap();
                        assert_eq!(query(&menu, target, 1).0, 5);
                        DestroyMenu(target).unwrap();
                    }
                }
            }
            let per_call = started.elapsed() / 400;
            for _ in 0..200 {
                let bitmap = menu_bitmap(&source, 16).unwrap();
                let icon = icon_without_alpha();
                let converted = icon_to_pargb(icon, 16).unwrap();
                unsafe {
                    let _ = DeleteObject(bitmap);
                    let _ = DeleteObject(converted);
                    let _ = DestroyIcon(icon);
                }
                assert!(menu_bitmap(missing, 16).is_none());
            }
            let after = gui_objects();
            assert!(after.0 <= before.0 + 4, "GDI {before:?} -> {after:?}");
            assert!(after.1 <= before.1 + 4, "USER {before:?} -> {after:?}");
            assert!(
                per_call < std::time::Duration::from_millis(16),
                "{per_call:?}"
            );
        }
    }

    #[test]
    fn a_name_that_is_not_utf8_friendly_does_not_panic() {
        for name in ["", ".zip", "ñ.zip", "a b.tar.gz", "…zip", "x.ZIP.zip"] {
            let p = format!(r"C:\x\{name}");
            let _ = archive_stem(std::path::Path::new(&p));
            let _ = text(Action::ExtractToFolder, &[&p]);
        }
    }
}
