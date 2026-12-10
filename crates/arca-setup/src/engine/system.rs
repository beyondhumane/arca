use super::{
    associations::{file_types, remembered, skipped_text, FileType},
    encoded_command, path_with, path_without, quote_ps, Choices, GUI_EXE, MANIFEST, SHELL_DLL,
    UNINSTALLER, VERSION,
};
use std::{
    collections::BTreeSet,
    fmt::Display,
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use winreg::{enums::*, RegKey, RegValue};

type Res<T> = Result<T, String>;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CLASSIC_CLSID: &str = "{B528A7F3-C889-4C98-B052-5D7F7F778E14}";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C4E0E4A-6C0D-4C21-9E0B-2B5D0F1A9C77}_is1";
const MODERN_PACKAGE: &str = "Arca.Archivador";
const PUBLISHER: &str = "Arca Project";
const URL: &str = "https://github.com/beyondhumane/arca";
const POWERSHELL_TIMEOUT: Duration = Duration::from_secs(90);

const FILE_ASSOCIATIONS: &str = r"Software\Arca\Capabilities\FileAssociations";

pub fn ctx<E: Display>(what: impl Into<String>) -> impl FnOnce(E) -> String {
    let what = what.into();
    move |error| format!("{what}: {error}")
}

fn hkcu() -> RegKey {
    RegKey::predef(HKEY_CURRENT_USER)
}

fn set(path: &str, name: &str, value: &str) -> Res<()> {
    let (key, _) = hkcu()
        .create_subkey(path)
        .map_err(ctx(format!("registry key {path}")))?;
    key.set_value(name, &value)
        .map_err(ctx(format!("registry value {path}\\{name}")))
}

fn set_dword(path: &str, name: &str, value: u32) -> Res<()> {
    let (key, _) = hkcu()
        .create_subkey(path)
        .map_err(ctx(format!("registry key {path}")))?;
    key.set_value(name, &value)
        .map_err(ctx(format!("registry value {path}\\{name}")))
}

fn delete_tree(path: &str) -> Res<()> {
    match hkcu().delete_subkey_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("registry key {path}: {error}")),
    }
}

fn delete_value(path: &str, name: &str) -> Res<()> {
    let Ok(key) = hkcu().open_subkey_with_flags(path, KEY_WRITE) else {
        return Ok(());
    };
    match key.delete_value(name) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("registry value {path}\\{name}: {error}")),
    }
}

fn exists(path: &str) -> bool {
    hkcu().open_subkey(path).is_ok()
}

fn utf16_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn text_of(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .to_string()
}

fn env_path() -> Res<(RegKey, String)> {
    let (key, _) = hkcu()
        .create_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)
        .map_err(ctx("registry key Environment"))?;
    let current = key
        .get_raw_value("Path")
        .map(|value| text_of(&value.bytes))
        .unwrap_or_default();
    Ok((key, current))
}

fn write_env_path(key: &RegKey, text: &str) -> Res<()> {
    key.set_raw_value(
        "Path",
        &RegValue {
            bytes: utf16_bytes(text).into(),
            vtype: REG_EXPAND_SZ,
        },
    )
    .map_err(ctx("registry value Environment\\Path"))
}

pub fn add_to_path(dir: &Path) -> Res<()> {
    let (key, current) = env_path()?;
    let updated = path_with(&current, &dir.display().to_string());
    if updated == current {
        return Ok(());
    }
    write_env_path(&key, &updated)
}

pub fn remove_from_path(dir: &Path) -> Res<()> {
    let (key, current) = env_path()?;
    let updated = path_without(&current, &dir.display().to_string());
    if updated == current {
        return Ok(());
    }
    write_env_path(&key, &updated)
}

pub fn register_classic_menu(dir: &Path, kinds: &[&str]) -> Res<()> {
    let server = format!(r"Software\Classes\CLSID\{CLASSIC_CLSID}\InprocServer32");
    set(&server, "", &dir.join(SHELL_DLL).display().to_string())?;
    set(&server, "ThreadingModel", "Apartment")?;
    for kind in ["*", "Directory"] {
        let key = format!(r"Software\Classes\{kind}\shellex\ContextMenuHandlers\Arca");
        if kinds.contains(&kind) {
            set(&key, "", CLASSIC_CLSID)?;
        } else {
            delete_tree(&key)?;
        }
    }
    Ok(())
}

pub fn windows_build() -> u32 {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|key| key.get_value::<String, _>("CurrentBuildNumber"))
        .ok()
        .and_then(|build| build.trim().parse().ok())
        .unwrap_or(0)
}
pub fn unregister_classic_menu() -> Res<()> {
    for kind in ["*", "Directory"] {
        delete_tree(&format!(
            r"Software\Classes\{kind}\shellex\ContextMenuHandlers\Arca"
        ))?;
    }
    delete_tree(&format!(r"Software\Classes\CLSID\{CLASSIC_CLSID}"))
}

fn application() -> String {
    format!(r"Software\Classes\Applications\{GUI_EXE}")
}

pub fn register_associations(dir: &Path, chosen: &BTreeSet<String>) -> Res<()> {
    let exe = dir.join(GUI_EXE).display().to_string();
    let command = format!("\"{exe}\" \"%1\"");
    let application = application();
    for kind in file_types() {
        if !chosen.contains(&kind.extension) {
            unregister_type(&kind)?;
            continue;
        }
        let FileType {
            extension,
            progid,
            description,
            ..
        } = &kind;
        let class = format!(r"Software\Classes\{progid}");
        set(&class, "", description)?;
        set(&format!(r"{class}\DefaultIcon"), "", &format!("{exe},0"))?;
        set(&format!(r"{class}\shell\open\command"), "", &command)?;
        set(
            &format!(r"Software\Classes\{extension}\OpenWithProgids"),
            progid,
            "",
        )?;
        set(&format!(r"{application}\SupportedTypes"), extension, "")?;
        set(FILE_ASSOCIATIONS, extension, progid)?;
    }
    set(&application, "FriendlyAppName", "Arca")?;
    set(&format!(r"{application}\shell\open\command"), "", &command)?;
    set(r"Software\Arca\Capabilities", "ApplicationName", "Arca")?;
    set(
        r"Software\Arca\Capabilities",
        "ApplicationDescription",
        "Fast, safe archiver",
    )?;
    set(
        r"Software\RegisteredApplications",
        "Arca",
        r"Software\Arca\Capabilities",
    )?;
    if chosen.contains(".zip") {
        own_zip()
    } else {
        give_back_zip()
    }
}

/// Kept in the uninstall entry, which outlives the associations, so that an
/// update leaves out what the user left out.
const SKIPPED_TYPES: &str = "ArcaSkippedTypes";

pub fn remember_formats(chosen: &BTreeSet<String>) -> Res<()> {
    set(UNINSTALL_KEY, SKIPPED_TYPES, &skipped_text(chosen))
}

/// An archive with nothing in it: the end-of-central-directory record alone.
const EMPTY_ZIP: [u8; 22] = [
    0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

const ZIP_CLASS: &str = r"Software\Classes\.zip";
/// Where the type .zip had before Arca took it, so that uninstalling hands
/// it back. Kept outside `Software\Arca`, which is removed first.
const ZIP_BEFORE: &str = r"Software\Classes\Arca.zip.previous";

/// The Explorer's New menu has one entry per extension, named after the type
/// the extension belongs to, so Arca's entry needs `.zip` to be Arca's. Only
/// for this user: the machine-wide type, usually Windows' or another
/// archiver's, stays as it is and comes back when Arca goes.
fn own_zip() -> Res<()> {
    let current = hkcu()
        .open_subkey(ZIP_CLASS)
        .and_then(|key| key.get_value::<String, _>(""))
        .ok();
    if current.as_deref() != Some("Arca.zip") {
        delete_tree(ZIP_BEFORE)?;
        if let Some(before) = current.filter(|before| !before.is_empty()) {
            set(ZIP_BEFORE, "", &before)?;
        } else {
            set(ZIP_BEFORE, "", "")?;
        }
    }
    let name = crate::i18n::Lang::from_system().strings().zip_type;
    set(r"Software\Classes\Arca.zip", "", name)?;
    set(ZIP_CLASS, "", "Arca.zip")?;
    let (key, _) = hkcu()
        .create_subkey(format!(r"{ZIP_CLASS}\Arca.zip\ShellNew"))
        .map_err(ctx("registry key .zip\\Arca.zip\\ShellNew"))?;
    key.set_raw_value(
        "Data",
        &RegValue {
            bytes: EMPTY_ZIP.to_vec().into(),
            vtype: REG_BINARY,
        },
    )
    .map_err(ctx("registry value ShellNew\\Data"))
}

/// Hands `.zip` back to whatever had it before `own_zip`, or to the
/// machine-wide type when this user had none of their own.
fn give_back_zip() -> Res<()> {
    delete_tree(&format!(r"{ZIP_CLASS}\Arca.zip"))?;
    let ours = hkcu()
        .open_subkey(ZIP_CLASS)
        .and_then(|key| key.get_value::<String, _>(""))
        .is_ok_and(|current| current == "Arca.zip");
    if ours {
        let before = hkcu()
            .open_subkey(ZIP_BEFORE)
            .and_then(|key| key.get_value::<String, _>(""))
            .ok()
            .filter(|before| !before.is_empty());
        match before {
            Some(before) => set(ZIP_CLASS, "", &before)?,
            None => delete_value(ZIP_CLASS, "")?,
        }
    }
    delete_tree(ZIP_BEFORE)
}

fn delete_type_keys(kind: &FileType) -> Res<()> {
    delete_tree(&format!(r"Software\Classes\{}", kind.progid))?;
    delete_value(
        &format!(r"Software\Classes\{}\OpenWithProgids", kind.extension),
        &kind.progid,
    )
}

fn unregister_type(kind: &FileType) -> Res<()> {
    forget_default(&kind.extension);
    delete_type_keys(kind)?;
    delete_value(
        &format!(r"{}\SupportedTypes", application()),
        &kind.extension,
    )?;
    delete_value(FILE_ASSOCIATIONS, &kind.extension)
}

pub fn unregister_associations() -> Res<()> {
    give_back_zip()?;
    for kind in file_types() {
        delete_type_keys(&kind)?;
    }
    delete_tree(&application())?;
    delete_tree(r"Software\Arca")?;
    delete_value(r"Software\RegisteredApplications", "Arca")
}

pub fn forget_defaults() {
    for kind in file_types() {
        forget_default(&kind.extension);
    }
}

fn forget_default(extension: &str) {
    let choice = format!(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\{extension}\UserChoice"
    );
    let ours = hkcu()
        .open_subkey(&choice)
        .and_then(|key| key.get_value::<String, _>("ProgId"))
        .is_ok_and(|progid| progid.starts_with("Arca."));
    if ours {
        let _ = delete_tree(&choice);
    }
}

pub fn write_uninstall_entry(dir: &Path, size_kb: u32) -> Res<()> {
    let uninstaller = dir.join(UNINSTALLER).display().to_string();
    let values = [
        ("DisplayName", format!("Arca {VERSION}")),
        ("DisplayVersion", VERSION.to_string()),
        ("Publisher", PUBLISHER.to_string()),
        ("URLInfoAbout", URL.to_string()),
        ("HelpLink", URL.to_string()),
        ("DisplayIcon", dir.join(GUI_EXE).display().to_string()),
        ("InstallLocation", format!("{}\\", dir.display())),
        ("UninstallString", format!("\"{uninstaller}\" --uninstall")),
        (
            "QuietUninstallString",
            format!("\"{uninstaller}\" --uninstall /VERYSILENT"),
        ),
    ];
    for (name, value) in values {
        set(UNINSTALL_KEY, name, &value)?;
    }
    set_dword(UNINSTALL_KEY, "NoModify", 1)?;
    set_dword(UNINSTALL_KEY, "NoRepair", 1)?;
    set_dword(UNINSTALL_KEY, "EstimatedSize", size_kb)
}

pub fn remove_uninstall_entry() -> Res<()> {
    delete_tree(UNINSTALL_KEY)
}

pub fn existing_location() -> Option<PathBuf> {
    let key = hkcu().open_subkey(UNINSTALL_KEY).ok()?;
    let recorded: String = key.get_value("InstallLocation").ok()?;
    let dir = PathBuf::from(recorded.trim_end_matches(['\\', '/']));
    dir.join(GUI_EXE).exists().then_some(dir)
}

pub fn installed_choices(dir: &Path) -> Choices {
    let current = env_path().map(|(_, text)| text).unwrap_or_default();
    Choices {
        menu: exists(&format!(r"Software\Classes\CLSID\{CLASSIC_CLSID}")),
        assoc: exists(r"Software\Arca\Capabilities"),
        formats: remembered(
            hkcu()
                .open_subkey(UNINSTALL_KEY)
                .and_then(|key| key.get_value::<String, _>(SKIPPED_TYPES))
                .ok()
                .as_deref(),
            |kind| exists(&format!(r"Software\Classes\{}", kind.progid)),
        ),
        path: super::path_has(&current, &dir.display().to_string()),
    }
}

pub fn default_location() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
    base.join("Programs").join("Arca")
}

fn system32(program: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join("System32").join(program)
}

fn powershell_command(script: &str) -> Command {
    let mut command = Command::new(system32(r"WindowsPowerShell\v1.0\powershell.exe"));
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded_command(script),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    command
}

fn wait_for(mut command: Command, timeout: Duration) -> Res<()> {
    let mut child = command.spawn().map_err(ctx("could not start a helper"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("a helper failed with {status}")),
            Ok(None) if started.elapsed() > timeout => {
                let _ = child.kill();
                return Err("a helper took too long".to_string());
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(error) => return Err(format!("a helper: {error}")),
        }
    }
}

fn powershell(script: &str) -> Res<()> {
    wait_for(powershell_command(script), POWERSHELL_TIMEOUT)
}

/// A package signed with a certificate the machine trusts works for everyone;
/// the loose manifest only with Developer Mode on. Whatever was registered
/// before goes first: the two have different publishers, so both would stay
/// and the menu would show Arca twice.
pub fn register_modern_menu(dir: &Path) -> Res<()> {
    let _ = unregister_modern_menu();
    let location = quote_ps(&dir.display().to_string());
    let signed = dir.join(super::SIGNED_PACKAGE);
    if signed.is_file() {
        let script = format!(
            "Add-AppxPackage -Path {} -ExternalLocation {location} -ErrorAction Stop",
            quote_ps(&signed.display().to_string()),
        );
        if powershell(&script).is_ok() {
            return Ok(());
        }
    }
    let script = format!(
        "Add-AppxPackage -Register {} -ExternalLocation {location} -ErrorAction Stop",
        quote_ps(&dir.join(MANIFEST).display().to_string()),
    );
    powershell(&script).map_err(ctx("registering the modern context menu"))
}

pub fn unregister_modern_menu() -> Res<()> {
    let script = format!("Get-AppxPackage {MODERN_PACKAGE} | Remove-AppxPackage -ErrorAction Stop");
    powershell(&script).map_err(ctx("removing the modern context menu"))
}

fn shortcut_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|base| {
        PathBuf::from(base)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Arca.lnk")
    })
}

pub fn create_shortcut(dir: &Path) -> Res<()> {
    let Some(link) = shortcut_path() else {
        return Ok(());
    };
    let exe = dir.join(GUI_EXE).display().to_string();
    let script = format!(
        "$s = (New-Object -ComObject WScript.Shell).CreateShortcut({}); \
         $s.TargetPath = {}; $s.WorkingDirectory = {}; $s.IconLocation = {}; $s.Save()",
        quote_ps(&link.display().to_string()),
        quote_ps(&exe),
        quote_ps(&dir.display().to_string()),
        quote_ps(&format!("{exe},0")),
    );
    powershell(&script).map_err(ctx("creating the Start menu shortcut"))
}

pub fn remove_shortcut() -> Res<()> {
    let Some(link) = shortcut_path() else {
        return Ok(());
    };
    match fs::remove_file(&link) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(format!("removing {}: {error}", link.display()))
        }
        _ => Ok(()),
    }
}

pub fn move_aside(target: &Path) -> io::Result<PathBuf> {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    for number in 1..=99 {
        let aside = target.with_file_name(format!("{name}.old-{number}"));
        if aside.exists() {
            continue;
        }
        fs::rename(target, &aside)?;
        return Ok(aside);
    }
    Err(io::Error::other("no free name for the old copy"))
}

pub fn replace_file(target: &Path, bytes: &[u8]) -> Res<bool> {
    match fs::write(target, bytes) {
        Ok(()) => Ok(false),
        Err(first) if !target.exists() => Err(format!("{}: {first}", target.display())),
        Err(_) => {
            move_aside(target).map_err(ctx(format!("{} is in use", target.display())))?;
            fs::write(target, bytes).map_err(ctx(target.display().to_string()))?;
            Ok(true)
        }
    }
}

// Removes the copies `move_aside` left of Arca's own files, and nothing else:
// the folder may be one somebody chose that holds files of their own.
pub fn sweep_leftovers(dir: &Path) {
    for known in super::KNOWN_FILES.iter().copied().chain([UNINSTALLER]) {
        let target = dir.join(known);
        let (Some(folder), Some(name)) = (target.parent(), target.file_name()) else {
            continue;
        };
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        let prefix = format!("{}.old-", name.to_string_lossy());
        for entry in entries.flatten() {
            if is_aside_copy(&entry.file_name().to_string_lossy(), &prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

fn is_aside_copy(found: &str, prefix: &str) -> bool {
    found
        .strip_prefix(prefix)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub fn install_uninstaller(dir: &Path) -> Res<()> {
    let own = std::env::current_exe().map_err(ctx("the installer's own path"))?;
    let target = dir.join(UNINSTALLER);
    if own == target {
        return Ok(());
    }
    let bytes = fs::read(&own).map_err(ctx("reading the installer to keep it as uninstaller"))?;
    replace_file(&target, &bytes).map(|_| ())
}

pub fn launch(exe: &Path, dir: &Path) {
    let _ = Command::new(exe).current_dir(dir).spawn();
}

pub fn relaunch_from_temp(args: &[String]) -> Res<()> {
    let own = std::env::current_exe().map_err(ctx("the installer's own path"))?;
    let copy = std::env::temp_dir().join(format!("arca-uninstall-{}.exe", std::process::id()));
    fs::copy(&own, &copy).map_err(ctx("copying the uninstaller out of the folder"))?;
    Command::new(&copy)
        .args(args)
        .spawn()
        .map(|_| ())
        .map_err(ctx("starting the uninstaller"))
}

pub fn delete_own_copy_later() {
    let Ok(own) = std::env::current_exe() else {
        return;
    };
    let is_temp_copy = own
        .file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with("arca-uninstall-"));
    if !is_temp_copy {
        return;
    }
    let script = format!(
        "Wait-Process -Id {} -ErrorAction SilentlyContinue; \
         Remove-Item -LiteralPath {} -Force -ErrorAction SilentlyContinue",
        std::process::id(),
        quote_ps(&own.display().to_string()),
    );
    let _ = powershell_command(&script).spawn();
}

pub fn notify_changes() {
    arca_notify::associations_changed();
    arca_notify::environment_changed();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbered_copies_of_known_files_are_swept() {
        let room = std::env::temp_dir().join(format!("arca-sweep-{}", std::process::id()));
        fs::create_dir_all(room.join("Assets")).unwrap();
        let swept = [
            "arca.exe.old-1",
            "unins000.exe.old-12",
            "Assets/StoreLogo.png.old-3",
        ];
        let kept = [
            "arca.exe",
            "notes.old-1",
            "report.old-2023.txt",
            "arca.exe.old-",
            "arca.exe.old-1a",
        ];
        for name in swept.iter().chain(&kept) {
            fs::write(room.join(name), b"x").unwrap();
        }
        sweep_leftovers(&room);
        for name in swept {
            assert!(!room.join(name).exists(), "{name} should be gone");
        }
        for name in kept {
            assert!(room.join(name).exists(), "{name} should stay");
        }
        fs::remove_dir_all(&room).unwrap();
    }
}
