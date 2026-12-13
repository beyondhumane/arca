//! How WinRAR names the volumes of a set: `name.part1.rar`, `name.part2.rar`
//! and so on, or the older `name.rar`, `name.r00`, `name.r01` up to
//! `name.z99`. Only names are looked at here; nothing is opened.

use std::path::{Path, PathBuf};

pub(crate) enum Naming {
    Numbered { stem: String, width: usize },
    Legacy { stem: String },
}

impl Naming {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        let lower = name.to_ascii_lowercase();
        if let Some(stem) = lower.strip_suffix(".rar") {
            if let Some((prefix, digits)) = stem.rsplit_once(".part") {
                if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                    return Some(Self::Numbered {
                        stem: name[..prefix.len()].into(),
                        width: digits.len(),
                    });
                }
            }
            return Some(Self::Legacy {
                stem: name[..stem.len()].into(),
            });
        }
        let (stem, ext) = lower.rsplit_once('.')?;
        legacy_index(ext)?;
        Some(Self::Legacy {
            stem: name[..stem.len()].into(),
        })
    }

    #[cfg(feature = "rar")]
    pub(crate) fn index(&self, name: &str) -> Option<usize> {
        let lower = name.to_ascii_lowercase();
        match self {
            Self::Numbered { stem, .. } => {
                let (prefix, digits) = lower.strip_suffix(".rar")?.rsplit_once(".part")?;
                if !prefix.eq_ignore_ascii_case(stem)
                    || digits.is_empty()
                    || !digits.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                Some(digits.parse().unwrap_or(usize::MAX))
            }
            Self::Legacy { stem } => {
                let (prefix, ext) = lower.rsplit_once('.')?;
                if !prefix.eq_ignore_ascii_case(stem) {
                    return None;
                }
                if ext == "rar" {
                    Some(1)
                } else {
                    legacy_index(ext)
                }
            }
        }
    }

    pub(crate) fn name(&self, index: usize) -> String {
        match self {
            Self::Numbered { stem, width } => format!("{stem}.part{index:0width$}.rar"),
            Self::Legacy { stem } if index == 1 => format!("{stem}.rar"),
            Self::Legacy { stem } => {
                let n = index - 2;
                format!("{stem}.{}{:02}", (b'r' + (n / 100) as u8) as char, n % 100)
            }
        }
    }
}

fn legacy_index(ext: &str) -> Option<usize> {
    let bytes = ext.as_bytes();
    if bytes.len() == 3
        && (b'r'..=b'z').contains(&bytes[0])
        && bytes[1..].iter().all(u8::is_ascii_digit)
    {
        Some(2 + usize::from(bytes[0] - b'r') * 100 + ext[1..].parse::<usize>().ok()?)
    } else {
        None
    }
}

/// The first volume of the set a file named like a RAR volume belongs to, in
/// the same folder: `name.part1.rar` (with as many digits as `path` has) for
/// `name.partN.rar`, and `name.rar` for `name.rar` and `name.r00` to
/// `name.z99`. `None` for any other name. Every volume of one set gives the
/// same answer, so it tells whether two files belong together.
pub fn first_volume_name(path: &Path) -> Option<PathBuf> {
    let naming = Naming::from_name(path.file_name()?.to_str()?)?;
    Some(path.with_file_name(naming.name(1)))
}

/// What a RAR volume set is called, for the folder it is extracted to:
/// `name` for `name.rar`, `name.partN.rar` and `name.r00` to `name.z99`, as
/// WinRAR's "Extract to" names it. `None` for any other name.
pub fn set_stem(name: &str) -> Option<&str> {
    let stem = match Naming::from_name(name)? {
        Naming::Numbered { stem, .. } | Naming::Legacy { stem } => stem.len(),
    };
    name.get(..stem)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_volume_of_a_set_points_at_the_same_first_one() {
        for (name, first) in [
            ("backup.part1.rar", "backup.part1.rar"),
            ("backup.part2.rar", "backup.part1.rar"),
            ("Backup.PART3.RAR", "Backup.part1.rar"),
            ("backup.part07.rar", "backup.part01.rar"),
            ("backup.part10.rar", "backup.part01.rar"),
            ("old.rar", "old.rar"),
            ("old.r00", "old.rar"),
            ("old.R41", "old.rar"),
            ("old.s00", "old.rar"),
            ("old.z99", "old.rar"),
            ("dots.in.name.part2.rar", "dots.in.name.part1.rar"),
        ] {
            assert_eq!(
                first_volume_name(Path::new(name)),
                Some(PathBuf::from(first)),
                "{name}"
            );
        }
    }

    #[test]
    fn other_names_are_not_volumes() {
        for name in [
            "a.zip",
            "a.r0",
            "a.r000",
            "a.q00",
            "a.rar.001",
            "rar",
            "",
            "a.cbr",
        ] {
            assert_eq!(first_volume_name(Path::new(name)), None, "{name}");
            assert_eq!(set_stem(name), None, "{name}");
        }
    }

    #[test]
    fn a_set_is_named_after_its_stem() {
        for (name, stem) in [
            ("backup.part1.rar", "backup"),
            ("backup.part12.RAR", "backup"),
            ("old.rar", "old"),
            ("old.r00", "old"),
            ("My.Photos.part2.rar", "My.Photos"),
            ("report.part.rar", "report.part"),
        ] {
            assert_eq!(set_stem(name), Some(stem), "{name}");
        }
    }
}
