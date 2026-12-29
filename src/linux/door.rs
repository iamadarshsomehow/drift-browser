//! Only in builds for tests: a socket in the data folder. Each line in is a question, each line out its answer as JSON:
//! `{"in":"page","js":".."}` runs a script in the page in front, `{"in":"tell","say":{..}}` gives a command as the interface does,
//! `{"in":"ui"}` is what the interface shows, `{"in":"find","js":"name"}` where a widget is, and anything else the state.

use super::later;
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    path::PathBuf,
    sync::mpsc::channel,
    time::Duration,
};

pub fn open(folder: PathBuf) {
    let path = folder.join("test.sock");
    _ = std::fs::remove_file(&path);
    let Ok(door) = UnixListener::bind(path) else { return };
    std::thread::spawn(move || {
        for mut visitor in door.incoming().flatten() {
            let Ok(reader) = visitor.try_clone().map(BufReader::new) else { continue };
            for line in reader.lines().map_while(Result::ok) {
                let (tx, rx) = channel::<String>();
                let ask: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
                gtk::glib::MainContext::default().invoke(move || later(move |a| a.asked_by_test(&ask, move |said| _ = tx.send(said))));
                let said = rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| "null".into());
                if writeln!(visitor, "{said}").is_err() {
                    break;
                }
            }
        }
    });
}
