//! The line to the app (crates/app/src/glass.rs has the words): one JSON object per line, in on standard input,
//! out on standard output. (A picture goes out as its line and then its bytes: card.rs.)

use std::{
    io::{BufRead, Write},
    sync::mpsc::{Receiver, Sender, channel},
};

use serde_json::{Value as Json, json};

/// What the app said.
pub enum Heard {
    Answer(u64, Result<Json, String>),
    Changed,
    Quit,
    /// Anything else: where his card stands, what happens in the window (card.rs reads these).
    Said(Json),
}

pub struct Link {
    heard: Receiver<Heard>,
    next: u64,
    /// No app at the other end: a picture is being made (main.rs).
    alone: bool,
    _keep: Option<Sender<Heard>>,
}

/// Says one thing to the app.
pub fn say(message: &Json) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{message}");
    let _ = out.flush();
}

impl Link {
    /// Listens to the app from now on.
    pub fn start() -> Link {
        let (send, heard) = channel();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                let Ok(message) = serde_json::from_str::<Json>(&line) else { continue };
                let said = if let Some(id) = message["answer"].as_u64() {
                    Heard::Answer(id, match message["error"].as_str() {
                        Some(error) => Err(error.to_string()),
                        None => Ok(message["ok"].clone()),
                    })
                } else if message["changed"] == true {
                    Heard::Changed
                } else if message["quit"] == true {
                    Heard::Quit
                } else {
                    Heard::Said(message)
                };
                if send.send(said).is_err() {
                    return;
                }
            }
            // The app is gone: so is this program.
            let _ = send.send(Heard::Quit);
        });
        Link { heard, next: 0, alone: false, _keep: None }
    }

    /// A link to nobody, for a picture.
    pub fn alone() -> Link {
        let (send, heard) = channel();
        Link { heard, next: 0, alone: true, _keep: Some(send) }
    }

    /// What the app has said by now.
    pub fn heard(&self) -> Vec<Heard> {
        self.heard.try_iter().collect()
    }

    /// The app's next word, waited for this long at most.
    pub fn wait(&self, at_most: std::time::Duration) -> Option<Heard> {
        self.heard.recv_timeout(at_most).ok()
    }

    /// Asks the app what the simple window asks through its page; the answer comes as `Heard::Answer` with this number.
    pub fn call(&mut self, name: &str, args: Vec<Json>) -> u64 {
        self.next += 1;
        if !self.alone {
            say(&json!({ "call": self.next, "name": name, "args": args }));
        }
        self.next
    }

    pub fn tell(&self, message: &Json) {
        if !self.alone {
            say(message);
        }
    }
}
