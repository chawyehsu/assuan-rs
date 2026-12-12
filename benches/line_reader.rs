//! Benchmarks for [`LineReader`].
//!
//! Measures buffered line-delimited reading across line sizes. The optimized
//! reader tracks consumed bytes with a cursor and only compacts the buffer when
//! it fills up; the baseline compacted (memmove) on every returned line, making
//! short-line reads quadratic in the payload size.

use std::hint::black_box;
use std::io::Cursor;

use assuan::LineReader;
use criterion::{Criterion, criterion_group, criterion_main};

/// Build a payload of `count` copies of `line`, each terminated by `\n`.
fn payload(line: &[u8], count: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity((line.len() + 1) * count);
    for _ in 0..count {
        v.extend_from_slice(line);
        v.push(b'\n');
    }
    v
}

/// Read every line from a fresh reader, returning the total line bytes.
fn read_all(payload: &[u8]) -> usize {
    let mut reader = LineReader::new(Cursor::new(payload));
    let mut total = 0;
    while let Some(line) = reader.read().unwrap() {
        total += black_box(line.len());
    }
    total
}

fn bench(c: &mut Criterion) {
    let short = payload(b"ab", 2_000);
    let protocol = payload(b"SETDESC hello world", 2_000);
    let long = payload(&[b'x'; 999], 50);

    c.bench_function("short_lines_2b", |b| b.iter(|| black_box(read_all(&short))));
    c.bench_function("protocol_lines_18b", |b| {
        b.iter(|| black_box(read_all(&protocol)))
    });
    c.bench_function("long_lines_999b", |b| b.iter(|| black_box(read_all(&long))));
}

criterion_group!(line_reader, bench);
criterion_main!(line_reader);
