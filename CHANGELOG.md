# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed

- The outlier threshold was rounded down when converted to TSC ticks, so an
  iteration just below it was reported as an outlier (2999 ns listed under
  `outliers >= 3000 ns`). It is rounded up now, like the histogram bounds.
- A large `--keep`, or a large number of round trips for `c2c`, got the
  process OOM-killed (or aborted with "capacity overflow") while the memory
  for them was filled. They are now part of the check against MemAvailable,
  together with the table each chase cycle is built from (one eighth of the
  buffer size, which the check for the buffers left out), and refused with a
  message.
- `c2c` ignored Ctrl-C (and SIGTERM) until the pair being measured was done,
  which takes long with many round trips per pair. It now stops within
  milliseconds; the pair that was cut short is left out of the matrix.
- Piping the output to a command that stops reading (`memlat ... | head`)
  ended in a panic message and an abort with a core dump. The process now
  ends quietly on SIGPIPE.
- `memlat top ... --json -` drew the live view on stdout, in front of the
  JSON, so the output could not be parsed. With `--json -` the view is now
  drawn on stderr and stdout holds the JSON alone, as documented.
- `top`: a second Ctrl-C right after the first (or Ctrl-C held down) ended
  the process before the display thread had restored the terminal, which
  was left without echo. The terminal is now restored before Ctrl-C gets
  its default action back.
- `top`: Ctrl-C and SIGTERM were ignored while the final report was written
  (they stayed blocked on the main thread), so a long report could only be
  ended with SIGKILL. They end it at once now, as in `benchmark`.
- SIGHUP (the terminal closed, the ssh session dropped) killed the process
  on the spot: `top` left the terminal without echo and on the alternate
  screen, and with `--fifo` the kernel threads stayed at their lifted
  priorities. The hangup now stops the measurement like Ctrl-C, everything
  is restored, and then it ends the process (without a report; under
  `nohup` it is still ignored).
- SIGQUIT (`Ctrl-\`) did the same as the hangup did: `top` left the terminal
  without echo, on the alternate screen and with the cursor hidden, and
  `--fifo` left the kernel threads lifted. It is handled like the hangup
  now: everything is restored first, then the process ends by SIGQUIT (and
  dumps core, if core dumps are enabled).
- `top`: when the terminal on stdin went away without a hangup signal, the
  display thread polled it in a tight loop and kept a CPU busy. It now stops
  asking for keys once the terminal is gone.
- `top`: counts and durations just below a unit boundary were shown with
  four digits (`1000.0k`, `1000ns`, `1000us`). They move to the next unit
  now (`1.0M`, `1.00us`, `1.0ms`).
- An interrupt line shared by several devices was listed under the name of
  the last one only (`21 45 (snd_intel8x0)`); all of them are named now
  (`21 45 (ahci[0000:00:0d.0], snd_intel8x0)`).
- On a machine with a single CPU the system-wide `ERR` and `MIS` counts of
  `/proc/interrupts` were reported as interrupts on CPU 0.
- `c2c --fifo`: when a thread of a pair could not be put on its CPU or given
  its priority, the process exited on the spot and left the kernel threads
  lifted for the run at their raised priorities. They are restored before
  the error ends the run now.
- `top`: Ctrl-Z stopped the process with the terminal still on the alternate
  screen, without echo and with the cursor hidden, and nothing was drawn
  again after `fg`. The view now gives the screen and the terminal settings
  back before the process stops, and takes them again and redraws when it
  is continued (also after `kill -STOP` / `kill -CONT`). The time spent
  stopped shows up as one long iteration, as for any stopped process.
  Continued in the background (`bg`), it stops again as soon as it reaches
  for the terminal, like any full-screen program, and carries on after `fg`.
- Period search: the number of outliers a phase needs to stand out from
  chance was one off for some runs with tens of thousands of outliers (the
  upper tail of the Poisson distribution was computed as 1 minus the lower
  part, which loses the small chances the search asks for). The tail is
  summed directly now.

## [0.2.0] - 2026-11-20

### Added

- The report lists the interrupts and softirqs that ran on each measured
  CPU (and the ping-pong partner) during the measurement, from
  `/proc/interrupts` and `/proc/softirqs`.
- `--tracemark` writes every outlier to the ftrace buffer; `--breaktrace US`
  stops ftrace and the run at the first outlier of at least US
  microseconds, as in cyclictest.
- `--huge auto|2M|1G|none` chooses the buffer pages; 1G hugetlb pages keep
  the TLB out of the picture even for large DRAM buffers, `none` shows what
  it adds.
- `--mem-node N` puts the buffers on a chosen NUMA node, to measure a remote
  node. The report says which node each buffer is on and whether it is the
  measured CPU's own.
- `--json FILE` (or `-` for stdout) writes the whole report as JSON, for
  `benchmark`, `top` and `c2c`, with a `schema` version for scripts.
- README: how to read the report (interrupt sources and their remedies,
  SMIs, periodic outliers, coincidences, core clock).

### Fixed

- Transparent huge pages never applied to the buffer when THP is in
  `madvise` mode: it was populated before the advice, then collapsed by
  khugepaged during the measurement. It is now populated after the advice
  and is on huge pages from the start.
- Freeing a hugetlb buffer whose size was not a multiple of the page size
  failed.
- In `benchmark` the SMI count now starts after the settle phase, so it
  covers the measurement alone.
- CI: clippy lints are shown as annotations (they were hidden by color
  codes), and the code is clean under `clippy -D warnings`.

## [0.1.1] - 2026-11-20

### Fixed

- The static musl build: `sched_param` is no longer built with a struct
  literal, which does not compile against musl.
- Buffers larger than the available memory are refused with a message
  (MemAvailable plus free hugetlb pages) instead of getting the process
  OOM-killed while they are populated.

### Changed

- The report lives in its own module (`report.rs`).
- Every `unsafe` block documents why it is sound, enforced by clippy.
- CI fails on clippy warnings and also runs the tests as a debug build;
  Dependabot keeps the dependencies and actions up to date.

## [0.1.0] - 2026-11-20

First public release.

### Added

- `benchmark`: random pointer chase over an L2 / L3 / DRAM-sized buffer on
  one or more CPUs at once, every iteration timed with the TSC, with a
  histogram, the list of outliers and their `CLOCK_MONOTONIC` timestamps.
- `top`: live terminal view (histogram, max per second, outlier scatter,
  newest outliers) until `q` / Ctrl-C, then the same report.
- `--pingpong CPU`: time cache-line round trips to a partner CPU instead of
  memory accesses.
- `c2c`: core-to-core latency matrix (median and p99 per pair) with the
  sysfs topology.
- Report: periodic patterns in the outlier times, stalls on several CPUs at
  the same instant, SMI count (`MSR_SMI_COUNT`), core clock during the run.
- `--fifo PRIO` (loop as `SCHED_FIFO`, per-CPU kthreads lifted above it),
  `--log FILE` (CSV), `--keep N`, `-V` / `--version`.
- Checks for CPUs that do not exist or are offline, sizes that overflow,
  and a warning when the TSC is not invariant.
- Unit and integration tests, CI (fmt, build, test, clippy, static musl
  build) and release binaries for x86_64 Linux.

[0.2.0]: https://github.com/ionutnechita/ionutnechita-memlat-rs/releases/tag/v0.2.0
[0.1.1]: https://github.com/ionutnechita/ionutnechita-memlat-rs/releases/tag/v0.1.1
[0.1.0]: https://github.com/ionutnechita/ionutnechita-memlat-rs/releases/tag/v0.1.0
