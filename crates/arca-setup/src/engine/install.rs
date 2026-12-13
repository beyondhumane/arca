use super::{
    overall, payload, stamp_manifest, system, warn_on, Event, Job, INNO_LEFTOVERS, MANIFEST,
    VERSION,
};
use std::{fs, path::Path};
use system::ctx;

pub fn run(job: &Job, report: &mut dyn FnMut(Event)) -> Result<(), String> {
    let dir = job.dir.as_path();
    let files = payload::files()?;
    report(Event::Progress(0.));
    fs::create_dir_all(dir).map_err(ctx(format!("creating {}", dir.display())))?;
    system::sweep_leftovers(dir);

    let mut size = 0u64;
    let total = files.len().max(1) as f32;
    for (index, file) in files.iter().enumerate() {
        let target = dir.join(&file.path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(ctx(format!("creating {}", parent.display())))?;
        }
        let stamped;
        let bytes: &[u8] = if file.path == Path::new(MANIFEST) {
            stamped = stamp_manifest(&String::from_utf8_lossy(&file.bytes), VERSION).into_bytes();
            &stamped
        } else {
            &file.bytes
        };
        // A shell extension Explorer has loaded cannot be overwritten but can
        // be renamed: the new one takes its place for every Explorer started
        // from now on, and the old copy goes the next time this runs.
        system::replace_file(&target, bytes)?;
        size += bytes.len() as u64;
        report(Event::Progress(overall(0, (index + 1) as f32 / total)));
    }

    system::install_uninstaller(dir)?;
    for name in INNO_LEFTOVERS {
        let _ = fs::remove_file(dir.join(name));
    }
    report(Event::Progress(overall(1, 0.4)));
    let mut modern = false;
    if !job.files_only {
        let menu = if job.choices.menu {
            system::register_modern_menu(dir)
        } else {
            system::unregister_modern_menu()
        };
        modern = job.choices.menu && menu.is_ok();
        warn_on(menu, report);
    }
    report(Event::Progress(overall(1, 1.)));

    if !job.files_only {
        let kinds = classic_menu_kinds(job.choices.menu, modern, system::windows_build());
        if !kinds.is_empty() {
            system::register_classic_menu(dir, kinds)?;
        } else {
            system::unregister_classic_menu()?;
        }
        report(Event::Progress(overall(2, 0.25)));
        let formats = &job.choices.formats;
        if job.choices.assoc && !formats.is_empty() {
            system::register_associations(dir, formats)?;
        } else {
            system::unregister_associations()?;
        }
        report(Event::Progress(overall(2, 0.5)));
        if job.choices.path {
            system::add_to_path(dir)?;
        } else {
            system::remove_from_path(dir)?;
        }
        report(Event::Progress(overall(2, 0.7)));
        warn_on(system::create_shortcut(dir), report);
        report(Event::Progress(overall(2, 0.85)));
        let size_kb = u32::try_from(size / 1024).unwrap_or(u32::MAX);
        system::write_uninstall_entry(dir, size_kb)?;
        system::remember_formats(&job.choices.formats)?;
    }
    report(Event::Progress(overall(2, 1.)));

    if !job.files_only {
        system::notify_changes();
    }
    report(Event::Progress(overall(3, 0.8)));
    if job.quiet_update && !job.files_only {
        super::launch_app(dir);
    }
    report(Event::Progress(100.));
    Ok(())
}

/// Windows 11 copies the packaged command into "Show more options" for files,
/// so the classic handler there showed Arca twice. It does not for folders,
/// which keep the classic one.
fn classic_menu_kinds(menu: bool, modern_registered: bool, build: u32) -> &'static [&'static str] {
    match (menu, modern_registered && build >= 22000) {
        (false, _) => &[],
        (true, true) => &["Directory"],
        (true, false) => &["*", "Directory"],
    }
}

#[cfg(test)]
mod tests {
    use super::classic_menu_kinds;

    #[test]
    fn files_get_one_arca_menu_and_folders_keep_theirs() {
        assert_eq!(classic_menu_kinds(true, true, 26200), ["Directory"]);
        assert_eq!(classic_menu_kinds(true, false, 26200), ["*", "Directory"]);
        assert_eq!(classic_menu_kinds(true, true, 19045), ["*", "Directory"]);
        assert!(classic_menu_kinds(false, false, 26200).is_empty());
        assert!(classic_menu_kinds(false, true, 26200).is_empty());
    }
}
