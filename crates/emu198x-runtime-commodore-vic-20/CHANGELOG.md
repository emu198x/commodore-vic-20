# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.54.4](https://github.com/emu198x/commodore-vic-20/compare/emu198x-runtime-commodore-vic-20-v0.54.3...emu198x-runtime-commodore-vic-20-v0.54.4) - 2026-12-30

### Added

- load programs from .t64 files

## [0.54.3](https://github.com/emu198x/commodore-vic-20/compare/emu198x-runtime-commodore-vic-20-v0.54.2...emu198x-runtime-commodore-vic-20-v0.54.3) - 2026-12-30

### Performance

- run the VIC-20 with 5% less processor time

## [0.54.2](https://github.com/emu198x/commodore-vic-20/compare/emu198x-runtime-commodore-vic-20-v0.54.1...emu198x-runtime-commodore-vic-20-v0.54.2) - 2026-12-30

### Performance

- run the VIC-20 with up to 58% less processor time

## [0.54.1](https://github.com/emu198x/commodore-vic-20/compare/emu198x-runtime-commodore-vic-20-v0.54.0...emu198x-runtime-commodore-vic-20-v0.54.1) - 2026-12-24

### Added

- load and save tapes and disks on the VIC-20

## [0.54.0](https://github.com/emu198x/commodore-vic-20/compare/emu198x-runtime-commodore-vic-20-v0.53.4...emu198x-runtime-commodore-vic-20-v0.54.0) - 2026-12-22

### Added

- [**breaking**] recognise ROMs by checksum and move to shell 0.45

## [0.53.4](https://github.com/emu198x/commodore-vic-20/compare/emu198x-runtime-commodore-vic-20-v0.53.3...emu198x-runtime-commodore-vic-20-v0.53.4) - 2026-12-22

### Fixed

- return what the VIC left on the bus at empty addresses

### Changed

- First release under the `emu198x-runtime-commodore-vic-20` name. Until now the crate was
  `runtime-commodore-vic-20`, versioned with the Emu198x suite and unpublished.

### Fixed

- ESP-AT TCP links now emit `CLOSED` on peer loss and repeated 2400-baud
  configuration remains idempotent, matching reconnect behaviour on hardware

## [0.2.0](https://github.com/emu198x/emu198x/releases/tag/runtime-commodore-vic-20-v0.2.0) - 2026-06-04

### Added

- *(debug)* disassemble the 6502 family via the Asm198x isa_disasm spec crate
- shared DebugTarget MCP debug tools + MSX/VIC-20 pilot
- *(vic-20)* operational parity — runtime crate, MCP server, shell-backed script

### Other

- *(release)* independent per-machine versioning, baseline 0.2.0
- *(debug)* make the debug-target macros storage-agnostic
- rustfmt the workspace clean
- workspace clippy autofix sweep
