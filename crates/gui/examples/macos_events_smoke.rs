// SPDX-License-Identifier: AGPL-3.0-or-later
//! Manual read-only smoke for the native event/target adapter.
//!
//! Usage: cargo run -p alterc-gui --features macos-native --example macos_events_smoke -- Finder
//! It only lists windows, observes one window, subscribes to events for 500 ms
//! and prints status. It never clicks, types or changes app state.

use std::time::{Duration, Instant};

use alterc_core::interaction::WindowTarget;
use alterc_gui::{DesktopBackend, EventInterest, MacDesktop, MacOptions, ObserveRequest};

fn main() {
    let app = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "Finder".to_owned());
    let desktop = match MacDesktop::with_options(MacOptions::from_env()) {
        Ok(desktop) => desktop,
        Err(err) => {
            println!("EVENTS_SMOKE init=failed error={err}");
            std::process::exit(1);
        }
    };
    let permissions = desktop.permissions();
    println!(
        "EVENTS_SMOKE app={app} accessibility={} screen_recording={}",
        permissions.accessibility, permissions.screen_recording
    );
    match desktop.list_windows(&app) {
        Ok(windows) => println!(
            "EVENTS_SMOKE windows={} ids={:?}",
            windows.len(),
            windows
                .iter()
                .take(4)
                .map(|w| (w.id.as_str(), w.title.as_deref().unwrap_or("")))
                .collect::<Vec<_>>()
        ),
        Err(err) => println!("EVENTS_SMOKE windows=error {err}"),
    }
    match desktop.observe(&ObserveRequest::new(&app)) {
        Ok(obs) => println!(
            "EVENTS_SMOKE observe snapshot={} elements={} window={}",
            obs.snapshot.0,
            obs.elements.len(),
            obs.window.as_ref().map(|w| w.id.as_str()).unwrap_or("none")
        ),
        Err(err) => println!("EVENTS_SMOKE observe=error {err}"),
    }
    let target = WindowTarget::app(&app);
    match desktop.subscribe_events(&target, EventInterest::all()) {
        Ok(mut stream) => {
            let started = Instant::now();
            let mut events = 0usize;
            while started.elapsed() < Duration::from_millis(500) {
                events += stream.drain(None).len();
                std::thread::sleep(Duration::from_millis(25));
            }
            println!(
                "EVENTS_SMOKE subscribe=ok connected={} events_in_500ms={events}",
                stream.is_connected()
            );
            stream.close();
        }
        Err(err) => {
            println!("EVENTS_SMOKE subscribe=fallback error={err}");
        }
    }
}
