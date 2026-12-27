//! Our copy of the PulseAudio client (`desktop/vendor`) goes on after a signal.
#![cfg(target_os = "linux")]
#![allow(unsafe_code, reason = "only libc sends a signal to one thread")]
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

use std::io::BufReader;
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use futures::executor::block_on;
use pulseaudio::Client;
use pulseaudio::protocol::{
    AuthReply, Command, LookupReply, MAX_VERSION, SetClientNameReply, read_command_message,
    write_reply_message,
};

/// Answers what the client asks: who it is, and the number of any source.
fn serve(mut socket: UnixStream) {
    let mut asked = BufReader::new(socket.try_clone().unwrap());
    while let Ok((seq, command)) = read_command_message(&mut asked, MAX_VERSION) {
        match command {
            Command::Auth(_) => {
                let reply = AuthReply {
                    version: MAX_VERSION,
                    ..AuthReply::default()
                };
                write_reply_message(&mut socket, seq, &reply, MAX_VERSION)
            }
            Command::SetClientName(_) => {
                let reply = SetClientNameReply { client_id: 1 };
                write_reply_message(&mut socket, seq, &reply, MAX_VERSION)
            }
            Command::LookupSource(_) => {
                write_reply_message(&mut socket, seq, &LookupReply(7), MAX_VERSION)
            }
            other => panic!("nobody asks for {other:?}"),
        }
        .unwrap();
    }
}

extern "C" fn nothing(_: libc::c_int) {}

fn take_signal() {
    // SAFETY: all zeros is a valid sigaction: no flags, and an empty mask.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = nothing as *const () as usize;
    // SAFETY: the handler does nothing, and the pointers are valid for the call.
    let set = unsafe { libc::sigaction(libc::SIGUSR2, &raw const action, std::ptr::null_mut()) };
    assert_eq!(set, 0);
}

/// To every thread, since the one of the client has no name.
fn interrupt() {
    for thread in std::fs::read_dir("/proc/self/task").unwrap().flatten() {
        let id: libc::pid_t = thread.file_name().to_str().unwrap().parse().unwrap();
        let process = std::process::id().cast_signed();
        // SAFETY: takes numbers only, and a thread that is gone gives an error.
        unsafe { libc::syscall(libc::SYS_tgkill, process, id, libc::SIGUSR2) };
    }
}

#[test]
fn a_signal_does_not_end_the_connection() {
    take_signal();
    let (ours, theirs) = UnixStream::pair().unwrap();
    thread::spawn(move || serve(theirs));
    let client = Client::new_unix(c"audie", ours, None::<&[u8]>).unwrap();
    let ask = || block_on(client.lookup_source_by_name(c"microphone".to_owned()));
    assert_eq!(ask().unwrap(), 7);
    for _ in 0..20 {
        // Long enough for the client to be waiting again.
        thread::sleep(Duration::from_millis(5));
        interrupt();
        assert_eq!(ask().unwrap(), 7);
    }
}
