use super::{worker_notify, AppAction, AppController, Message, Task};
use crate::fill;
use arca_compare::{compare, Change, Difference, Options, Side};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum CompareFilter {
    #[default]
    All,
    OnlyFirst,
    OnlySecond,
    Changed,
}

impl CompareFilter {
    pub(crate) const ALL: [CompareFilter; 4] = [
        CompareFilter::All,
        CompareFilter::OnlyFirst,
        CompareFilter::OnlySecond,
        CompareFilter::Changed,
    ];

    fn slot(self) -> usize {
        CompareFilter::ALL
            .iter()
            .position(|filter| *filter == self)
            .unwrap_or(0)
    }

    pub(crate) fn keeps(self, change: Change) -> bool {
        match self {
            CompareFilter::All => true,
            CompareFilter::OnlyFirst => change == Change::Removed,
            CompareFilter::OnlySecond => change == Change::Added,
            CompareFilter::Changed => {
                matches!(change, Change::Changed | Change::Type | Change::Time)
            }
        }
    }
}

pub(crate) struct Comparison {
    pub(crate) first: String,
    pub(crate) second: String,
    pub(crate) rows: Vec<Difference>,
    pub(crate) filter: CompareFilter,
    by_filter: [Vec<usize>; 4],
}

impl Comparison {
    pub(crate) fn new(first: String, second: String, rows: Vec<Difference>) -> Self {
        let by_filter = CompareFilter::ALL.map(|filter| {
            rows.iter()
                .enumerate()
                .filter(|(_, row)| filter.keeps(row.change))
                .map(|(i, _)| i)
                .collect()
        });
        Comparison {
            first,
            second,
            rows,
            filter: CompareFilter::All,
            by_filter,
        }
    }

    /// The rows the filter keeps, as their place in `rows`.
    pub(crate) fn shown(&self) -> &[usize] {
        &self.by_filter[self.filter.slot()]
    }

    pub(crate) fn count(&self, filter: CompareFilter) -> usize {
        self.by_filter[filter.slot()].len()
    }

    pub(crate) fn lines(&self) -> String {
        self.shown()
            .iter()
            .map(|&i| format!("{}\n", self.rows[i].line()))
            .collect()
    }
}

/// Reports that tasks send back, shown one at a time in the order they came.
pub(crate) struct Reports<T> {
    jobs: Vec<Receiver<T>>,
    shown: Vec<T>,
}

impl<T> Default for Reports<T> {
    fn default() -> Self {
        Self {
            jobs: Vec::new(),
            shown: Vec::new(),
        }
    }
}

impl<T> Reports<T> {
    pub(super) fn sender(&mut self) -> Sender<T> {
        let (report, reports) = channel();
        self.jobs.push(reports);
        report
    }

    pub(super) fn poll(&mut self) {
        let shown = &mut self.shown;
        self.jobs.retain(|rx| match rx.try_recv() {
            Ok(found) => {
                shown.push(found);
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
        });
    }

    pub(super) fn first(&self) -> Option<&T> {
        self.shown.first()
    }

    pub(super) fn first_mut(&mut self) -> Option<&mut T> {
        self.shown.first_mut()
    }

    pub(super) fn close_first(&mut self) {
        if !self.shown.is_empty() {
            self.shown.remove(0);
        }
    }
}

pub(crate) type CompareState = Reports<Comparison>;

pub(super) fn label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

impl AppController {
    pub(crate) fn start_compare(&mut self, first: Option<PathBuf>, second: PathBuf) {
        let (first, password) = match first {
            Some(first) => (first, None),
            None => {
                let again = AppAction::Compare {
                    first: None,
                    second: second.clone(),
                };
                if !self.read_access(again) {
                    return;
                }
                let Some(archive) = self.state.archive.clone() else {
                    return;
                };
                (archive, self.state.archive_password.clone())
            }
        };
        let s = self.s();
        let (names, other) = (label(&first), label(&second));
        let subject = fill(s.compare_subject, &[("a", &names), ("b", &other)]);
        let report = self.compare.sender();
        let reads = [first.clone(), second.clone()];
        let task = Task::new(
            s.comparing,
            subject,
            Box::new(move |tx, _, stop, hold| {
                let notify = worker_notify(&tx, &stop, &hold);
                let open = |path: &Path, password: Option<&str>, name: &str| {
                    Side::open(path, password, &notify).map_err(|e| {
                        if super::password_error(&e) {
                            fill(s.compare_locked, &[("name", name)])
                        } else {
                            e.to_string()
                        }
                    })
                };
                let found = open(&first, password.as_deref(), &names)
                    .and_then(|a| Ok((a, open(&second, None, &other)?)))
                    .and_then(|(a, b)| {
                        compare(&a, &b, Options::default(), &notify).map_err(|e| e.to_string())
                    });
                let _ = tx.send(match found {
                    Ok(rows) => {
                        let done = if rows.is_empty() {
                            s.compare_identical.to_string()
                        } else {
                            fill(s.compare_done, &[("n", &rows.len().to_string())])
                        };
                        let _ = report.send(Comparison::new(names, other, rows));
                        Message::Done(done)
                    }
                    Err(error) => Message::Failed(error),
                });
            }),
        )
        .reading(reads);
        self.enqueue(task);
    }

    pub(crate) fn compare_picked(&mut self) -> bool {
        let mut picked = self.selected_disk_paths();
        if picked.len() != 2 {
            return false;
        }
        let second = picked.pop().unwrap_or_default();
        let first = picked.pop();
        self.dispatch(AppAction::Compare { first, second });
        true
    }

    pub(crate) fn poll_compare(&mut self) {
        self.compare.poll();
    }

    pub(crate) fn comparison(&self) -> Option<&Comparison> {
        self.compare.first()
    }

    pub(crate) fn comparison_mut(&mut self) -> Option<&mut Comparison> {
        self.compare.first_mut()
    }

    pub(crate) fn close_comparison(&mut self) {
        self.compare.close_first();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::jobs_tests::settle;
    use crate::{Settings, TaskStatus};
    use arca_core::{Codec, Level};
    use std::io::Write;
    use std::time::{Duration, Instant};

    fn zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut w = arca_zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, data) in files {
            w.add(name, *data, Codec::Store, Level::STORE, None)
                .unwrap();
        }
        w.finish().unwrap().flush().unwrap();
    }

    #[test]
    fn the_open_archive_is_compared_in_the_background_and_filtered() {
        let room = tempfile::tempdir().unwrap();
        let (a, b) = (room.path().join("a.zip"), room.path().join("b.zip"));
        zip(
            &a,
            &[("same.txt", b"same"), ("old.txt", b"old"), ("x.txt", b"1")],
        );
        zip(
            &b,
            &[("same.txt", b"same"), ("new.txt", b"new"), ("x.txt", b"2")],
        );
        let mut app = AppController::new(Settings::default());
        app.load_listing(a.clone(), None);
        settle(&mut app);

        app.dispatch(AppAction::Compare {
            first: None,
            second: b.clone(),
        });
        settle(&mut app);
        assert!(app.state.tasks.iter().any(|t| t.status == TaskStatus::Done));
        let found = app.comparison().expect("a comparison");
        assert_eq!(
            (found.first.as_str(), found.second.as_str()),
            ("a.zip", "b.zip")
        );
        assert_eq!(found.lines(), "+ new.txt\n- old.txt\nM x.txt\n");
        assert_eq!(found.count(CompareFilter::OnlyFirst), 1);
        assert_eq!(found.count(CompareFilter::OnlySecond), 1);
        assert_eq!(found.count(CompareFilter::Changed), 1);
        for filter in CompareFilter::ALL {
            let kept = found.rows.iter().filter(|row| filter.keeps(row.change));
            assert_eq!(found.count(filter), kept.count());
        }
        app.comparison_mut().unwrap().filter = CompareFilter::OnlySecond;
        assert_eq!(app.comparison().unwrap().lines(), "+ new.txt\n");
        app.close_comparison();
        assert!(app.comparison().is_none());

        let copy = room.path().join("copy.zip");
        std::fs::copy(&a, &copy).unwrap();
        app.dispatch(AppAction::Compare {
            first: Some(a.clone()),
            second: copy,
        });
        settle(&mut app);
        assert!(app.comparison().expect("a comparison").rows.is_empty());
    }

    #[test]
    fn a_damaged_side_fails_the_task_and_shows_nothing() {
        let room = tempfile::tempdir().unwrap();
        let a = room.path().join("a.zip");
        zip(&a, &[("x.txt", b"1")]);
        let damaged = room.path().join("damaged.zip");
        let data = std::fs::read(&a).unwrap();
        std::fs::write(&damaged, &data[..data.len() / 2]).unwrap();
        let mut app = AppController::new(Settings::default());
        app.dispatch(AppAction::Compare {
            first: Some(a),
            second: damaged,
        });
        settle(&mut app);
        assert!(app.comparison().is_none());
        assert!(app
            .state
            .tasks
            .iter()
            .any(|t| t.status == TaskStatus::Failed));
    }

    #[test]
    fn a_stopped_comparison_is_stopped_and_shows_nothing() {
        let room = tempfile::tempdir().unwrap();
        let dir = room.path().join("dir");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("big.bin"), vec![7u8; 16 << 20]).unwrap();
        let a = room.path().join("a.zip");
        zip(&a, &[("big.bin", &vec![7u8; 16 << 20])]);
        let mut app = AppController::new(Settings::default());
        app.dispatch(AppAction::Compare {
            first: Some(a),
            second: dir,
        });
        let id = app.state.tasks.last().expect("a task").id;
        app.hold_task(id, true);
        let until = Instant::now() + Duration::from_millis(300);
        while Instant::now() < until {
            app.receive();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(app.task(id).unwrap().status, TaskStatus::Running);
        app.cancel_task(id);
        settle(&mut app);
        assert!(app.comparison().is_none());
        assert_eq!(app.task(id).unwrap().status, TaskStatus::Stopped);
    }

    #[test]
    fn the_password_of_the_open_archive_is_not_sent_to_the_other_one() {
        let (one, two) = (
            crate::test_support::Room::new(),
            crate::test_support::Room::new(),
        );
        let first = one.archive(Some("secret"), true);
        let second = two.archive(Some("secret"), true);
        let mut app = AppController::new(Settings::default());
        app.load_listing(first, Some("secret".into()));
        settle(&mut app);
        assert_eq!(app.state.archive_password.as_deref(), Some("secret"));
        app.dispatch(AppAction::Compare {
            first: None,
            second: second.clone(),
        });
        settle(&mut app);
        assert!(app.comparison().is_none());
        let task = app.state.tasks.last().expect("a task");
        assert_eq!(task.status, TaskStatus::Failed);
        let expected = fill(app.s().compare_locked, &[("name", &label(&second))]);
        assert_eq!(task.result, expected);
    }
}
