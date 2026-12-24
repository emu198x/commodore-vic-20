# commodore-vic-20

The Commodore VIC-20 family: shared VIC-20 wiring, the NTSC and PAL boards, and the headless runtime.

| Crate | Registry |
|---|---|
| [`emu198x-common-commodore-vic-20`](crates/emu198x-common-commodore-vic-20) | [crates.io](https://crates.io/crates/emu198x-common-commodore-vic-20) |
| [`emu198x-machine-commodore-vic-20-ntsc`](crates/emu198x-machine-commodore-vic-20-ntsc) | [crates.io](https://crates.io/crates/emu198x-machine-commodore-vic-20-ntsc) |
| [`emu198x-machine-commodore-vic-20-pal`](crates/emu198x-machine-commodore-vic-20-pal) | [crates.io](https://crates.io/crates/emu198x-machine-commodore-vic-20-pal) |
| [`emu198x-runtime-commodore-vic-20`](crates/emu198x-runtime-commodore-vic-20) | [crates.io](https://crates.io/crates/emu198x-runtime-commodore-vic-20) |

Part of [Emu198x](https://github.com/emu198x/emu198x), a family of
cycle-accurate retro-computing emulators. Used by the Emu198x Commodore VIC-20 binary and the browser fleet.

The runtime recognises the ROMs in MAME's `vic20`, `vic20p` and `c1541` sets by checksum,
so it finds them in the ROM directory as zips or loose files under any name.

## Tape and disk

| Slot | Takes | Notes |
|---|---|---|
| `tape-1` | `.tap` | Press PLAY with the media transport's start command. Insert it writable for a blank tape that `SAVE` records on. |
| `drive-8` | `.d64`, `.g64` | A 1541 on the serial bus. It needs the drive's own ROM, `1541.rom`; without it there is no drive. |

Both load at the speed of the real machine. A tape or disk stays in through a
reset. `flush_tape_image` and `flush_drive8_image` return what the computer has
written.

A script that types `LOAD"*",8` should let about 100 frames pass after `READY.`
first. The 1541 takes about a second longer to start than the VIC-20, and the
KERNAL waits forever for a drive that is still starting.

The debugger's single step runs the computer alone, so it can't step through a
disk transfer.

Each crate is versioned on its own and bumps only when it changes. Releases go
through release-plz: merging its release pull request tags the crate and
publishes it.

Licensed GPL-2.0-or-later.
