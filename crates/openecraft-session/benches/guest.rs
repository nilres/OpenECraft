//! What a Save costs the window of a session that follows a host as its guest (roadmap 3.14), and the read of a project
//! folder after another program changed its files.
//!
//!     cargo bench -p openecraft-session --bench guest                  # 500 and 2,000 pages
//!     cargo bench -p openecraft-session --bench guest -- 5000          # another size
//!
//! Prints, each the median of 5 runs: the whole save the window made before (every file compared) and the attach after it,
//! the time the window of the guest and the one of the host are held now, how long until the save is told, and the read.
//! No limits. Both sessions are of this program; the folder is a temporary one.

use openecraft_core::engine::{Origin, PropRef, TypedOp, Value, PROJECT};
use openecraft_core::model::Project;
use openecraft_core::sample::{bench_project, BENCH_SEED};
use openecraft_core::store::{ProjectFolder, ProjectFolderStore};
use openecraft_jobs::Runner;
use openecraft_session::session::{FoldTimes, Session};
use std::path::Path;
use std::time::{Duration, Instant};

const RUNS: usize = 5;

fn ms(at: Instant) -> f64 {
    at.elapsed().as_secs_f64() * 1000.0
}

fn median(times: &mut [f64]) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

fn open(manifest: &Path) -> Session {
    let mut s = Session::new(Project::default(), None);
    s.replace(ProjectFolder::open(manifest).unwrap().load().unwrap().project, Some(manifest.display().to_string()), None);
    let hour = Duration::from_secs(3600);
    s.set_fold_times(FoldTimes { idle: hour, longest: hour });
    s.set_runner(Some(Runner::new(|work| drop(std::thread::spawn(work)), || {})));
    s
}

fn rename(s: &mut Session, name: &str) {
    let page = &s.prj.pages[0];
    let op = TypedOp::SetProp { object: page.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(page.name.clone()), after: Value::Text(name.into()) };
    s.edit_ops(Origin::Editor, "rename_page", vec![openecraft_core::engine::Op::Typed(op)]).unwrap();
}

/// Serves both until `done`; the longest call of each.
fn serve(host: &mut Session, guest: &mut Session, done: impl Fn(&Session, &Session) -> bool) -> [f64; 2] {
    let mut longest = [0.0_f64; 2];
    while !done(host, guest) {
        for (s, longest) in [&mut *host, &mut *guest].into_iter().zip(&mut longest) {
            let at = Instant::now();
            s.serve_clients(true);
            s.commit(true);
            *longest = longest.max(ms(at));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    longest
}

fn measure(pages: usize) {
    let dir = std::env::temp_dir().join(format!("openecraft-bench-guest-{pages}-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&dir);
    let manifest = dir.join("plant").join("plant.oecproj");
    ProjectFolderStore::create(&manifest, &bench_project(pages, BENCH_SEED)).unwrap();
    let (mut host, mut guest) = (open(&manifest), open(&manifest));
    assert!(host.is_host() && guest.follows_host());
    rename(&mut host, "Followed");
    serve(&mut host, &mut guest, |_, guest| guest.prj.pages[0].name == "Followed");
    let [mut asked, mut of_guest, mut of_host, mut told, mut read, mut whole, mut attached] = [(); 7].map(|_| Vec::new());
    for run in 0..RUNS {
        rename(&mut guest, &format!("Saved {run}"));
        let start = Instant::now();
        assert!(guest.save_beside());
        asked.push(ms(start));
        let [host_held, guest_held] = serve(&mut host, &mut guest, |_, guest| !guest.is_saving() || guest.save_unmade());
        told.push(ms(start));
        of_host.push(host_held);
        of_guest.push(guest_held);
        assert_eq!(guest.take_saved(), Some(true));
        let at = Instant::now();
        let project = ProjectFolder::open(&manifest).and_then(|f| f.load()).unwrap().project;
        read.push(ms(at));
        assert_eq!(project.pages[0].name, format!("Saved {run}"));
    }
    // As a Save of a guest was before: the window wrote the whole project and attached the folder anew.
    for run in 0..RUNS {
        rename(&mut guest, &format!("Whole {run}"));
        let at = Instant::now();
        ProjectFolderStore::save_to(&manifest, &guest.prj, Some(&mut guest.writer)).unwrap();
        whole.push(ms(at));
        let at = Instant::now();
        guest.attach_store();
        attached.push(ms(at));
        serve(&mut host, &mut guest, |_, guest| !guest.dirty());
    }
    println!(
        "{pages:>5} pages  before: save {:>7.1} ms, attach {:>6.1} ms  now: asked {:>6.2} ms, guest held {:>6.1} ms, host held {:>6.1} ms, told after {:>7.1} ms  read of the folder {:>7.1} ms",
        median(&mut whole), median(&mut attached), median(&mut asked), median(&mut of_guest), median(&mut of_host), median(&mut told), median(&mut read)
    );
    drop(guest);
    drop(host);
    _ = std::fs::remove_dir_all(&dir);
}

fn main() {
    let sizes: Vec<usize> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).map(|a| a.parse().expect("a number of pages")).collect();
    for pages in if sizes.is_empty() { vec![500, 2000] } else { sizes } {
        measure(pages);
    }
}
