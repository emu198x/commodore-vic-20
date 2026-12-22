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

The runtime recognises the ROMs in MAME's `vic20` and `vic20p` sets by checksum,
so it finds them in the ROM directory as zips or loose files under any name.

Each crate is versioned on its own and bumps only when it changes. Releases go
through release-plz: merging its release pull request tags the crate and
publishes it.

Licensed GPL-2.0-or-later.
