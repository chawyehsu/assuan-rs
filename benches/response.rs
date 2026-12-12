//! Benchmarks for [`Response`] parsing and serialization.
//!
//! Covers the paths touched by the optimization stack: in-place decoding of D
//! lines on parse, and allocation-free ERR/INQUIRE line formatting on the
//! write path.

use std::hint::black_box;

use assuan::{ErrorCode, Response};
use criterion::{Criterion, criterion_group, criterion_main};

/// Bench `Response::parse` on a fixed line template.
fn bench_parse(c: &mut Criterion, name: &str, template: &[u8]) {
    let mut buf = template.to_vec();
    c.bench_function(name, |b| {
        b.iter(|| {
            buf.copy_from_slice(template);
            black_box(Response::parse(&mut buf).unwrap())
        })
    });
}

/// Bench `Response::write_to` on a pre-built response. The sink is cleared
/// (not dropped) each iteration so capacity is reused.
fn bench_write(c: &mut Criterion, name: &str, resp: &Response) {
    let mut sink: Vec<u8> = Vec::new();
    c.bench_function(name, |b| {
        b.iter(|| {
            sink.clear();
            black_box(resp.write_to(&mut sink).unwrap())
        })
    });
}

fn bench(c: &mut Criterion) {
    // -- parse --
    bench_parse(c, "parse/data_line", b"D hello%20world");
    bench_parse(c, "parse/status_line", b"S PROGRESS 1/10");
    bench_parse(c, "parse/err_line", b"ERR 275 unknown command");
    bench_parse(c, "parse/ok_line", b"OK protocol version 1");

    // -- write --
    bench_write(c, "write/ok", &Response::OK);
    bench_write(c, "write/ok_with_msg", &Response::ok("protocol version 1"));
    bench_write(
        c,
        "write/err_no_msg",
        &Response::err(ErrorCode::GENERAL, None),
    );
    bench_write(
        c,
        "write/err_with_msg",
        &Response::err(ErrorCode::ASS_UNKNOWN_CMD, Some("unknown command".into())),
    );
    bench_write(
        c,
        "write/inquire_no_params",
        &Response::inquire("PASSPHRASE", ""),
    );
    bench_write(
        c,
        "write/inquire_with_params",
        &Response::inquire("PASSPHRASE", "key=abc"),
    );
    bench_write(
        c,
        "write/status_line",
        &Response::status("PROGRESS", "1/10"),
    );
}

criterion_group!(response, bench);
criterion_main!(response);
