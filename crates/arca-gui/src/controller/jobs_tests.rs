use super::jobs::Work;
use super::*;
use crate::test_support::Room;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

pub(super) fn settle(app: &mut AppController) {
    settle_within(app, Duration::from_secs(60));
}

/// Runs the window's loop until no listing, task, vault change or preview is
/// under way, and fails if that takes longer than `wait`.
pub(super) fn settle_within(app: &mut AppController, wait: Duration) {
    let deadline = Instant::now() + wait;
    while app.state.busy
        || app.working()
        || app.vault_busy()
        || app.state.preview.status == PreviewStatus::Loading
    {
        assert!(!app.receive());
        assert!(Instant::now() < deadline, "the window did not settle");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Every change that rewrites an archive in place, aimed at `name` in it.
pub(super) fn every_edit(archive: &Path, name: &str) -> [Job; 6] {
    let archive = archive.to_path_buf();
    [
        Job::Password {
            archive: archive.clone(),
            current: None,
            new: Some("no".into()),
        },
        Job::Delete {
            archive: archive.clone(),
            names: vec![name.into()],
            password: None,
        },
        Job::Rename {
            archive: archive.clone(),
            from: name.into(),
            to: format!("new-{name}"),
            folder: false,
            password: None,
        },
        Job::Move {
            archive: archive.clone(),
            moves: vec![(name.into(), format!("folder/{name}"))],
            password: None,
        },
        Job::NewFolder {
            archive: archive.clone(),
            name: "new/".into(),
            password: None,
        },
        Job::Add {
            archive,
            inputs: vec![],
            dir: String::new(),
            codec: Codec::Store,
            level: Level::STORE,
            password: None,
        },
    ]
}

/// Runs every edit of `archive` and checks each one fails with all of
/// `words` in its error, leaving the file as it was.
pub(super) fn refuses_every_edit(archive: &Path, name: &str, words: &[&str]) {
    let before = fs::read(archive).unwrap();
    for job in every_edit(archive, name) {
        let result = run_job_blocking(
            job,
            strings(crate::i18n::Lang::En),
            &|_, _, _| true,
            &|_| Answer::Cancel,
        );
        let error = result.unwrap_err();
        assert!(words.iter().all(|word| error.contains(word)), "{error}");
        assert_eq!(fs::read(archive).unwrap(), before);
    }
}

fn settle_until(app: &mut AppController, mut ready: impl FnMut(&AppController) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !ready(app) {
        assert!(Instant::now() < deadline, "condition never came");
        app.receive();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A task that reports it has started and then waits to be let go, so a test
/// can hold the queue in whatever shape it wants to look at.
fn gate() -> (Work, Sender<()>, Receiver<()>) {
    let (release_tx, release_rx) = channel::<()>();
    let (started_tx, started_rx) = channel::<()>();
    let work: Work = Box::new(move |tx, _, stop, hold| {
        let notify = worker_notify(&tx, &stop, &hold);
        let _ = notify(0, 2, "first");
        let _ = started_tx.send(());
        let _ = release_rx.recv();
        let _ = tx.send(if notify(1, 2, "second") {
            Message::Done("finished".into())
        } else {
            Message::Failed(arca_core::Error::Cancelled.to_string())
        });
    });
    (work, release_tx, started_rx)
}

fn status(app: &AppController, id: TaskId) -> TaskStatus {
    app.task(id).expect("task listed").status
}

#[test]
fn tasks_on_different_files_run_side_by_side() {
    let mut app = AppController::new(Settings::default());
    let (a, release_a, started_a) = gate();
    let (b, release_b, started_b) = gate();
    let one = app.enqueue(Task::new("A", "one", a).writing([PathBuf::from("/tmp/one.zip")]));
    let two = app.enqueue(Task::new("B", "two", b).writing([PathBuf::from("/tmp/two.zip")]));
    assert_eq!(status(&app, one), TaskStatus::Running);
    assert_eq!(status(&app, two), TaskStatus::Running);
    started_a.recv().unwrap();
    started_b.recv().unwrap();
    release_a.send(()).unwrap();
    release_b.send(()).unwrap();
    settle(&mut app);
    assert_eq!(status(&app, one), TaskStatus::Done);
    assert_eq!(status(&app, two), TaskStatus::Done);
    assert_eq!(app.task(one).unwrap().result, "finished");
    assert_eq!(app.task(two).unwrap().result, "finished");
}

#[test]
fn a_second_rewrite_of_the_same_archive_waits_its_turn() {
    let mut app = AppController::new(Settings::default());
    let archive = PathBuf::from("/tmp/same.zip");
    let (a, release_a, started_a) = gate();
    let (b, release_b, started_b) = gate();
    let (c, release_c, started_c) = gate();
    let first = app.enqueue(Task::new("Delete", "same", a).writing([archive.clone()]));
    let second = app.enqueue(Task::new("Add", "same", b).writing([archive.clone()]));
    let reader = app.enqueue(Task::new("Extract", "same", c).reading([archive.clone()]));
    started_a.recv().unwrap();
    assert_eq!(status(&app, first), TaskStatus::Running);
    assert_eq!(status(&app, second), TaskStatus::Queued);
    assert_eq!(status(&app, reader), TaskStatus::Queued);
    assert!(started_b.try_recv().is_err());

    release_a.send(()).unwrap();
    settle_until(&mut app, |app| status(app, first) == TaskStatus::Done);
    assert_eq!(status(&app, second), TaskStatus::Running);
    assert_eq!(status(&app, reader), TaskStatus::Queued);
    started_b.recv().unwrap();
    release_b.send(()).unwrap();
    settle_until(&mut app, |app| status(app, second) == TaskStatus::Done);
    assert_eq!(status(&app, reader), TaskStatus::Running);
    started_c.recv().unwrap();
    release_c.send(()).unwrap();
    settle(&mut app);
    assert_eq!(status(&app, reader), TaskStatus::Done);
}

#[test]
fn two_readers_of_one_archive_do_not_wait_for_each_other() {
    let mut app = AppController::new(Settings::default());
    let archive = PathBuf::from("/tmp/shared.zip");
    let (a, release_a, started_a) = gate();
    let (b, release_b, started_b) = gate();
    let extract = app.enqueue(Task::new("Extract", "shared", a).reading([archive.clone()]));
    let test = app.enqueue(Task::new("Test", "shared", b).reading([archive]));
    assert_eq!(status(&app, extract), TaskStatus::Running);
    assert_eq!(status(&app, test), TaskStatus::Running);
    started_a.recv().unwrap();
    started_b.recv().unwrap();
    release_a.send(()).unwrap();
    release_b.send(()).unwrap();
    settle(&mut app);
}

#[cfg(windows)]
#[test]
fn dragging_out_of_an_archive_carries_the_dragged_rows_not_the_selection() {
    let room = Room::new();
    let source = room.path("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.txt"), b"first").unwrap();
    fs::write(source.join("b.txt"), b"second").unwrap();
    let archive = room.path("drag.zip");
    crate::archive_ops::compress(
        &archive,
        &[source],
        crate::Format::Zip,
        Codec::Deflate,
        Level::NORMAL,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    let mut app = AppController::new(Settings::default());
    app.open_with_password(archive, None);
    settle(&mut app);
    let named = |picked: Vec<(Entry, String)>| {
        let mut names: Vec<String> = picked.into_iter().map(|(_, name)| name).collect();
        names.sort();
        names
    };
    assert_eq!(
        named(app.dragged_files(&["source/b.txt".into()])),
        ["b.txt"]
    );
    assert_eq!(
        named(app.dragged_files(&["source/".into()])),
        [r"source\a.txt", r"source\b.txt"]
    );
    assert!(app.dragged_files(&["source/c.txt".into()]).is_empty());
}

#[test]
fn a_drop_is_followed_until_the_shell_says_it_is_over() {
    use std::sync::atomic::AtomicBool;
    let (pulled, taken) = channel();
    for event in [
        Pulled::Taking(0),
        Pulled::Took(0, true),
        Pulled::Taking(0),
        Pulled::Took(0, true),
        Pulled::Taking(1),
        Pulled::Took(1, true),
        Pulled::Ended(true),
    ] {
        pulled.send(event).unwrap();
    }
    let mut seen = Vec::new();
    let outcome = follow_drop(&taken, &[10, 5], &AtomicBool::new(false), |done, i| {
        seen.push((done, i));
        true
    });
    assert_eq!(outcome, Dropped::Taken(15));
    assert_eq!(seen.last(), Some(&(15, Some(1))));
}

#[test]
fn a_drop_counts_what_failed() {
    use std::sync::atomic::AtomicBool;
    let (pulled, taken) = channel();
    pulled.send(Pulled::Took(0, false)).unwrap();
    pulled.send(Pulled::Took(1, true)).unwrap();
    pulled.send(Pulled::Ended(true)).unwrap();
    let outcome = follow_drop(&taken, &[1, 2, 3], &AtomicBool::new(false), |_, _| true);
    assert_eq!(outcome, Dropped::Failed(1));
}

#[test]
fn entries_the_shell_skipped_do_not_make_a_drop_fail() {
    use std::sync::atomic::AtomicBool;
    let (pulled, taken) = channel();
    pulled.send(Pulled::Took(1, true)).unwrap();
    pulled.send(Pulled::Ended(true)).unwrap();
    let outcome = follow_drop(&taken, &[1, 2, 3], &AtomicBool::new(false), |_, _| true);
    assert_eq!(outcome, Dropped::Taken(2));
}

#[test]
fn a_drop_the_shell_gave_up_on_is_not_a_success() {
    use std::sync::atomic::AtomicBool;
    let (pulled, taken) = channel();
    pulled.send(Pulled::Took(0, true)).unwrap();
    pulled.send(Pulled::Ended(false)).unwrap();
    let outcome = follow_drop(&taken, &[1, 2], &AtomicBool::new(false), |_, _| true);
    assert_eq!(outcome, Dropped::Abandoned);
    let (pulled, taken) = channel();
    pulled.send(Pulled::Took(0, true)).unwrap();
    drop(pulled);
    let outcome = follow_drop(&taken, &[1, 2], &AtomicBool::new(false), |_, _| true);
    assert_eq!(outcome, Dropped::Abandoned);
}

#[test]
fn a_stopped_drop_is_not_waited_on() {
    use std::sync::atomic::AtomicBool;
    let (_pulled, taken) = channel::<Pulled>();
    let outcome = follow_drop(&taken, &[1], &AtomicBool::new(true), |_, _| true);
    assert_eq!(outcome, Dropped::Abandoned);
}

#[test]
fn stopping_one_row_leaves_the_other_alone() {
    let mut app = AppController::new(Settings::default());
    let (a, release_a, started_a) = gate();
    let (b, release_b, started_b) = gate();
    let stopped = app.enqueue(Task::new("A", "one", a).writing([PathBuf::from("/tmp/x.zip")]));
    let kept = app.enqueue(Task::new("B", "two", b).writing([PathBuf::from("/tmp/y.zip")]));
    started_a.recv().unwrap();
    started_b.recv().unwrap();
    app.hold_task(kept, true);
    assert!(app.task(kept).unwrap().held());
    assert!(!app.task(stopped).unwrap().held());
    app.hold_task(kept, false);
    app.cancel_task(stopped);
    assert!(app.task(stopped).unwrap().stopping());
    assert!(!app.task(kept).unwrap().stopping());
    release_a.send(()).unwrap();
    release_b.send(()).unwrap();
    settle(&mut app);
    assert_eq!(status(&app, stopped), TaskStatus::Stopped);
    assert_eq!(status(&app, kept), TaskStatus::Done);
    let words = app.s();
    assert_eq!(app.task(stopped).unwrap().result, words.stopped);
    assert!(!app.state.error);
}

#[test]
fn a_queued_row_can_be_taken_back_before_it_starts() {
    let mut app = AppController::new(Settings::default());
    let archive = PathBuf::from("/tmp/queue.zip");
    let (a, release_a, started_a) = gate();
    let (b, _release_b, started_b) = gate();
    let (c, release_c, started_c) = gate();
    let first = app.enqueue(Task::new("A", "q", a).writing([archive.clone()]));
    let second = app.enqueue(Task::new("B", "q", b).writing([archive.clone()]));
    let third = app.enqueue(Task::new("C", "q", c).writing([archive]));
    started_a.recv().unwrap();
    app.cancel_task(second);
    assert_eq!(status(&app, second), TaskStatus::Stopped);
    assert_eq!(status(&app, third), TaskStatus::Queued);
    release_a.send(()).unwrap();
    settle_until(&mut app, |app| status(app, third) == TaskStatus::Running);
    assert!(started_b.try_recv().is_err());
    started_c.recv().unwrap();
    release_c.send(()).unwrap();
    settle(&mut app);
    assert_eq!(status(&app, first), TaskStatus::Done);
    app.dismiss_task(second);
    assert!(app.task(second).is_none());
    app.clear_finished_tasks();
    assert!(app.state.tasks.is_empty());
}

#[test]
fn only_a_rewrite_of_the_open_archive_blocks_the_window() {
    let mut app = AppController::new(Settings::default());
    let archive = PathBuf::from("/tmp/open.zip");
    app.state.archive = Some(archive.clone());
    let (a, release_a, started_a) = gate();
    let reading = app.enqueue(Task::new("Extract", "open", a).reading([archive.clone()]));
    started_a.recv().unwrap();
    assert!(!app.blocked());
    assert!(!app.archive_locked());
    let (b, release_b, started_b) = gate();
    let writing = app.enqueue(Task::new("Delete", "open", b).writing([archive]));
    assert_eq!(status(&app, writing), TaskStatus::Queued);
    assert!(app.blocked(), "a queued rewrite already owns the archive");
    release_a.send(()).unwrap();
    settle_until(&mut app, |app| status(app, reading) == TaskStatus::Done);
    started_b.recv().unwrap();
    assert!(app.archive_locked());
    release_b.send(()).unwrap();
    settle(&mut app);
    assert!(!app.blocked());
}

#[test]
fn each_row_keeps_its_own_outcome() {
    let mut app = AppController::new(Settings::default());
    let good: Work = Box::new(|tx, _, _, _| {
        let _ = tx.send(Message::Done("all good".into()));
    });
    let bad: Work = Box::new(|tx, _, _, _| {
        let _ = tx.send(Message::Failed("went wrong".into()));
    });
    let one = app.enqueue(Task::new("A", "x", good));
    let two = app.enqueue(Task::new("B", "y", bad));
    settle(&mut app);
    assert_eq!(status(&app, one), TaskStatus::Done);
    assert_eq!(app.task(one).unwrap().result, "all good");
    assert_eq!(status(&app, two), TaskStatus::Failed);
    assert_eq!(app.task(two).unwrap().result, "went wrong");
    assert!(app.task(one).unwrap().finished.is_some());
}

#[test]
fn a_question_from_one_task_is_answered_to_that_task() {
    let mut app = AppController::new(Settings::default());
    let (answered_tx, answered_rx) = channel();
    let asker: Work = Box::new(move |tx, replies, _, _| {
        let _ = tx.send(Message::Conflict("there.txt".into()));
        let _ = answered_tx.send(replies.recv().unwrap());
        let _ = tx.send(Message::Done(String::new()));
    });
    let (other, release, started) = gate();
    let asking = app.enqueue(Task::new("Extract", "a", asker));
    let _quiet = app.enqueue(Task::new("Extract", "b", other));
    started.recv().unwrap();
    settle_until(&mut app, |app| app.conflict().is_some());
    assert_eq!(app.conflict(), Some((asking, "there.txt")));
    app.answer_conflict(Answer::SkipAll, None);
    assert_eq!(answered_rx.recv().unwrap(), Answer::SkipAll);
    assert!(app.conflict().is_none());
    release.send(()).unwrap();
    settle(&mut app);
}

#[test]
fn two_real_extractions_finish_with_their_own_results() {
    let room = Room::new();
    let first = room.archive(None, false);
    let second_dir = room.path("second-src");
    std::fs::create_dir_all(&second_dir).unwrap();
    std::fs::write(second_dir.join("c.txt"), b"third contents").unwrap();
    let second = room.path("second.zip");
    compress(
        &second,
        &[second_dir],
        Format::Zip,
        Codec::Deflate,
        Level::NORMAL,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    let mut app = AppController::new(Settings::default());
    app.run_job(Job::Extract {
        archives: vec![first.clone()],
        dest: Destination::Subfolder,
        password: None,
    });
    settle_until(&mut app, |app| app.state.tasks.len() == 1);
    app.run_job(Job::Extract {
        archives: vec![second.clone()],
        dest: Destination::Subfolder,
        password: None,
    });
    settle_until(&mut app, |app| app.state.tasks.len() == 2);
    settle(&mut app);
    let outcomes: Vec<_> = app
        .state
        .tasks
        .iter()
        .map(|t| (t.status, t.result.clone()))
        .collect();
    assert!(
        outcomes
            .iter()
            .all(|(status, _)| *status == TaskStatus::Done),
        "{outcomes:?}"
    );
    assert!(room
        .path(&format!("{}/source/a.txt", archive_stem(&first)))
        .exists());
    assert!(room.path("second/second-src/c.txt").exists());
}

#[test]
fn extractions_into_the_same_folder_take_turns() {
    let mut app = AppController::new(Settings::default());
    let (a, release_a, started_a) = gate();
    let (b, release_b, started_b) = gate();
    let (c, release_c, started_c) = gate();
    let into = |work, archive: &str, folder: &str| {
        Task::new("Extract", "x", work)
            .reading([PathBuf::from(archive)])
            .filling([PathBuf::from(folder)])
    };
    let first = app.enqueue(into(a, "/tmp/q/one.zip", "/tmp/q"));
    let nested = app.enqueue(into(b, "/tmp/q/two.zip", "/tmp/q/two"));
    let apart = app.enqueue(into(c, "/tmp/q/one.zip", "/tmp/q-apart"));
    started_a.recv().unwrap();
    started_c.recv().unwrap();
    assert_eq!(status(&app, first), TaskStatus::Running);
    assert_eq!(status(&app, nested), TaskStatus::Queued);
    assert_eq!(status(&app, apart), TaskStatus::Running);
    release_a.send(()).unwrap();
    settle_until(&mut app, |app| status(app, first) == TaskStatus::Done);
    assert_eq!(status(&app, nested), TaskStatus::Running);
    started_b.recv().unwrap();
    release_b.send(()).unwrap();
    release_c.send(()).unwrap();
    settle(&mut app);
}

#[test]
fn an_extraction_fills_the_folder_it_extracts_into() {
    let archive = PathBuf::from("/tmp/dl/pack.zip");
    let job = |dest| Job::Extract {
        archives: vec![archive.clone()],
        dest,
        password: None,
    };
    let (reads, writes, beside) = touched_by(&job(Destination::Beside));
    assert_eq!(reads, vec![archive.clone()]);
    assert!(writes.is_empty());
    assert_eq!(beside, vec![PathBuf::from("/tmp/dl")]);
    let (_, _, sub) = touched_by(&job(Destination::Subfolder));
    assert_eq!(sub, vec![PathBuf::from("/tmp/dl/pack")]);
}

#[test]
fn only_a_large_copy_to_the_clipboard_gets_a_row_in_operations() {
    assert!(super::copies_quietly(0));
    assert!(super::copies_quietly(5 << 20));
    assert!(!super::copies_quietly(64 << 20));
    assert!(!super::copies_quietly(3 << 30));
}

#[test]
fn a_cut_that_has_not_been_pasted_can_be_taken_back() {
    let mut app = AppController::new(Settings::default());
    assert!(app.cancel_cut().is_none());
    let cut = |name: &str| Cut {
        archive: PathBuf::from("/tmp/cut.zip"),
        paths: vec![PathBuf::from(format!("/tmp/clip/{name}"))],
        names: vec![name.into()],
        witness: PathBuf::from("/tmp/clip.cut"),
        seen: None,
    };
    app.state.cut_names.insert("a.txt".into());
    app.state.cut_pending = Some(cut("a.txt"));
    assert_eq!(
        app.cancel_cut(),
        Some(vec![PathBuf::from("/tmp/clip/a.txt")])
    );
    assert!(app.state.cut_pending.is_none());
    assert!(app.state.cut_names.is_empty());
    // One still being prepared is taken back too, so it cannot arm later.
    app.state.cut_armed = Some((7, cut("b.txt")));
    assert!(app.cancel_cut().is_some());
    assert!(app.state.cut_armed.is_none());
}

#[test]
fn only_the_copy_that_staged_a_cut_can_arm_it() {
    let mut app = AppController::new(Settings::default());
    let ready: fn() -> Work = || {
        Box::new(|tx, _, _, _| {
            let _ = tx.send(Message::CutReady);
            let _ = tx.send(Message::Done(String::new()));
        })
    };
    let cut = Cut {
        archive: PathBuf::from("/tmp/cut.zip"),
        paths: vec![PathBuf::from("/tmp/clip/a.txt")],
        names: vec!["a.txt".into()],
        witness: PathBuf::from("/tmp/clip.cut"),
        seen: None,
    };
    let (older, release, started) = gate();
    let older = app.enqueue(Task::new("Cut", "old", older));
    started.recv().unwrap();
    app.state.cut_armed = Some((older + 100, cut));
    let stray = app.enqueue(Task::new("Cut", "stray", ready()));
    release.send(()).unwrap();
    settle(&mut app);
    assert_eq!(status(&app, stray), TaskStatus::Done);
    assert!(app.state.cut_pending.is_none());
    assert!(app.state.cut_armed.is_some());

    let (_, cut) = app.state.cut_armed.take().unwrap();
    let mine = app.enqueue(Task::new("Cut", "mine", ready()));
    app.state.cut_armed = Some((mine, cut));
    settle(&mut app);
    assert!(app.state.cut_armed.is_none());
    assert_eq!(
        app.state.cut_pending.as_ref().map(|c| c.names.clone()),
        Some(vec!["a.txt".to_string()])
    );
}

#[test]
fn a_cut_that_never_reached_the_clipboard_stops_fading_its_rows() {
    let mut app = AppController::new(Settings::default());
    let failing: Work = Box::new(|tx, _, _, _| {
        let _ = tx.send(Message::Failed("disk full".into()));
    });
    let id = app.enqueue(Task::new("Cut", "a", failing));
    app.state.cut_names.insert("a.txt".into());
    app.state.cut_armed = Some((
        id,
        Cut {
            archive: PathBuf::from("/tmp/cut.zip"),
            paths: vec![PathBuf::from("/tmp/clip/a.txt")],
            names: vec!["a.txt".into()],
            witness: PathBuf::from("/tmp/clip.cut"),
            seen: None,
        },
    ));
    settle(&mut app);
    assert!(app.state.cut_armed.is_none());
    assert!(app.state.cut_pending.is_none());
    assert!(app.state.cut_names.is_empty());
}

#[test]
fn taking_back_a_cut_still_being_prepared_stops_it() {
    let mut app = AppController::new(Settings::default());
    let (work, release, started) = gate();
    let id = app.enqueue(Task::new("Cut", "a", work));
    started.recv().unwrap();
    app.state.cut_armed = Some((
        id,
        Cut {
            archive: PathBuf::from("/tmp/cut.zip"),
            paths: vec![PathBuf::from("/tmp/clip/a.txt")],
            names: vec!["a.txt".into()],
            witness: PathBuf::from("/tmp/clip.cut"),
            seen: None,
        },
    ));
    assert!(app.cancel_cut().is_some());
    let task = app.state.tasks.iter().find(|t| t.id == id).unwrap();
    assert!(task.stop.load(std::sync::atomic::Ordering::Relaxed));
    release.send(()).unwrap();
    settle(&mut app);
}

#[test]
fn leaving_for_the_disk_forgets_a_cut_out_of_the_archive() {
    let room = Room::new();
    let mut app = AppController::new(Settings::default());
    app.state.cut_names.insert("a.txt".into());
    app.state.cut_pending = Some(Cut {
        archive: PathBuf::from("/tmp/cut.zip"),
        paths: vec![PathBuf::from("/tmp/clip/a.txt")],
        names: vec!["a.txt".into()],
        witness: PathBuf::from("/tmp/clip.cut"),
        seen: None,
    });
    app.browse_disk(&room.0);
    assert!(app.state.cut_pending.is_none());
    assert!(app.state.cut_names.is_empty());
}

// The window wrote every .tar and .tar.gz entry dated 1970.
#[test]
fn a_tar_made_in_the_window_keeps_the_dates_of_its_files() {
    let room = Room::new();
    let source = room.path("dated");
    std::fs::create_dir_all(&source).unwrap();
    let file = source.join("a.txt");
    std::fs::write(&file, b"a").unwrap();
    let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_600_000_000);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .unwrap()
        .set_modified(when)
        .unwrap();
    for format in [Format::Tar, Format::TarGz, Format::TarXz] {
        let archive = room.path(&format!("dated.{}", format.extension()));
        crate::archive_ops::compress(
            &archive,
            std::slice::from_ref(&source),
            format,
            arca_core::Codec::Deflate,
            arca_core::Level::NORMAL,
            &|_, _, _| true,
            (None, false),
        )
        .unwrap();
        let (entries, _) =
            crate::archive_ops::list_entries(&archive, None, &|_, _, _| true).unwrap();
        let entry = entries.iter().find(|e| e.name.ends_with("a.txt")).unwrap();
        assert_eq!(entry.mtime, Some(1_600_000_000), "{format:?}");
    }
}

// A tar.xz compresses the whole stream, so the saving is the file against
// what it holds; summing the entries said 0% for every one of them.
#[test]
fn a_compressed_tar_says_how_much_its_file_saved() {
    let room = Room::new();
    let source = room.path("source");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("a.txt"), "the same line again\n".repeat(5000)).unwrap();
    let archive = room.path("saved.tar.xz");
    crate::archive_ops::compress(
        &archive,
        &[source],
        Format::TarXz,
        arca_core::Codec::Deflate,
        arca_core::Level::NORMAL,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    let mut app = AppController::new(Settings::default());
    app.open_with_password(archive.clone(), None);
    settle(&mut app);
    let bytes = std::fs::metadata(&archive).unwrap().len();
    let summary = app.summary();
    assert!(summary.contains(&human(bytes)), "{summary}");
    assert!(!summary.contains(" 0.0%"), "{summary}");
}

#[test]
fn a_rewrite_that_failed_behind_keeps_the_reread_of_the_one_before() {
    let room = Room::new();
    let archive = room.archive(None, false);
    let mut app = AppController::new(Settings::default());
    app.open_with_password(archive.clone(), None);
    settle(&mut app);
    assert!(!app.state.entries.is_empty());
    app.state.entries.clear();

    let (a, release_a, started_a) = gate();
    let mut first = Task::new("Rename", "x", a).writing([archive.clone()]);
    first.reread_after = Some((archive.clone(), None, String::new()));
    let first = app.enqueue(first);
    let (b, release_b, started_b) = gate();
    let second = app.enqueue(Task::new("Delete", "x", b).writing([archive.clone()]));
    started_a.recv().unwrap();
    release_a.send(()).unwrap();
    settle_until(&mut app, |app| status(app, first) == TaskStatus::Done);
    started_b.recv().unwrap();
    assert!(
        app.state.reread_queued.is_some(),
        "kept while the archive is busy"
    );
    assert!(app.state.entries.is_empty());
    app.cancel_task(second);
    release_b.send(()).unwrap();
    settle(&mut app);
    assert_eq!(status(&app, second), TaskStatus::Stopped);
    assert!(app.state.reread_queued.is_none());
    assert!(
        !app.state.entries.is_empty(),
        "the first rewrite was reread"
    );
}

#[test]
fn a_finished_rewrite_does_not_pull_the_window_back() {
    let mut app = AppController::new(Settings::default());
    let there = PathBuf::from("/tmp/there.zip");
    let here = PathBuf::from("/tmp/here.zip");
    app.state.archive = Some(there.clone());
    let (a, release, started) = gate();
    let mut task = Task::new("Rename", "there", a).writing([there.clone()]);
    task.reread_after = Some((there, None, String::new()));
    let id = app.enqueue(task);
    started.recv().unwrap();
    app.state.archive = Some(here.clone());
    release.send(()).unwrap();
    settle(&mut app);
    assert_eq!(status(&app, id), TaskStatus::Done);
    assert!(app.state.reread_queued.is_none());
    assert_eq!(app.state.archive, Some(here));
    assert!(!app.state.busy);
}

#[test]
fn a_worker_that_dies_without_a_word_fails_its_row() {
    let mut app = AppController::new(Settings::default());
    let archive = PathBuf::from("/tmp/dies.zip");
    let dies: Work = Box::new(|_, _, _, _| panic!("worker fell over"));
    let id = app.enqueue(Task::new("Delete", "dies", dies).writing([archive.clone()]));
    let (b, release, started) = gate();
    let next = app.enqueue(Task::new("Add", "dies", b).writing([archive]));
    settle_until(&mut app, |app| status(app, id) == TaskStatus::Failed);
    assert_eq!(app.task(id).unwrap().result, app.s().task_lost);
    started.recv().unwrap();
    assert_eq!(status(&app, next), TaskStatus::Running);
    release.send(()).unwrap();
    settle(&mut app);
}

#[test]
fn an_update_check_that_ends_without_an_answer_stops_being_waited_for() {
    let mut app = AppController::new(Settings::default());
    let (tx, rx) = channel();
    app.state.update_rx = Some(rx);
    app.receive();
    assert!(app.state.update_rx.is_some());
    drop::<Sender<Result<Option<Release>, ()>>>(tx);
    app.receive();
    assert!(app.state.update_rx.is_none());
    assert!(app.state.update.is_none());
}

#[test]
fn an_edit_can_still_be_undone_after_the_archive_is_read_again() {
    let room = Room::new();
    let source = room.path("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.txt"), b"first contents").unwrap();
    fs::write(source.join("b.txt"), b"second contents").unwrap();
    let archive = room.path("edit.zip");
    crate::archive_ops::compress(
        &archive,
        &[source],
        crate::Format::Zip,
        Codec::Deflate,
        Level::NORMAL,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    let mut app = AppController::new(Settings::default());
    app.open_with_password(archive.clone(), None);
    settle(&mut app);
    let before = app.state.entries.len();
    let name = app
        .state
        .entries
        .iter()
        .find(|entry| entry.name.ends_with("a.txt"))
        .unwrap()
        .name
        .clone();
    app.run_job(Job::Delete {
        archive: archive.clone(),
        names: vec![name],
        password: None,
    });
    settle(&mut app);
    assert_eq!(app.state.entries.len(), before - 1);
    assert!(app.state.undo.is_some());
    app.undo_last();
    settle(&mut app);
    assert_eq!(app.state.entries.len(), before);
}

fn edited_archive(room: &Room) -> (AppController, PathBuf) {
    let source = room.path("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.txt"), b"first contents").unwrap();
    fs::write(source.join("b.txt"), b"second contents").unwrap();
    let archive = room.path("edit.zip");
    crate::archive_ops::compress(
        &archive,
        &[source],
        crate::Format::Zip,
        Codec::Deflate,
        Level::NORMAL,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    let mut app = AppController::new(Settings::default());
    app.open_with_password(archive.clone(), None);
    settle(&mut app);
    delete_named(&mut app, &archive, "a.txt");
    (app, archive)
}

fn delete_named(app: &mut AppController, archive: &Path, leaf: &str) {
    let name = app
        .state
        .entries
        .iter()
        .find(|entry| entry.name.ends_with(leaf))
        .unwrap()
        .name
        .clone();
    app.run_job(Job::Delete {
        archive: archive.to_path_buf(),
        names: vec![name],
        password: None,
    });
    settle(app);
}

#[test]
fn leaving_an_edited_archive_removes_the_version_kept_for_undo() {
    let room = Room::new();
    let (mut app, archive) = edited_archive(&room);
    let kept = crate::archive_ops::undo_path(&archive);
    assert!(kept.exists());
    app.browse_disk(&room.path(""));
    assert!(app.state.undo.is_none());
    assert!(!kept.exists());
    assert!(archive.exists());
}

#[test]
fn closing_the_window_removes_the_version_kept_for_undo() {
    let room = Room::new();
    let (mut app, archive) = edited_archive(&room);
    let kept = crate::archive_ops::undo_path(&archive);
    assert!(kept.exists());
    app.drop_undo();
    assert!(!kept.exists());
}

#[test]
fn the_version_kept_for_undo_stays_when_it_is_the_only_copy_left() {
    let room = Room::new();
    let (mut app, archive) = edited_archive(&room);
    let kept = crate::archive_ops::undo_path(&archive);
    std::fs::remove_file(&archive).unwrap();
    app.drop_undo();
    assert!(kept.exists());
}

#[test]
fn a_second_edit_keeps_one_step_to_undo() {
    let room = Room::new();
    let (mut app, archive) = edited_archive(&room);
    let after_first = app.state.entries.len();
    delete_named(&mut app, &archive, "b.txt");
    assert!(crate::archive_ops::undo_path(&archive).exists());
    app.undo_last();
    settle(&mut app);
    assert_eq!(app.state.entries.len(), after_first);
    assert!(!crate::archive_ops::undo_path(&archive).exists());
}

#[test]
fn an_edit_that_failed_offers_nothing_to_undo() {
    let room = Room::new();
    let source = room.path("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.txt"), b"first contents").unwrap();
    let archive = room.path("broken.zip");
    crate::archive_ops::compress(
        &archive,
        &[source],
        crate::Format::Zip,
        Codec::Deflate,
        Level::NORMAL,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    let mut app = AppController::new(Settings::default());
    app.open_with_password(archive.clone(), None);
    settle(&mut app);
    let stale = crate::archive_ops::undo_path(&archive);
    fs::write(&stale, b"left over from another session").unwrap();
    fs::write(&archive, b"no longer a zip").unwrap();
    app.run_job(Job::Delete {
        archive: archive.clone(),
        names: vec!["source/a.txt".into()],
        password: None,
    });
    settle(&mut app);
    assert!(app.state.error);
    assert!(app.state.undo.is_none());
    app.undo_last();
    assert_eq!(fs::read(&archive).unwrap(), b"no longer a zip");
}

#[test]
fn undoing_puts_back_an_archive_a_rewrite_left_missing() {
    let room = Room::new();
    let (mut app, archive) = edited_archive(&room);
    let after = app.state.entries.len();
    fs::remove_file(&archive).unwrap();
    app.undo_last();
    settle(&mut app);
    assert!(archive.exists());
    assert!(!app.state.error, "{}", app.state.notice);
    assert_eq!(app.state.entries.len(), after + 1);
}

#[test]
fn opening_an_archive_can_be_given_up_on() {
    let room = Room::new();
    let source = room.path("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.txt"), b"contents").unwrap();
    let archive = room.path("slow.zip");
    crate::archive_ops::compress(
        &archive,
        &[source],
        crate::Format::Zip,
        Codec::Deflate,
        Level::NORMAL,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    let mut app = AppController::new(Settings::default());
    app.browse_disk(&room.path(""));
    settle(&mut app);
    app.open_with_password(archive.clone(), None);
    assert!(app.state.listing);
    app.cancel_opening();
    assert!(!app.state.listing && !app.state.busy);
    assert!(app.state.channel.is_none());
    std::thread::sleep(Duration::from_millis(100));
    app.receive();
    assert!(app.on_disk(), "the window went back to the folder");
    assert_ne!(app.state.archive.as_ref(), Some(&archive));
}

#[test]
fn stopping_a_task_that_waits_on_a_question_lets_it_go() {
    let mut app = AppController::new(Settings::default());
    let (answered_tx, answered_rx) = channel();
    let asker: Work = Box::new(move |tx, replies, _, _| {
        let _ = tx.send(Message::Conflict("there.txt".into()));
        let answer = replies.recv().unwrap_or(Answer::Cancel);
        let _ = answered_tx.send(answer);
        let _ = tx.send(Message::Failed(arca_core::Error::Cancelled.to_string()));
    });
    let asking = app.enqueue(Task::new("Extract", "a", asker));
    settle_until(&mut app, |app| app.conflict().is_some());
    app.cancel_task(asking);
    assert!(app.conflict().is_none());
    assert_eq!(
        answered_rx.recv_timeout(Duration::from_secs(10)).unwrap(),
        Answer::Cancel
    );
    settle(&mut app);
    assert_eq!(status(&app, asking), TaskStatus::Stopped);
}

fn tick(app: &mut AppController, picked: &[usize]) {
    let count = app.state.entries.len();
    app.state.active_pane_mut().checked = (0..count).map(|i| picked.contains(&i)).collect();
}

fn position(app: &AppController, name: &str) -> usize {
    app.state
        .entries
        .iter()
        .position(|entry| entry.name == name)
        .unwrap()
}

#[test]
fn a_cut_is_not_armed_when_taking_out_by_name_would_take_more_than_lands() {
    let room = Room::new();
    let archive = room.path("names.zip");
    let mut w = arca_zip::ZipWriter::new(fs::File::create(&archive).unwrap());
    for (name, data) in [
        ("dup.txt", &b"first"[..]),
        ("dup.txt", b"second"),
        ("Case.txt", b"upper"),
        ("case.txt", b"lower"),
        ("x:y.txt", b"colon"),
        ("x_y.txt", b"underscore"),
        ("alone.txt", b"alone"),
    ] {
        w.add(name, data, Codec::Store, Level::STORE, None).unwrap();
    }
    w.finish().unwrap();
    let mut app = AppController::new(Settings::default());
    app.open_with_password(archive, None);
    settle(&mut app);
    let dir = room.path("clip");
    let at = |app: &AppController, name| position(app, name);

    let alone = at(&app, "alone.txt");
    tick(&mut app, &[alone]);
    assert!(app.cut_lands_whole(&dir));

    let dup = at(&app, "dup.txt");
    tick(&mut app, &[dup]);
    assert!(!app.cut_lands_whole(&dir), "the other dup.txt would go too");

    let cases = [at(&app, "Case.txt"), at(&app, "case.txt")];
    tick(&mut app, &cases);
    assert_eq!(
        app.cut_lands_whole(&dir),
        cfg!(not(any(windows, target_os = "macos")))
    );
    tick(&mut app, &cases[..1]);
    assert!(app.cut_lands_whole(&dir));

    let colons = [at(&app, "x:y.txt"), at(&app, "x_y.txt")];
    tick(&mut app, &colons);
    assert_eq!(app.cut_lands_whole(&dir), cfg!(not(windows)));
}

fn tar_header(name: &str, kind: u8, size: usize, link: &str) -> Vec<u8> {
    let mut h = vec![0u8; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[100..107].copy_from_slice(b"0000644");
    h[108..115].copy_from_slice(b"0000000");
    h[116..123].copy_from_slice(b"0000000");
    h[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
    h[136..147].copy_from_slice(b"00000000000");
    h[156] = kind;
    h[157..157 + link.len()].copy_from_slice(link.as_bytes());
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[148..156].fill(b' ');
    let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    h
}

#[test]
fn a_cut_of_a_link_stays_a_copy_because_it_never_lands_as_a_file() {
    let room = Room::new();
    let archive = room.path("links.tar");
    let mut tar = tar_header("a.txt", b'0', 5, "");
    tar.extend(b"hello");
    tar.resize(1024, 0);
    tar.extend(tar_header("link.txt", b'2', 0, "a.txt"));
    tar.resize(tar.len() + 1024, 0);
    fs::write(&archive, tar).unwrap();
    let mut app = AppController::new(Settings::default());
    app.open_with_password(archive.clone(), None);
    settle(&mut app);
    for (name, whole) in [("a.txt", true), ("link.txt", false)] {
        let dir = room.path(&format!("clip-{whole}"));
        let picked = position(&app, name);
        tick(&mut app, &[picked]);
        assert!(app.cut_lands_whole(&dir));
        let wanted = app.state.active_pane().checked.clone();
        let _ = extract(
            &archive,
            &dir,
            &wanted,
            &|_, _, _| true,
            &|_| Answer::Replace,
            None,
        );
        assert_eq!(
            super::landed_whole(&app.picked_files(&dir)),
            whole,
            "{name}"
        );
    }
}

#[test]
fn a_cut_only_takes_entries_out_when_the_paste_and_nothing_else_took_the_copies() {
    let room = Room::new();
    let source = room.path("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.txt"), b"first").unwrap();
    fs::write(source.join("b.txt"), b"second").unwrap();
    let make = |name: &str| {
        let archive = room.path(name);
        crate::archive_ops::compress(
            &archive,
            std::slice::from_ref(&source),
            crate::Format::Zip,
            Codec::Deflate,
            Level::NORMAL,
            &|_, _, _| true,
            (None, false),
        )
        .unwrap();
        archive
    };
    // The witness swept away with the copies, the archive changed since,
    // and a real paste.
    for (case, witnessed, changed, taken) in [
        ("swept", false, false, false),
        ("changed", true, true, false),
        ("pasted", true, false, true),
    ] {
        let archive = make(&format!("{case}.zip"));
        let mut app = AppController::new(Settings::default());
        app.open_with_password(archive.clone(), None);
        settle(&mut app);
        let before = app.state.entries.len();
        let name = app.state.entries[position(&app, "source/a.txt")]
            .name
            .clone();
        let witness = room.path(&format!("{case}.cut"));
        if witnessed {
            super::leave_witness(&witness).unwrap();
        }
        let seen = super::archive_seen(&archive);
        if changed {
            let mut file = fs::OpenOptions::new().append(true).open(&archive).unwrap();
            std::io::Write::write_all(&mut file, b"x").unwrap();
        }
        app.state.cut_names.insert(name.clone());
        app.state.cut_pending = Some(Cut {
            archive: archive.clone(),
            paths: vec![room.path(&format!("{case}-gone/a.txt"))],
            names: vec![name],
            witness,
            seen,
        });
        app.cut_landed();
        settle(&mut app);
        assert!(app.state.cut_pending.is_none(), "{case}");
        let after = app.state.entries.len();
        assert_eq!(after < before, taken, "{case}: {before} -> {after}");
    }
}

// Ctrl+X, then a paste the way the Explorer does it: the files on the
// clipboard are moved out of the folder Arca put them in.
#[cfg(windows)]
#[test]
#[ignore = "takes over the system clipboard"]
fn a_cut_pasted_by_the_explorer_lands_whole_and_leaves_the_archive() {
    let room = Room::new();
    let dest = room.path("dest");
    fs::create_dir_all(&dest).unwrap();
    let paste = || {
        let (paths, cut) = crate::clipboard::taken();
        for path in &paths {
            fs::rename(path, dest.join(path.file_name().unwrap())).unwrap();
        }
        cut
    };

    let source = room.path("source");
    fs::create_dir_all(&source).unwrap();
    fs::write(source.join("a.txt"), b"first").unwrap();
    fs::write(source.join("b.txt"), b"second").unwrap();
    let archive = room.path("cut.zip");
    crate::archive_ops::compress(
        &archive,
        std::slice::from_ref(&source),
        crate::Format::Zip,
        Codec::Deflate,
        Level::NORMAL,
        &|_, _, _| true,
        (None, false),
    )
    .unwrap();
    let mut app = AppController::new(Settings::default());
    app.open_with_password(archive.clone(), None);
    settle(&mut app);
    let picked = position(&app, "source/a.txt");
    tick(&mut app, &[picked]);
    app.copy_to_clipboard(true);
    settle(&mut app);
    assert!(app.state.cut_pending.is_some(), "{}", app.state.notice);
    assert!(paste());
    app.cut_landed();
    settle(&mut app);
    assert_eq!(fs::read(dest.join("a.txt")).unwrap(), b"first");
    let names: Vec<_> = app.state.entries.iter().map(|e| e.name.clone()).collect();
    assert!(!names.contains(&"source/a.txt".to_string()), "{names:?}");
    assert!(names.contains(&"source/b.txt".to_string()), "{names:?}");

    let dup = room.path("dup.zip");
    let mut w = arca_zip::ZipWriter::new(fs::File::create(&dup).unwrap());
    for data in [&b"one"[..], b"two"] {
        w.add("dup.txt", data, Codec::Store, Level::STORE, None)
            .unwrap();
    }
    w.finish().unwrap();
    app.open_with_password(dup.clone(), None);
    settle(&mut app);
    tick(&mut app, &[0]);
    app.copy_to_clipboard(true);
    settle(&mut app);
    assert!(app.state.cut_pending.is_none());
    let s = crate::i18n::strings(crate::i18n::Lang::En);
    assert_eq!(app.state.notice, s.cut_kept_as_copy);
    assert!(!paste(), "a cut that is kept a copy asks the shell to copy");
    app.cut_landed();
    settle(&mut app);
    assert_eq!(app.state.entries.len(), 2);
    crate::clipboard::clear();
}
