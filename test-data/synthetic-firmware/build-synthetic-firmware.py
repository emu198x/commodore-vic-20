#!/usr/bin/env python3
"""Build synthetic, fully-free firmware images that prove a machine boots.

Most machines here need their manufacturer's ROM to reach a prompt, and that
ROM cannot be copied to a public CI runner. So the claim that matters most —
"does this machine start at all" — is the one public CI can least often
check.

A synthetic firmware image answers a weaker but real version of it. Every
machine crate takes its ROM as bytes, so the ROM socket can hold code this
project wrote. That proves the reset vector is fetched, the ROM is readable
where the memory map says it is, the CPU executes, the video chip takes its
programming, and a frame reaches the framebuffer.

**It does not prove the manufacturer's firmware boots.** That is a different
and stronger claim, available only where the real ROM may be distributed —
the Sinclair and Amstrad line, which boots its own firmware in CI. The two
should be worded differently wherever they are reported.

## The Commodore VIC-20 images

A KERNAL that sets the VIC's screen and border colour, a control KERNAL that
spins immediately, and zero-filled BASIC and character ROMs.

`--check` rebuilds the images and compares them with the committed files
instead of writing, for CI.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

HERE = Path(__file__).parent

def vic20_kernal() -> bytes:
    """VIC-20 KERNAL socket ($E000-$FFFF).

    `$900F` carries screen colour, video polarity and border colour in one
    byte, so a single store floods both. `$2A` is screen 2 / normal video /
    border 2 — red on both.

    The BASIC and character ROMs are supplied zero-filled. A blank character
    generator matters: every glyph the VIC fetches is then all-background,
    so the text area cannot speckle the frame with whatever uninitialised
    screen RAM happens to hold.
    """
    rom = bytearray(b"\xFF" * 0x2000)
    rom[:9] = bytes([
        0x78,                     # sei
        0xA9, 0x2A,               # lda #$2A
        0x8D, 0x0F, 0x90,         # sta $900F
        0x4C, 0x06, 0xE0,         # jmp $E006
    ])
    rom[0x1FFC:0x1FFE] = bytes([0x00, 0xE0])   # reset vector -> $E000
    return bytes(rom)


def vic20_kernal_control() -> bytes:
    """The same socket, spinning immediately. Renders black."""
    rom = bytearray(b"\xFF" * 0x2000)
    rom[:4] = bytes([0x78, 0x4C, 0x01, 0xE0])   # sei; jmp $E001
    rom[0x1FFC:0x1FFE] = bytes([0x00, 0xE0])
    return bytes(rom)


def zero_rom(size: int) -> bytes:
    return b"\x00" * size


# name -> builder.
IMAGES = {
    "commodore-vic-20-kernal.rom": vic20_kernal,
    "commodore-vic-20-basic.rom": lambda: zero_rom(0x2000),
    "commodore-vic-20-chargen.rom": lambda: zero_rom(0x1000),
    # The control: the same socket, no hardware touched. It renders black,
    # which is what makes the expected colour evidence rather than a value
    # someone liked the look of.
    "commodore-vic-20-kernal-control.rom": vic20_kernal_control,
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out-dir", type=Path, default=HERE)
    parser.add_argument(
        "--check",
        action="store_true",
        help="rebuild and compare with the committed images instead of writing",
    )
    args = parser.parse_args()

    drifted = []
    for name, builder in sorted(IMAGES.items()):
        path = args.out_dir / name
        image = builder()
        if args.check:
            current = path.read_bytes() if path.exists() else b""
            if current != image:
                drifted.append(name)
        else:
            path.write_bytes(image)
            print(f"wrote {path} ({len(image)} bytes)")

    if drifted:
        print(f"synthetic firmware images have drifted: {', '.join(drifted)}", file=sys.stderr)
        print(
            "Run `python3 test-data/synthetic-firmware/build-synthetic-firmware.py` and commit.",
            file=sys.stderr,
        )
        return 1
    if args.check:
        print(f"synthetic firmware images are current ({len(IMAGES)})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
