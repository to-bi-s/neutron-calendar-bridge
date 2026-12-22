//! The line to the app (crates/app/src/glass.rs has the words): one JSON object per line, in on standard input,
//! out on standard output.

use std::{
    io::{BufRead, Write},
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, channel},
    },
};

use rust_glass::Waker;
use serde_json::{Value as Json, json};

/// What the app said.
pub enum Heard {
    Answer(u64, Result<Json, String>),
    Changed,
    Show(Option<String>, Option<String>),
    Quit,
}

pub struct Link {
    heard: Receiver<Heard>,
    waker: Arc<Mutex<Option<Waker>>>,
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
        let waker: Arc<Mutex<Option<Waker>>> = Arc::default();
        let wake = waker.clone();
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
                } else if message["show"].is_object() {
                    Heard::Show(message["show"]["page"].as_str().map(str::to_string), message["show"]["account"].as_str().map(str::to_string))
                } else if message["quit"] == true {
                    Heard::Quit
                } else {
                    continue;
                };
                if send.send(said).is_err() {
                    return;
                }
                if let Some(waker) = wake.lock().ok().and_then(|waker| waker.clone()) {
                    waker.wake();
                }
            }
            // The app is gone: so is its window.
            let _ = send.send(Heard::Quit);
            if let Some(waker) = wake.lock().ok().and_then(|waker| waker.clone()) {
                waker.wake();
            }
        });
        Link { heard, waker, next: 0, alone: false, _keep: None }
    }

    /// A link to nobody, for a picture.
    pub fn alone() -> Link {
        let (send, heard) = channel();
        Link { heard, waker: Arc::default(), next: 0, alone: true, _keep: Some(send) }
    }

    /// The window's way of being woken when the app says something.
    pub fn wake_with(&self, waker: Option<Waker>) {
        if let Ok(mut held) = self.waker.lock() {
            *held = waker;
        }
    }

    pub fn heard(&self) -> Vec<Heard> {
        self.heard.try_iter().collect()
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
