//! Benchmarks for [`Request`] parsing and serialization.
//!
//! Covers the paths touched by the optimization stack: single-pass percent
//! decoding on parse, and single-buffer command-arg encoding plus a single
//! `write_all` per line on the write path.

use std::hint::black_box;

use assuan::Request;
use criterion::{Criterion, criterion_group, criterion_main};

/// Bench `Request::parse` on a fixed line template. The template is copied
/// back into the buffer each iteration so decoding stays idempotent.
fn bench_parse(c: &mut Criterion, name: &str, template: &[u8]) {
    let mut buf = template.to_vec();
    c.bench_function(name, |b| {
        b.iter(|| {
            buf.copy_from_slice(template);
            black_box(Request::parse(&mut buf).unwrap())
        })
    });
}

/// Bench `Request::write_to` on a pre-built request. The sink is cleared
/// (not dropped) each iteration so capacity is reused.
fn bench_write(c: &mut Criterion, name: &str, req: &Request) {
    let mut sink: Vec<u8> = Vec::new();
    c.bench_function(name, |b| {
        b.iter(|| {
            sink.clear();
            black_box(req.write_to(&mut sink).unwrap())
        })
    });
}

fn bench(c: &mut Criterion) {
    // -- parse --
    bench_parse(c, "parse/command_with_args", b"SETDESC hello world");
    bench_parse(c, "parse/command_encoded", b"SETDESC hello%20world");
    bench_parse(c, "parse/data_line", b"D 100%2541");
    bench_parse(c, "parse/simple_command", b"NOP");
    bench_parse(c, "parse/comment", b"# a comment here");

    // -- write --
    bench_write(
        c,
        "write/simple_command",
        &Request::Command {
            name: "GETPIN".into(),
            args: None,
        },
    );
    bench_write(
        c,
        "write/command_with_args",
        &Request::Command {
            name: "SETDESC".into(),
            args: Some("hello world".into()),
        },
    );
    bench_write(
        c,
        "write/data_line",
        &Request::Data(b"hello world".to_vec()),
    );
    bench_write(
        c,
        "write/comment",
        &Request::Comment("a comment here".into()),
    );
}

criterion_group!(request, bench);
criterion_main!(request);
