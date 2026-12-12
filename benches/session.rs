//! End-to-end session benchmark.
//!
//! Simulates a pinentry-style conversation: read request lines with
//! [`LineReader`], parse them into [`Request`]s, and write [`Response`]s back
//! to a sink. This exercises the combined hot path (read -> parse -> write)
//! that a real server or client loop drives.

use std::hint::black_box;
use std::io::Cursor;

use assuan::{LineReader, Request, Response};
use criterion::{Criterion, criterion_group, criterion_main};

/// Build a representative pinentry-style request conversation.
fn conversation() -> Vec<u8> {
    let lines: [&[u8]; 9] = [
        b"OPTION numeric",
        b"SETDESC Enter the passphrase",
        b"GETPIN",
        b"SETDESC Confirm the passphrase",
        b"GETPIN",
        b"D secret%20value",
        b"RESET",
        b"HELP",
        b"BYE",
    ];
    let mut v = Vec::new();
    for line in lines {
        v.extend_from_slice(line);
        v.push(b'\n');
    }
    v
}

/// Run one full conversation: read lines, parse requests, write responses.
/// The sink is cleared at the start so capacity is reused across iterations.
fn run(payload: &[u8], sink: &mut Vec<u8>) -> usize {
    sink.clear();
    let mut reader = LineReader::new(Cursor::new(payload));
    let mut total = 0;
    while let Some(line) = reader.read().unwrap() {
        let req = Request::parse(line).unwrap();
        let resp = match req {
            Request::Command { name, .. } if name == "GETPIN" => {
                Response::inquire("PASSPHRASE", "")
            }
            Request::Command { .. } => Response::ok("done"),
            _ => Response::OK,
        };
        total += black_box(resp.write_to(sink).unwrap());
    }
    total
}

fn bench(c: &mut Criterion) {
    let payload = conversation();
    let mut sink: Vec<u8> = Vec::new();
    c.bench_function("session/conversation", |b| {
        b.iter(|| black_box(run(&payload, &mut sink)))
    });
}

criterion_group!(session, bench);
criterion_main!(session);
