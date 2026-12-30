//! Shared VIC-20 wiring, statically bound by each concrete regional board.
//!
//! Fresh-write against the workspace pin-driven bus pattern (RULES.md
//! rule 6). The donor at `Emu198x-Oldest/crates/machine-commodore-vic-20/`
//! used the deprecated `emu_core::Bus` callback; the wiring here goes
//! through [`emu198x_mos_6502::M6502`]'s public pin fields.
//!
//! # The VIC-20
//!
//! Commodore's 1981 home-computer launch — the first computer to sell
//! over a million units, designed to a $300 price point with Robert
//! Yannes' MOS 6560/6561 VIC handling both video AND audio on a single
//! chip. Marketed as VIC-20 in North America and VC-20 in Germany;
//! sold under various names worldwide.
//!
//! - **CPU:** MOS 6502 at 1.108 MHz (PAL) / 1.023 MHz (NTSC)
//! - **VIC 6560/6561:** 22 × 23 character display (176 × 184),
//!   3-tone + noise audio, provided by
//!   [`Vic6560`].
//! - **RAM:** 5 KB total (1 KB zero page/stack + 4 KB main at `$1000`),
//!   expandable to 32 KB
//! - **ROMs:** 8 KB Kernal at `$E000`, 8 KB BASIC at `$C000`, 4 KB
//!   character ROM at `$8000` (unlike the C64, BASIC is at `$C000`, not
//!   `$A000` — `$A000-$BFFF` is the BLK5 cartridge block)
//!
//! The VIC chip lives in the dedicated [`emu198x_mos_vic_i`] chip crate
//! (text-mode video plus the three-tone + noise sound sources). Two MOS
//! 6522 VIAs handle
//! I/O: VIA #1 at `$9110-$911F` (RESTORE key → NMI, user port) and
//! VIA #2 at `$9120-$912F` (keyboard scan + Timer 1 → the 60 Hz system
//! IRQ that drives the KERNAL keyboard/jiffy handler). The keyboard
//! matrix hangs off VIA #2: port B drives the columns, port A reads the
//! rows.
//!
//! The Datasette and the serial bus hang off both VIAs. The KERNAL's tape
//! and serial routines and the *VIC-20 Programmer's Reference Guide*
//! (Commodore, 1982) agree on the lines:
//!
//! | Line | Pin |
//! |---|---|
//! | Cassette motor, low to run | VIA #1 CA2 |
//! | Cassette sense, low with a key down | VIA #1 PA6 |
//! | Cassette read, falling edge | VIA #2 CA1 |
//! | Cassette write | VIA #2 PB3 |
//! | Serial ATN out, high to assert | VIA #1 PA7 |
//! | Serial CLK in and DATA in | VIA #1 PA0 and PA1 |
//! | Serial CLK out and DATA out, high to assert | VIA #2 CA2 and CB2 |

pub mod input;
mod keyboard;

pub use emu198x_mos_vic_i::{Vic6560, framebuffer_height, framebuffer_width};
pub use input::Vic20Key;
pub use keyboard::KeyboardState;

use emu198x_commodore_datasette::Datasette;
use emu198x_common_commodore_iec::IecBus;
pub use emu198x_mos_6502::M6502;
use emu198x_mos_via_6522::Via6522;
use format198x_commodore_c64_tap::{TapParseError, TapSystem, TapVideo, encode_tap, parse_tap};
use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

/// VIC-20 model selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Vic20Model {
    Pal,
    Ntsc,
}

/// Which RAM expansion cartridges are plugged into the expansion port.
///
/// The 3K expander (VIC-1210) and the block RAM cartridges (VIC-1110 8K,
/// VIC-1111 16K) are separate products. Either can be plugged into the
/// expansion socket alone, or several together through the VIC-1010 Expansion
/// Module, so their presence is tracked independently rather than derived from
/// a single size.
///
/// An 8K cartridge carries four DIP switches selecting which block it answers:
/// `$2000-$3FFF` (the normal position for BASIC), `$4000-$5FFF`,
/// `$6000-$7FFF` or `$A000-$BFFF`. Two cartridges must never claim the same
/// block. BASIC only follows a continuous program area, so a second 8K has to
/// sit at `$4000` for BASIC to see it.
///
/// Source: Commodore, *Using the 3K, 8K and 16K Memory Expanders* (1982), held
/// as "VIC-1210-1110-1111 Memory Expanders" (Commodore, 1982).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Vic20RamExpansion {
    /// VIC-1210 3K expander at `$0400-$0FFF`.
    pub exp_3k: bool,
    /// BLK1, `$2000-$3FFF`.
    pub blk1: bool,
    /// BLK2, `$4000-$5FFF`.
    pub blk2: bool,
    /// BLK3, `$6000-$7FFF`.
    pub blk3: bool,
    /// BLK5, `$A000-$BFFF` — shared with the cartridge ROM window, where a
    /// ROM cartridge's decode lines win.
    pub blk5: bool,
}

impl Vic20RamExpansion {
    /// Unexpanded 5K machine.
    pub const NONE: Self = Self {
        exp_3k: false,
        blk1: false,
        blk2: false,
        blk3: false,
        blk5: false,
    };
    /// VIC-1210 3K expander on its own.
    pub const EXP_3K: Self = Self {
        exp_3k: true,
        ..Self::NONE
    };
    /// VIC-1110 8K expander in its normal `$2000` position.
    pub const EXP_8K: Self = Self {
        blk1: true,
        ..Self::NONE
    };
    /// VIC-1111 16K expander, BLK1 + BLK2.
    pub const EXP_16K: Self = Self {
        blk1: true,
        blk2: true,
        ..Self::NONE
    };
    /// 24K for BASIC, BLK1 + BLK2 + BLK3.
    pub const EXP_24K: Self = Self {
        blk1: true,
        blk2: true,
        blk3: true,
        ..Self::NONE
    };

    /// Total installed expansion RAM in KiB.
    #[must_use]
    pub const fn total_kib(self) -> usize {
        let mut kib = if self.exp_3k { 3 } else { 0 };
        if self.blk1 {
            kib += 8;
        }
        if self.blk2 {
            kib += 8;
        }
        if self.blk3 {
            kib += 8;
        }
        if self.blk5 {
            kib += 8;
        }
        kib
    }

    /// Address the KERNAL reports as the BASIC program start for this
    /// configuration. BLK1 moves screen memory to `$1000` and BASIC to
    /// `$1200`; the 3K expander alone moves BASIC down to `$0400`. With both
    /// fitted the 3K area is not part of the BASIC program area, so BLK1 wins.
    #[must_use]
    pub const fn basic_start(self) -> u16 {
        if self.blk1 {
            0x1200
        } else if self.exp_3k {
            0x0400
        } else {
            0x1000
        }
    }

    /// Storage slot backing an address, if a block covers it: BLK1, BLK2,
    /// BLK3, BLK5.
    const fn slot_for(addr: u16) -> Option<usize> {
        match addr {
            0x2000..=0x3FFF => Some(0),
            0x4000..=0x5FFF => Some(1),
            0x6000..=0x7FFF => Some(2),
            0xA000..=0xBFFF => Some(3),
            _ => None,
        }
    }

    const fn slot_populated(self, slot: usize) -> bool {
        match slot {
            0 => self.blk1,
            1 => self.blk2,
            2 => self.blk3,
            3 => self.blk5,
            _ => false,
        }
    }

    fn claim(&mut self, slot: usize) -> Result<(), String> {
        let (present, name) = match slot {
            0 => (&mut self.exp_3k, "the 3K area at $0400"),
            1 => (&mut self.blk1, "BLK1 at $2000"),
            2 => (&mut self.blk2, "BLK2 at $4000"),
            3 => (&mut self.blk3, "BLK3 at $6000"),
            _ => (&mut self.blk5, "BLK5 at $A000"),
        };
        if *present {
            return Err(format!("two cartridges claim {name}"));
        }
        *present = true;
        Ok(())
    }

    /// Parse a hardware-shaped expansion spec: `none`, `3k`, `8k`, `16k`,
    /// `24k`, or DIP-switched blocks such as `8k@4000`, joined with `+`
    /// (`3k+8k`, `8k@2000+8k@6000`).
    ///
    /// # Errors
    ///
    /// Returns a readable message for an unknown term, or for two terms
    /// claiming the same block.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let spec = spec.trim().to_ascii_lowercase();
        if spec.is_empty() {
            return Err("empty RAM expansion spec".to_owned());
        }
        if spec == "none" || spec == "0" {
            return Ok(Self::NONE);
        }
        let mut out = Self::NONE;
        for term in spec.split('+') {
            let slots: &[usize] = match term.trim() {
                "3k" => &[0],
                "8k" | "8k@2000" => &[1],
                "8k@4000" => &[2],
                "8k@6000" => &[3],
                "8k@a000" => &[4],
                "16k" => &[1, 2],
                "24k" => &[1, 2, 3],
                other => {
                    return Err(format!(
                        "unknown RAM expansion term `{other}`; expected none, 3k, 8k, 16k, 24k, \
                         or a DIP-switched 8k@2000/8k@4000/8k@6000/8k@a000"
                    ));
                }
            };
            for &slot in slots {
                out.claim(slot)?;
            }
        }
        Ok(out)
    }
}

impl core::fmt::Display for Vic20RamExpansion {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut terms: Vec<String> = Vec::new();
        if self.exp_3k {
            terms.push("3k".to_owned());
        }
        let mut named = [false; 3];
        if self.blk1 {
            if self.blk2 && self.blk3 {
                terms.push("24k".to_owned());
                named = [true, true, true];
            } else if self.blk2 {
                terms.push("16k".to_owned());
                named = [true, true, false];
            } else {
                terms.push("8k".to_owned());
                named[0] = true;
            }
        }
        for (slot, (present, at)) in [
            (self.blk1, "2000"),
            (self.blk2, "4000"),
            (self.blk3, "6000"),
        ]
        .into_iter()
        .enumerate()
        {
            if present && !named[slot] {
                terms.push(format!("8k@{at}"));
            }
        }
        if self.blk5 {
            terms.push("8k@a000".to_owned());
        }
        if terms.is_empty() {
            f.write_str("none")
        } else {
            f.write_str(&terms.join("+"))
        }
    }
}

/// VIC-20 machine.
///
/// Fully serialisable for save-states: the 6502, both 6522 VIAs, the VIC-I,
/// the keyboard matrix, all RAM banks, colour RAM, and the ROMs carry live
/// state so a restore resumes exactly.
#[derive(Serialize, Deserialize)]
pub struct Vic20State {
    cpu: M6502,
    #[serde(with = "BigArray")]
    ram_low: [u8; 0x0400],
    #[serde(with = "BigArray")]
    ram_exp_low: [u8; 0x0C00],
    #[serde(with = "BigArray")]
    ram_main: [u8; 0x1000],
    /// BLK1 `$2000`, BLK2 `$4000`, BLK3 `$6000`, BLK5 `$A000`. A slot holds
    /// 8 KiB when its cartridge is fitted and is empty when it is not.
    ram_blocks: [Vec<u8>; 4],
    expansion: Vic20RamExpansion,
    #[serde(with = "BigArray")]
    colour_ram: [u8; 0x0400],
    char_rom: Vec<u8>,
    basic_rom: Vec<u8>,
    kernal_rom: Vec<u8>,
    /// Statically decoded ROM regions supplied by a generic cartridge.
    cartridge_rom: Vec<(u16, Vec<u8>)>,
    vic: Vic6560,
    keyboard: KeyboardState,
    /// VIA #1 ($9110-$911F): RESTORE key (CA1 → NMI), user port. Its IRQ
    /// output is wired to the 6502 NMI pin.
    via1: Via6522,
    /// VIA #2 ($9120-$912F): keyboard scan (PB columns, PA rows) and the
    /// Timer 1 free-run that generates the 60 Hz system IRQ.
    via2: Via6522,
    model: Vic20Model,
    master_clock: u64,
    frame_count: u64,
    /// DE-9 control-port switch state, active low. Up/down/left/fire sit on
    /// VIA #1 PA2-PA5 (`$9111`); right is the awkward one, on VIA #2 PB7
    /// (`$9120`). `joy_via1_pa` carries the active-low PA2-PA5 pattern (other
    /// bits held high so it merges cleanly); `joy_right_low` is the PB7 line.
    /// Both default to idle and are merged into the VIA input latches each
    /// tick. See the VIC-20 Programmer's Reference Guide control-port table.
    joy_via1_pa: u8,
    joy_right_low: bool,
    /// External level presented at user-port PB0 (pin C). The line idles high,
    /// matching an unattached RS-232 adapter, and is folded through VIA #1's
    /// DDR on every cycle rather than injected into a register read.
    #[serde(default = "default_high")]
    user_port_pb0_input: bool,
    /// The last byte the CPU, or whatever it read, drove onto the data bus.
    /// The bus holds it until something drives it again.
    cpu_bus: u8,
    /// The tape deck on the cassette port.
    datasette: Datasette,
}

/// Fixed motherboard wiring, selected by a concrete board crate.
pub trait Board {
    const MODEL: Vic20Model;
    const PAL: bool;
}
/// Shared wiring bound to one concrete motherboard at compile time.
pub struct Vic20Core<B: Board> {
    state: Vic20State,
    board: std::marker::PhantomData<B>,
}
impl Vic20State {
    #[must_use]
    pub fn model(&self) -> Vic20Model {
        self.model
    }
}
impl<B: Board> Vic20Core<B> {
    /// Accept a live state without reinitialising its chips.
    pub fn from_state(state: Vic20State) -> Result<Self, &'static str> {
        if state.model != B::MODEL
            || state.vic.framebuffer_width() != framebuffer_width(B::PAL)
            || state.vic.framebuffer_height() != framebuffer_height(B::PAL)
        {
            return Err("snapshot video/model does not match this VIC-20 board");
        }
        Ok(Self {
            state,
            board: std::marker::PhantomData,
        })
    }
}
impl<B: Board> Serialize for Vic20Core<B> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.state.serialize(s)
    }
}
impl<'de, B: Board> Deserialize<'de> for Vic20Core<B> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::from_state(Vic20State::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

const fn default_high() -> bool {
    true
}

impl<B: Board> Vic20Core<B> {
    /// Cold-boot installed ROMs and cartridge mappings with the selected hardware.
    #[must_use]
    pub fn cold_boot(&self, expansion: Vic20RamExpansion) -> Self {
        let mut machine = Self::new(
            self.state.kernal_rom.clone(),
            self.state.basic_rom.clone(),
            self.state.char_rom.clone(),
            expansion,
        );
        machine.state.cartridge_rom = self.state.cartridge_rom.clone();
        // The deck has its own keys, so a reset leaves the tape where it is.
        machine.state.datasette = self.state.datasette.clone();
        machine
    }

    /// Create a new VIC-20. ROMs: `kernal` 8 KB, `basic` 8 KB, `char_rom` 4 KB.
    /// `expansion` names the RAM cartridges fitted to the expansion port; each
    /// is independent, so [`Vic20RamExpansion::EXP_8K`] installs BLK1 and
    /// leaves `$0400-$0FFF` as open bus, exactly as a VIC-1110 on its own does.
    pub fn new(
        kernal_rom: Vec<u8>,
        basic_rom: Vec<u8>,
        char_rom: Vec<u8>,
        expansion: Vic20RamExpansion,
    ) -> Self {
        let ram_blocks = core::array::from_fn(|slot| {
            if expansion.slot_populated(slot) {
                vec![0u8; 0x2000]
            } else {
                Vec::new()
            }
        });
        // Run the 6502 reset sequence so the first fetch comes from the KERNAL
        // reset vector ($FFFC). Without this the CPU powers on at PC=$0000,
        // executes the BRK there, and storms in the IRQ/BRK handler instead of
        // cold-starting the KERNAL.
        let mut cpu = M6502::new();
        cpu.reset();
        Self {
            state: Vic20State {
                cpu,
                ram_low: [0; 0x0400],
                ram_exp_low: [0; 0x0C00],
                ram_main: [0; 0x1000],
                ram_blocks,
                expansion,
                colour_ram: [0; 0x0400],
                char_rom,
                basic_rom,
                kernal_rom,
                cartridge_rom: Vec::new(),
                vic: Vic6560::new(B::PAL),
                keyboard: KeyboardState::new(),
                via1: Via6522::new(),
                via2: Via6522::new(),
                model: B::MODEL,
                master_clock: 0,
                frame_count: 0,
                joy_via1_pa: 0xFF,
                joy_right_low: false,
                user_port_pb0_input: true,
                cpu_bus: 0,
                datasette: Datasette::new(),
            },
            board: std::marker::PhantomData,
        }
    }

    /// Set the DE-9 control-port joystick switches (`true` = pressed). The VIC-20
    /// has a single control port: up/down/left/fire land on VIA #1 PA2-PA5 and
    /// right lands on VIA #2 PB7, all active low. The values are merged into the
    /// VIA input latches on the next tick, leaving the IEC, cassette, and
    /// keyboard-column bits untouched.
    #[allow(clippy::fn_params_excessive_bools)]
    pub fn set_joystick(&mut self, up: bool, down: bool, left: bool, right: bool, fire: bool) {
        let mut pa = 0xFFu8;
        for (pressed, bit) in [(up, 0x04), (down, 0x08), (left, 0x10), (fire, 0x20)] {
            if pressed {
                pa &= !bit;
            }
        }
        self.state.joy_via1_pa = pa;
        self.state.joy_right_low = right;
    }

    /// Drive the external level at user-port PB0 (pin C).
    ///
    /// The level reaches VIA #1's port-B input latch on the next machine
    /// cycle. When DDRB0 is configured as an output the VIA's output latch
    /// wins, exactly as it does at the physical pin.
    pub fn set_user_port_pb0(&mut self, high: bool) {
        self.state.user_port_pb0_input = high;
    }

    /// Read the effective logic level at user-port PB0 (pin C), after DDRB.
    #[must_use]
    pub fn user_port_pb0(&self) -> bool {
        self.state.via1.compose_port_b_read(self.state.via1.pb_in) & 0x01 != 0
    }

    /// Read the effective logic level at user-port CB2 (pin M).
    ///
    /// This exposes the VIA pin, not the PCR register encoding, so a host
    /// peripheral observes bit-banged transitions produced by real VIA
    /// execution.
    #[must_use]
    pub fn user_port_cb2(&self) -> bool {
        if self.state.via1.cb2_drive {
            self.state.via1.cb2_out
        } else {
            self.state.via1.cb2
        }
    }

    pub fn run_frame(&mut self) -> u64 {
        self.run_frame_with_user_port(&mut |_| true)
    }

    /// Run one frame while exchanging the physical user-port serial lines on
    /// every CPU cycle. The callback observes CB2 (pin M, computer TX) and
    /// returns the external PB0 level (pin C, computer RX).
    pub fn run_frame_with_user_port<F>(&mut self, exchange: &mut F) -> u64
    where
        F: FnMut(bool) -> bool,
    {
        self.run_native_frame_with_user_port(exchange).0
    }

    /// Complete one VIC field, reporting a defensive timeout explicitly.
    pub fn run_native_frame(&mut self) -> (u64, bool) {
        self.run_native_frame_with_user_port(&mut |_| true)
    }

    /// Same field operation while exchanging physical user-port signals.
    pub fn run_native_frame_with_user_port<F>(&mut self, exchange: &mut F) -> (u64, bool)
    where
        F: FnMut(bool) -> bool,
    {
        let start = self.state.master_clock;
        self.state.vic.take_frame_complete();
        let mut completed = false;
        for _ in 0..200_000 {
            let pb0 = exchange(self.user_port_cb2());
            self.set_user_port_pb0(pb0);
            self.tick_cycle();
            if self.state.vic.take_frame_complete() {
                completed = true;
                break;
            }
        }
        self.state.frame_count += u64::from(completed);
        (self.state.master_clock - start, completed)
    }

    /// Run one native frame on the serial bus.
    ///
    /// `peripherals` runs before every CPU cycle. It gets the user port's CB2
    /// level, the CPU cycles run so far and the bus, brings anything on the
    /// bus up to that time, and returns the external PB0 level.
    pub fn run_native_frame_with_bus<F>(
        &mut self,
        bus: &mut IecBus,
        peripherals: &mut F,
    ) -> (u64, bool)
    where
        F: FnMut(bool, u64, &mut IecBus) -> bool,
    {
        let start = self.state.master_clock;
        self.state.vic.take_frame_complete();
        let mut completed = false;
        for _ in 0..200_000 {
            let pb0 = peripherals(self.user_port_cb2(), self.state.master_clock, bus);
            self.set_user_port_pb0(pb0);
            self.read_serial_inputs(bus);
            self.tick_cycle();
            self.drive_serial_outputs(bus);
            if self.state.vic.take_frame_complete() {
                completed = true;
                break;
            }
        }
        self.state.frame_count += u64::from(completed);
        (self.state.master_clock - start, completed)
    }

    /// Run one native frame on the serial bus, with nothing on the user port.
    ///
    /// This does what [`run_native_frame_with_bus`] does, but calls
    /// `peripherals` only when its result could be seen: when the CPU uses a
    /// chip, and between runs of cycles in which it does not. Each call must
    /// bring everything on the bus up to the CPU cycles it is given, however
    /// many have passed. The bus has not changed since the last call.
    ///
    /// [`run_native_frame_with_bus`]: Self::run_native_frame_with_bus
    pub fn run_native_frame_ahead<F>(
        &mut self,
        bus: &mut IecBus,
        peripherals: &mut F,
    ) -> (u64, bool)
    where
        F: FnMut(u64, &mut IecBus),
    {
        self.set_user_port_pb0(true);
        let start = self.state.master_clock;
        self.state.vic.take_frame_complete();
        let mut completed = false;
        // The frame's first cycle puts the VIAs' outputs on the bus, and its
        // last is the one that completes it. Both are stepped.
        let mut steps = 1;
        // A chip can stay busy for good, so ask less often while one is.
        let mut patience = 1;
        while !completed && self.state.master_clock - start < 200_000 {
            peripherals(self.state.master_clock, bus);
            self.read_serial_inputs(bus);
            let quiet = if steps == 0 { self.quiet_cycles() } else { 0 };
            if quiet == 0 {
                if steps == 0 {
                    steps = patience;
                    patience = (patience * 2).min(64);
                }
                steps -= 1;
                self.tick_cycle();
                completed = self.state.vic.take_frame_complete();
            } else {
                patience = 1;
                self.run_ahead(quiet, bus, peripherals);
            }
            self.drive_serial_outputs(bus);
        }
        self.state.frame_count += u64::from(completed);
        (self.state.master_clock - start, completed)
    }

    /// Run the CPU alone for up to `cycles`, which must all be
    /// [quiet](Self::quiet_cycles), then bring the other chips up to it.
    ///
    /// It stops early at an access to a chip, or a write to memory that is on
    /// show. The chips catch up first, so they see it in its own cycle.
    fn run_ahead<F>(&mut self, cycles: u32, bus: &mut IecBus, peripherals: &mut F)
    where
        F: FnMut(u64, &mut IecBus),
    {
        let displayed = self.state.vic.displayed_blocks();
        self.state.cpu.irq = self.state.via2.irq;
        self.state.cpu.nmi = self.state.via1.irq;
        for ran in 1..=cycles {
            self.state.master_clock += 1;
            self.state.cpu.tick();
            let addr = self.state.cpu.addr;
            let chips_notice = match addr {
                0x9000..=0x93FF => true,
                // The VIC sees the CPU's bottom 8 KiB as its top 8 KiB.
                0x0000..=0x1FFF => !self.state.cpu.rw && displayed >> (8 + (addr >> 10)) & 1 != 0,
                0x9400..=0x97FF => !self.state.cpu.rw,
                _ => false,
            };
            if chips_notice {
                peripherals(self.state.master_clock - 1, bus);
                self.read_serial_inputs(bus);
                self.catch_up(ran);
                self.access_bus();
                return;
            }
            self.access_bus();
        }
        self.catch_up(cycles);
    }

    /// How many of the coming cycles can only count timers, move the raster
    /// and make sound, if the CPU touches no chip.
    fn quiet_cycles(&mut self) -> u32 {
        self.set_input_latches();
        self.set_datasette_lines();
        let deck = &self.state.datasette;
        let motor = self.state.via1.ca2_drive && !self.state.via1.ca2_out;
        if motor != deck.motor_on() || (motor && deck.sense_active()) {
            return 0;
        }
        // What an idle deck leaves its read line at.
        self.state.via2.ca1 = true;
        (self.state.via1.quiet_ticks())
            .min(self.state.via2.quiet_ticks())
            .min(self.state.vic.cycles_to_frame_end() - 1)
    }

    /// Run the chips for the `cycles` the CPU has run ahead of them.
    fn catch_up(&mut self, cycles: u32) {
        self.run_vic(cycles);
        self.state.via1.run(cycles);
        self.state.via2.run(cycles);
    }

    /// Put the bus's CLK and DATA levels on VIA #1.
    fn read_serial_inputs(&mut self, bus: &IecBus) {
        self.state.via1.pa_in = (self.state.via1.pa_in & !0x03) | (bus.cpu_port() >> 6);
    }

    /// Put the VIAs' serial outputs on the bus.
    ///
    /// Each goes through an inverting open-collector driver, so a pin the VIA
    /// drives high pulls its line low and an undriven one leaves it alone.
    fn drive_serial_outputs(&self, bus: &mut IecBus) {
        let (via1, via2) = (&self.state.via1, &self.state.via2);
        let atn = via1.ora() & via1.ddra() & 0x80 != 0;
        let clk = via2.ca2_drive && via2.ca2_out;
        let data = via2.cb2_drive && via2.cb2_out;
        bus.write_cpu_port_a(!(u8::from(atn) << 3 | u8::from(clk) << 4 | u8::from(data) << 5));
    }

    /// Exchange the cassette port's lines with the deck.
    fn set_datasette_lines(&mut self) {
        let state = &mut self.state;
        state
            .datasette
            .set_motor_on(state.via1.ca2_drive && !state.via1.ca2_out);
        state
            .datasette
            .set_write_line(state.via2.port_b_drive_state() & 0x08 != 0);
        if state.datasette.sense_active() {
            state.via1.pa_in &= !0x40;
        } else {
            state.via1.pa_in |= 0x40;
        }
    }

    /// Put a TAP image in the deck, at its start.
    ///
    /// Tapes marked for the C64 are accepted. TAP files only began to name
    /// their computer in the format's later revisions, so many VIC-20 tapes
    /// carry the C64's zero.
    ///
    /// # Errors
    ///
    /// Returns an error if the image is malformed or names another computer.
    pub fn load_tap_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        let image = parse_tap(bytes).map_err(|reason| match reason {
            TapParseError::UnsupportedVersion { version } => {
                format!("unsupported TAP version {version}")
            }
            other => other.to_string(),
        })?;
        if !matches!(image.system, TapSystem::Vic20 | TapSystem::C64) {
            return Err(format!(
                "expected a VIC-20 TAP image, found {:?}",
                image.system
            ));
        }
        self.state.datasette.load_tap(image);
        Ok(())
    }

    /// Put a blank tape in the deck for a `SAVE`.
    /// [`Self::flush_tape_image`] returns what is recorded on it.
    pub fn insert_blank_writable_tape(&mut self) {
        let video = if B::PAL {
            TapVideo::Pal
        } else {
            TapVideo::Ntsc
        };
        self.state
            .datasette
            .insert_blank_writable_tape(TapSystem::Vic20, video);
    }

    /// The recorded tape as TAP bytes, or `None` without a writable tape.
    ///
    /// # Errors
    ///
    /// Returns an error if the recording can't be written as TAP.
    pub fn flush_tape_image(&self) -> Result<Option<Vec<u8>>, String> {
        self.state
            .datasette
            .recorded_tap_image()
            .map(encode_tap)
            .transpose()
            .map_err(|err| format!("cannot write the recorded tape: {err}"))
    }

    /// The tape deck.
    #[must_use]
    pub fn datasette(&self) -> &Datasette {
        &self.state.datasette
    }

    /// The tape deck, for its keys and its tape.
    pub fn datasette_mut(&mut self) -> &mut Datasette {
        &mut self.state.datasette
    }

    fn tick_cycle(&mut self) {
        self.state.master_clock += 1;
        self.run_vic(1);
        self.set_input_latches();
        self.set_datasette_lines();
        self.state.via2.ca1 = !self.state.datasette.advance_phi2_cycle();
        self.state.via1.tick();
        self.state.via2.tick();
        // VIA #2 generates the system IRQ (Timer 1 jiffy / keyboard scan);
        // VIA #1 generates the NMI (RESTORE key / RS-232).
        self.state.cpu.irq = self.state.via2.irq;
        self.state.cpu.nmi = self.state.via1.irq;

        self.state.cpu.tick();
        self.access_bus();
    }

    /// Run the VIC with the memory it can see.
    fn run_vic(&mut self, cycles: u32) {
        let ram_low = &self.state.ram_low;
        let ram_exp_low = &self.state.ram_exp_low;
        let ram_main = &self.state.ram_main;
        let has_exp_low = self.state.expansion.exp_3k;
        let colour_ram = &self.state.colour_ram;
        let char_rom = &self.state.char_rom;
        self.state.vic.run(
            cycles,
            |addr| {
                read_vic_memory(
                    addr,
                    ram_low,
                    ram_exp_low,
                    ram_main,
                    has_exp_low,
                    colour_ram,
                    char_rom,
                )
            },
            |addr| colour_ram[(addr & 0x03FF) as usize],
            |addr| {
                read_vic_memory(
                    addr,
                    ram_low,
                    ram_exp_low,
                    ram_main,
                    has_exp_low,
                    colour_ram,
                    char_rom,
                )
            },
        );
    }

    /// Put the keyboard, joystick and user port levels on the VIAs.
    fn set_input_latches(&mut self) {
        // Refresh the keyboard row input: VIA #2 port B drives the
        // column-select pattern (active low); the matrix returns the row
        // lines for the selected columns, which the KERNAL reads on PA.
        self.state.via2.pa_in = self
            .state
            .keyboard
            .read(self.state.via2.port_b_drive_state());

        // Merge the control-port joystick into the VIA input latches:
        // up/down/left/fire on VIA #1 PA2-PA5, right on VIA #2 PB7 (all active
        // low). Read-modify-write leaves the IEC / cassette bits on PA and the
        // keyboard-column bits on PB untouched.
        self.state.via1.pa_in = (self.state.via1.pa_in & !0x3C) | (self.state.joy_via1_pa & 0x3C);
        if self.state.user_port_pb0_input {
            self.state.via1.pb_in |= 0x01;
        } else {
            self.state.via1.pb_in &= !0x01;
        }
        if self.state.joy_right_low {
            self.state.via2.pb_in &= !0x80;
        } else {
            self.state.via2.pb_in |= 0x80;
        }
    }

    /// Carry out the CPU's read or write of this cycle.
    fn access_bus(&mut self) {
        if self.state.cpu.rw {
            let addr = self.state.cpu.addr;
            // VIA register reads have side effects (reading Timer 1 clears
            // its interrupt flag — how the KERNAL acks the jiffy IRQ), so
            // the live CPU path uses the mutating `read`; `mem_read`/`peek`
            // stay non-mutating for host debugging.
            self.state.cpu.data_in = match addr {
                0x9000..=0x93FF => {
                    let reg = (addr & 0x0F) as u8;
                    let mut data = if addr < 0x9100 {
                        self.state.vic.read(reg)
                    } else {
                        self.undriven_via_page(addr)
                    };
                    if addr & 0x10 != 0 {
                        data &= self.state.via1.read(reg);
                    }
                    if addr & 0x20 != 0 {
                        data &= self.state.via2.read(reg);
                    }
                    data
                }
                _ => self.mem_read(addr),
            };
            self.state.cpu_bus = self.state.cpu.data_in;
        } else {
            self.mem_write(self.state.cpu.addr, self.state.cpu.data);
            self.state.cpu_bus = self.state.cpu.data;
        }
    }

    /// What `$9100-$93FF` puts on the CPU's data bus before either VIA
    /// answers.
    ///
    /// A4 selects VIA #1 and A5 selects VIA #2, and an unselected chip
    /// contributes nothing to the AND, which `$FF` stands for. With neither
    /// line high nothing answers, and the CPU reads the byte the VIC-I is
    /// fetching on the video side of the bus buffers, or the last byte left
    /// on the bus when the chip isn't fetching.
    ///
    /// tlr's `split-tests/timing` dumps this from two PAL and two NTSC
    /// machines, at `$9100` and `$9200` across a whole line. The model
    /// matches every byte of the 6561E and 6560-101 dumps, and every fetch
    /// in the other two, which read `$20` when the chip isn't fetching. Why
    /// they do isn't known.
    fn undriven_via_page(&self, addr: u16) -> u8 {
        if addr & 0x30 == 0 {
            self.state.vic.fetched_byte().unwrap_or(self.state.cpu_bus)
        } else {
            0xFF
        }
    }

    fn mem_read(&self, addr: u16) -> u8 {
        if let Some(byte) = self.cartridge_read(addr) {
            return byte;
        }
        match addr {
            0x0000..=0x03FF => self.state.ram_low[addr as usize],
            0x0400..=0x0FFF => {
                if self.state.expansion.exp_3k {
                    self.state.ram_exp_low[(addr - 0x0400) as usize]
                } else {
                    0xFF
                }
            }
            0x1000..=0x1FFF => self.state.ram_main[(addr - 0x1000) as usize],
            0x2000..=0x7FFF => self.block_read(addr),
            0x8000..=0x8FFF => self
                .state
                .char_rom
                .get((addr - 0x8000) as usize)
                .copied()
                .unwrap_or(0xFF),
            // Schematic 324001 sheet 2: I/O0 gates both VIAs' CS2; A4/A5
            // independently drive CS1. VICE resolves simultaneous reads by
            // AND, including VIA overlap with the VIC's $9000 register page.
            0x9000..=0x93FF => {
                let reg = (addr & 0x0F) as u8;
                let mut data = if addr < 0x9100 {
                    self.state.vic.read(reg)
                } else {
                    self.undriven_via_page(addr)
                };
                if addr & 0x10 != 0 {
                    data &= self.state.via1.peek(reg);
                }
                if addr & 0x20 != 0 {
                    data &= self.state.via2.peek(reg);
                }
                data
            }
            0x9400..=0x97FF => self.state.colour_ram[(addr - 0x9400) as usize] & 0x0F,
            0x9800..=0x9FFF => 0xFF,
            // $A000-$BFFF is BLK5. A ROM cartridge (autostart carts) is read
            // above via `cartridge_read`, so what is left here is a RAM
            // cartridge DIP-switched to BLK5, else open bus. The VIC-20 —
            // unlike the C64 — puts BASIC at $C000-$DFFF and KERNAL at
            // $E000-$FFFF.
            0xA000..=0xBFFF => self.block_read(addr),
            0xC000..=0xDFFF => self
                .state
                .basic_rom
                .get((addr - 0xC000) as usize)
                .copied()
                .unwrap_or(0xFF),
            0xE000..=0xFFFF => self
                .state
                .kernal_rom
                .get((addr - 0xE000) as usize)
                .copied()
                .unwrap_or(0xFF),
        }
    }

    /// Read an expansion-block address: the fitted cartridge's RAM, else open
    /// bus. A ROM cartridge in the same window is resolved before this by
    /// `cartridge_read`.
    fn block_read(&self, addr: u16) -> u8 {
        Vic20RamExpansion::slot_for(addr)
            .and_then(|slot| {
                self.state.ram_blocks[slot]
                    .get((addr & 0x1FFF) as usize)
                    .copied()
            })
            .unwrap_or(0xFF)
    }

    fn block_write(&mut self, addr: u16, value: u8) {
        if let Some(slot) = Vic20RamExpansion::slot_for(addr)
            && let Some(cell) = self.state.ram_blocks[slot].get_mut((addr & 0x1FFF) as usize)
        {
            *cell = value;
        }
    }

    /// RAM expansion cartridges fitted to the expansion port.
    #[must_use]
    pub const fn expansion(&self) -> Vic20RamExpansion {
        self.state.expansion
    }

    fn cartridge_read(&self, addr: u16) -> Option<u8> {
        self.state.cartridge_rom.iter().find_map(|(start, bytes)| {
            let offset = addr.checked_sub(*start).map(usize::from)?;
            bytes.get(offset).copied()
        })
    }

    /// Insert a generic VICE CRT or raw BLK5 cartridge image.
    ///
    /// Static CHIP packets may map into BLK1, BLK2, BLK3, and BLK5. They take
    /// priority over RAM in those windows, as a ROM cartridge's decode lines
    /// do on the machine. Bank-switched hardware types are rejected by the
    /// format parser until their I/O latch behaviour is modelled.
    ///
    /// # Errors
    ///
    /// Returns a readable parse/mapping error for malformed or unsupported
    /// cartridge images.
    pub fn insert_cartridge_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        let cartridge = format198x_commodore_vic_20_crt::parse(bytes).map_err(|e| e.to_string())?;
        self.state.cartridge_rom = cartridge
            .blocks
            .into_iter()
            .map(|block| (block.load_address, block.data))
            .collect();
        Ok(())
    }

    /// Remove the cartridge, exposing RAM/open bus in its blocks again.
    pub fn remove_cartridge(&mut self) {
        self.state.cartridge_rom.clear();
    }

    /// Whether BLK5 carries the VIC-20 KERNAL's `A0` + high-bit `CBM` signature.
    #[must_use]
    pub fn cartridge_is_autostart(&self) -> bool {
        self.state.cartridge_rom.iter().any(|(start, bytes)| {
            let Some(offset) = 0xA004u16.checked_sub(*start).map(usize::from) else {
                return false;
            };
            offset + 5 <= bytes.len() && bytes[offset..offset + 5] == [0x41, 0x30, 0xC3, 0xC2, 0xCD]
        })
    }

    fn mem_write(&mut self, addr: u16, value: u8) {
        match addr {
            0x0000..=0x03FF => self.state.ram_low[addr as usize] = value,
            0x0400..=0x0FFF if self.state.expansion.exp_3k => {
                self.state.ram_exp_low[(addr - 0x0400) as usize] = value;
            }
            0x1000..=0x1FFF => self.state.ram_main[(addr - 0x1000) as usize] = value,
            0x2000..=0x7FFF | 0xA000..=0xBFFF => self.block_write(addr, value),
            0x9000..=0x93FF => {
                let reg = (addr & 0x0F) as u8;
                if addr < 0x9100 {
                    self.state.vic.write(reg, value);
                }
                if addr & 0x10 != 0 {
                    self.state.via1.write(reg, value);
                }
                if addr & 0x20 != 0 {
                    self.state.via2.write(reg, value);
                }
            }
            0x9400..=0x97FF => {
                self.state.colour_ram[(addr - 0x9400) as usize] = value & 0x0F;
            }
            _ => {}
        }
    }

    #[must_use]
    pub fn framebuffer(&self) -> &[u32] {
        self.state.vic.framebuffer()
    }

    #[must_use]
    pub fn framebuffer_width(&self) -> u32 {
        self.state.vic.framebuffer_width()
    }

    #[must_use]
    pub fn framebuffer_height(&self) -> u32 {
        self.state.vic.framebuffer_height()
    }

    pub fn press_key(&mut self, key: Vic20Key) {
        let (row, col) = key.matrix();
        self.state.keyboard.set_key(row, col, true);
    }

    pub fn release_key(&mut self, key: Vic20Key) {
        let (row, col) = key.matrix();
        self.state.keyboard.set_key(row, col, false);
    }

    pub fn release_all_keys(&mut self) {
        self.state.keyboard.release_all();
    }

    #[must_use]
    pub fn peek(&self, addr: u16) -> u8 {
        self.mem_read(addr)
    }

    /// Write one byte through the bus (RAM accepts it; ROM / unmapped
    /// addresses ignore it). For host debugging (`poke_*` MCP tools).
    pub fn poke(&mut self, addr: u16, value: u8) {
        self.mem_write(addr, value);
    }

    /// Run exactly one whole 6502 instruction, returning the cycles it
    /// consumed. A safety cap prevents an unbounded spin.
    pub fn step_instruction(&mut self) -> u64 {
        let start = self.state.master_clock;
        let cap = start + 1024;
        while self.state.cpu.instruction_complete() && self.state.master_clock < cap {
            self.tick_cycle();
        }
        while !self.state.cpu.instruction_complete() && self.state.master_clock < cap {
            self.tick_cycle();
        }
        self.state.master_clock - start
    }

    #[must_use]
    pub fn cpu(&self) -> &M6502 {
        &self.state.cpu
    }

    pub fn cpu_mut(&mut self) -> &mut M6502 {
        &mut self.state.cpu
    }

    #[must_use]
    pub fn model(&self) -> Vic20Model {
        self.state.model
    }

    #[must_use]
    pub fn vic(&self) -> &Vic6560 {
        &self.state.vic
    }

    /// Drains the VIC's host-rate audio samples produced since the last call
    /// (mono f32). The runtime pumps these into the host audio sink each frame.
    #[must_use]
    pub fn take_vic_audio(&mut self) -> Vec<f32> {
        self.state.vic.take_audio()
    }

    #[must_use]
    pub fn master_clock(&self) -> u64 {
        self.state.master_clock
    }

    #[must_use]
    pub fn frame_count(&self) -> u64 {
        self.state.frame_count
    }
}

/// Read the VIC-I's 14-bit address space.
///
/// Motherboard wiring maps VIC `$0000-$1FFF` to CPU `$8000-$9FFF` and VIC
/// `$2000-$3FFF` to CPU `$0000-$1FFF`. Keeping this translation at the
/// machine boundary lets programmable screen and character bases reach lower
/// RAM instead of aliasing every fetch into CPU `$1000-$1FFF`.
#[allow(clippy::too_many_arguments)]
fn read_vic_memory(
    addr: u16,
    ram_low: &[u8; 0x0400],
    ram_exp_low: &[u8; 0x0C00],
    ram_main: &[u8; 0x1000],
    has_exp_low: bool,
    colour_ram: &[u8; 0x0400],
    char_rom: &[u8],
) -> u8 {
    let addr = addr & 0x3FFF;
    match addr {
        0x0000..=0x0FFF => char_rom.get(addr as usize).copied().unwrap_or(0xFF),
        0x1000..=0x13FF | 0x1800..=0x1FFF => 0xFF,
        0x1400..=0x17FF => colour_ram[(addr - 0x1400) as usize] & 0x0F,
        0x2000..=0x23FF => ram_low[(addr - 0x2000) as usize],
        0x2400..=0x2FFF => {
            if has_exp_low {
                ram_exp_low[(addr - 0x2400) as usize]
            } else {
                0xFF
            }
        }
        0x3000..=0x3FFF => ram_main[(addr - 0x3000) as usize],
        _ => unreachable!("VIC address is masked to 14 bits"),
    }
}

#[cfg(test)]
mod tests;
