# VIC-20 board compatibility fixtures

Captured with `emu198x-runtime-commodore-vic-20` at `3f29610e0` before moving the
model-based machine. The retained `examples/board_baseline.rs` is the capture
recipe; never regenerate these fixtures as part of the split.

The four `.state` files were recorded again for snapshot version 9, which
added the VIC-I's fetches and the byte left on the CPU's data bus
([emu198x#1678](https://github.com/emu198x/emu198x/issues/1678)). Version 8
states no longer load. The pixels, audio and frame times are still the ones
captured before the split, and the version 9 recording reproduced all six
files byte for byte. A later version should pass the same check before its
states replace these.

The generated 6502 program is original project code. These files contain no
manufacturer firmware. Both regions capture an in-flight CPU, VIC picture and
audio, both VIA timers, held keyboard/joystick, a low external user-port RX,
independent 3 KiB and BLK1 RAM, and a BLK5 cartridge. Native continuation uses
three real frame boundaries. Host serial/modem queues are not snapshot state.

The runtime time remains zero during the initial debugger instruction steps;
the machine clock has progressed to at least 12,345 cycles. Frame timestamps,
every pixel and audio sample bit, and the whole continued snapshot envelope
are frozen separately. The envelope retains the original cartridge image for
reset, in addition to its live decoded mapping.

Run `cargo test -p emu198x-runtime-commodore-vic-20 --test board_split_compatibility`.

- `commodore-vic-20-ntsc.after.state`: SHA-256 `e315f563e587ba33d542b25603c11218e97238e409023957f72e9fc85347a8e5`
- `commodore-vic-20-ntsc.audio`: SHA-256 `b1585dabc2fbb04fbfd7c5dcf30f5b26ed69a55badf70ef0f54910bf334a4acb`
- `commodore-vic-20-ntsc.pixels`: SHA-256 `0c7534854edec144d67761d74086a1b007e5ec200ba3f911f00e6cbe9a9b3367`
- `commodore-vic-20-ntsc.state`: SHA-256 `23d57657a8c6218f7a4f136de5e66559ae8bf4b907bde219e2fd643288255073`
- `commodore-vic-20-ntsc.times.json`: SHA-256 `ac131d4890b9a9cb95beac58ad97dd2621d8cb306df4259bc2a7fa91f9adcf98`
- `commodore-vic-20-pal.after.state`: SHA-256 `fcc76f3b8daf36971cfe865f0eff28e0aecf0e168ddf0d2d80eaca0247adb376`
- `commodore-vic-20-pal.audio`: SHA-256 `9f30a5cfdf8c7dbba0e6bc011897f97a2fd4b833dfdbe2117c1458d8dd7f88b4`
- `commodore-vic-20-pal.pixels`: SHA-256 `6bfd0ae6956a7aceb183e5f58cf15870de2e836a292d1fb2e7eac529fc58b36d`
- `commodore-vic-20-pal.state`: SHA-256 `2018f909d3b6ce784219e7c48a37997ffdd4d2f78283b554b743cbc7c62df457`
- `commodore-vic-20-pal.times.json`: SHA-256 `98e1c0ca727454514a0c3d39c2f3a58ff77d188a8fd3bf7a89ea0a9faae6ac9d`
