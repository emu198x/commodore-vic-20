//! Runtime wrapper for the Commodore VIC-20.
//!
//! The VIC-20 needs three ROMs at construction (KERNAL, BASIC, char ROM).
//! The runtime defers construction until all three arrive via
//! `set_roms` / `from_firmware`. Each frame it drains the VIC's three-tone +
//! noise audio and pumps it into the host audio sink.

use crate::machine::Vic20Machine as Vic20;
use emu198x_commodore_datasette::Datasette;
use emu198x_common_commodore_iec::IecBus;
use emu198x_common_commodore_vic_20::{Vic20Model, Vic20RamExpansion};
use emu198x_machine_commodore_1541::{Drive1541, Drive1541Config};
use emu198x_shell::{
    AudioPacket, CapabilitySet, ControlCommand, FirmwareSet, FramePacket, HostIo, MachineCore,
    MachineError, MachineProfile, MachineTime, MediaImage, MediaKind, MediaSet,
    MediaTransportAction, PixelFormat, ResetKind, RunResult, StopReason,
};

use crate::input::apply_input_event;
use crate::profiles::{
    BASIC_FIRMWARE_ID, CHAR_FIRMWARE_ID, DRIVE_1541_FIRMWARE_ID, KERNAL_FIRMWARE_ID, Model,
    profile_for,
};
use crate::snapshot;
use crate::{BitBangSerial, EspAtModem, EspAtTcpBridge};
use emu198x_shell::display::Display;
use format198x_commodore_c64_g64::G64_SIGNATURE;
use format198x_commodore_c64_t64::extract_first_program;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

const KERNAL_SIZE: usize = 8 * 1024;
const BASIC_SIZE: usize = 8 * 1024;
const CHAR_SIZE: usize = 4 * 1024;
const AUDIO_SAMPLE_RATE: u32 = 48_000;
const PRG_AUTOLOAD_FRAME: u64 = 150;
/// The 1541's CPU clock.
const DRIVE_CPU_HZ: u64 = 1_000_000;

/// The disk in drive 8, as it was inserted.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct InsertedDisk {
    bytes: Vec<u8>,
    writable: bool,
}

/// This machine's keyboard for the shared `press_key` / `type_string` tools:
/// the standard layout, backed by this machine's own key-name resolver so a
/// character it cannot type is refused rather than silently dropped (#1196).
/// The character each keycap carries above its own, read off the machine:
/// hold SHIFT with every key in turn and let BASIC echo the result.
///
/// Only the symbols are listed. SHIFT with `*`, `-`, `@` or `=` produces
/// PETSCII graphics rather than punctuation, and SHIFT-0 produces `0`, so
/// none of them belongs here — `type_string` refuses those characters
/// instead of typing a line drawing (#1206).
const SHIFTED_LEGENDS: &[(char, &str)] = &[
    ('!', "1"),
    ('"', "2"),
    ('#', "3"),
    ('$', "4"),
    ('%', "5"),
    ('&', "6"),
    ('\'', "7"),
    ('(', "8"),
    (')', "9"),
    ('[', ":"),
    (']', ";"),
    ('<', ","),
    ('>', "."),
    ('?', "/"),
];

static KEYBOARD: emu198x_shell::StandardKeyboard = emu198x_shell::StandardKeyboard::with_legends(
    emu198x_shell::STANDARD_KEY_TIMING,
    crate::input::knows_key_name,
    "shift",
    SHIFTED_LEGENDS,
);

pub struct Vic20Runtime {
    profile: MachineProfile,
    model: Model,
    machine: Option<Vic20>,
    ram_expansion: Vic20RamExpansion,
    time: MachineTime,
    rgba_framebuffer: Vec<u8>,
    rgba_width: u32,
    rgba_height: u32,
    controller_cache: crate::input::ControllerCache,
    pending_prg: Option<Vec<u8>>,
    /// Original cartridge container retained so resets rebuild the inserted
    /// ROM before the KERNAL performs its cold-start probe.
    cartridge_image: Option<Vec<u8>>,
    iec_bus: IecBus,
    /// The drive on device 8, present when its DOS ROM is.
    drive8: Option<Drive1541>,
    drive_rom: Option<Vec<u8>>,
    disk: Option<InsertedDisk>,
    user_port_serial: Option<BitBangSerial>,
    esp_at_modem: Option<EspAtModem>,
    esp_at_tcp_bridge: Option<EspAtTcpBridge>,
}

impl Vic20Runtime {
    #[must_use]
    pub fn blank(model: Model) -> Self {
        Self {
            profile: profile_for(model),
            model,
            machine: None,
            ram_expansion: Vic20RamExpansion::NONE,
            time: MachineTime::default(),
            rgba_framebuffer: Vec::new(),
            rgba_width: 0,
            rgba_height: 0,
            controller_cache: crate::input::ControllerCache::default(),
            pending_prg: None,
            cartridge_image: None,
            iec_bus: IecBus::new(),
            drive8: None,
            drive_rom: None,
            disk: None,
            user_port_serial: None,
            esp_at_modem: None,
            esp_at_tcp_bridge: None,
        }
    }

    /// Build directly from explicit KERNAL + BASIC + char ROMs.
    ///
    /// # Errors
    ///
    /// Returns `MachineError::InvalidFirmware` if any ROM size is wrong.
    pub fn new(
        model: Model,
        kernal: Vec<u8>,
        basic: Vec<u8>,
        char_rom: Vec<u8>,
    ) -> Result<Self, MachineError> {
        let mut runtime = Self::blank(model);
        runtime.set_roms(kernal, basic, char_rom)?;
        Ok(runtime)
    }

    /// Build from a firmware set.
    ///
    /// # Errors
    ///
    /// Returns an error if validation fails or any ROM is missing.
    pub fn from_firmware(model: Model, firmware: &FirmwareSet<'_>) -> Result<Self, MachineError> {
        let profile = profile_for(model);
        firmware.validate_for_profile(&profile)?;
        let kernal =
            firmware
                .bytes(KERNAL_FIRMWARE_ID)
                .ok_or_else(|| MachineError::MissingFirmware {
                    id: KERNAL_FIRMWARE_ID.to_owned(),
                })?;
        let basic =
            firmware
                .bytes(BASIC_FIRMWARE_ID)
                .ok_or_else(|| MachineError::MissingFirmware {
                    id: BASIC_FIRMWARE_ID.to_owned(),
                })?;
        let char_rom =
            firmware
                .bytes(CHAR_FIRMWARE_ID)
                .ok_or_else(|| MachineError::MissingFirmware {
                    id: CHAR_FIRMWARE_ID.to_owned(),
                })?;
        let mut runtime = Self::new(model, kernal.to_vec(), basic.to_vec(), char_rom.to_vec())?;
        if let Some(dos) = firmware.bytes(DRIVE_1541_FIRMWARE_ID) {
            runtime.attach_drive_1541(dos.to_vec())?;
        }
        Ok(runtime)
    }

    /// Put a 1541 on the serial bus as device 8, and restart the computer
    /// with it.
    ///
    /// # Errors
    ///
    /// Returns `MachineError::InvalidFirmware` if the DOS ROM is not 16 KB.
    pub fn attach_drive_1541(&mut self, dos_rom: Vec<u8>) -> Result<(), MachineError> {
        self.disk = self.current_disk();
        self.drive8 = Some(new_drive(&dos_rom)?);
        self.drive_rom = Some(dos_rom);
        self.rebuild_machine();
        Ok(())
    }

    /// The drive on device 8.
    #[must_use]
    pub fn drive8(&self) -> Option<&Drive1541> {
        self.drive8.as_ref()
    }

    /// Whether drive 8 holds a disk.
    #[must_use]
    pub fn disk_inserted(&self) -> bool {
        self.disk.is_some()
    }

    /// The disk in drive 8 with everything written to it, or `None` when the
    /// drive is empty.
    #[must_use]
    pub fn flush_drive8_image(&self) -> Option<Vec<u8>> {
        self.drive8.as_ref()?.flush_image()
    }

    /// The tape recorded by `SAVE` as TAP bytes, or `None` without a writable
    /// tape.
    ///
    /// # Errors
    ///
    /// Returns an error if the recording can't be written as TAP.
    pub fn flush_tape_image(&self) -> Result<Option<Vec<u8>>, String> {
        self.machine
            .as_ref()
            .map_or(Ok(None), Vic20::flush_tape_image)
    }

    /// The disk in the drive as it stands, including what has been written.
    fn current_disk(&self) -> Option<InsertedDisk> {
        let mut disk = self.disk.clone()?;
        if disk.writable
            && let Some(bytes) = self.flush_drive8_image()
        {
            disk.bytes = bytes;
        }
        Some(disk)
    }

    /// Insert `disk` in drive 8.
    fn insert_disk(&mut self, disk: InsertedDisk) -> Result<(), MachineError> {
        let drive = self
            .drive8
            .as_mut()
            .ok_or_else(|| MachineError::MissingFirmware {
                id: DRIVE_1541_FIRMWARE_ID.to_owned(),
            })?;
        load_disk(drive, &disk).map_err(|reason| MachineError::InvalidMedia {
            slot: "drive-8".to_owned(),
            reason,
        })?;
        self.disk = Some(disk);
        Ok(())
    }

    pub(crate) fn serial_state(&self) -> (&IecBus, Option<&Drive1541>, Option<&InsertedDisk>) {
        (&self.iec_bus, self.drive8.as_ref(), self.disk.as_ref())
    }

    pub(crate) fn set_serial_state(
        &mut self,
        bus: IecBus,
        drive8: Option<Drive1541>,
        disk: Option<InsertedDisk>,
    ) {
        self.iec_bus = bus;
        self.drive8 = drive8;
        self.disk = disk;
    }

    /// Replace ROMs and rebuild.
    ///
    /// # Errors
    ///
    /// Returns `MachineError::InvalidFirmware` if any size is wrong.
    pub fn set_roms(
        &mut self,
        kernal: Vec<u8>,
        basic: Vec<u8>,
        char_rom: Vec<u8>,
    ) -> Result<(), MachineError> {
        if kernal.len() != KERNAL_SIZE {
            return Err(MachineError::InvalidFirmware {
                id: KERNAL_FIRMWARE_ID.to_owned(),
                reason: format!("KERNAL is {} bytes; expected {KERNAL_SIZE}", kernal.len()),
            });
        }
        if basic.len() != BASIC_SIZE {
            return Err(MachineError::InvalidFirmware {
                id: BASIC_FIRMWARE_ID.to_owned(),
                reason: format!("BASIC is {} bytes; expected {BASIC_SIZE}", basic.len()),
            });
        }
        if char_rom.len() != CHAR_SIZE {
            return Err(MachineError::InvalidFirmware {
                id: CHAR_FIRMWARE_ID.to_owned(),
                reason: format!(
                    "character ROM is {} bytes; expected {CHAR_SIZE}",
                    char_rom.len()
                ),
            });
        }
        let mut machine = Vic20::new(
            kernal,
            basic,
            char_rom,
            self.machine_model(),
            self.ram_expansion,
        );
        if let Some(image) = self.cartridge_image.as_deref() {
            machine
                .insert_cartridge_bytes(image)
                .map_err(|reason| MachineError::InvalidMedia {
                    slot: "cartridge-1".to_owned(),
                    reason,
                })?;
        }
        self.set_machine(Some(machine));
        Ok(())
    }

    /// Fit the named RAM expansion cartridges to the expansion port.
    pub fn set_ram_expansion(&mut self, expansion: Vic20RamExpansion) {
        self.ram_expansion = expansion;
        self.rebuild_machine();
    }

    #[must_use]
    pub fn machine(&self) -> Option<&Vic20> {
        self.machine.as_ref()
    }

    pub fn machine_mut(&mut self) -> Option<&mut Vic20> {
        self.machine.as_mut()
    }

    /// Attach a deterministic 8N1 byte stream to user-port CB2/PB0.
    pub fn attach_user_port_serial(&mut self, cycles_per_bit: u32) {
        self.user_port_serial = Some(BitBangSerial::new(cycles_per_bit));
        self.esp_at_modem = None;
        self.esp_at_tcp_bridge = None;
    }

    pub fn user_port_serial_mut(&mut self) -> Option<&mut BitBangSerial> {
        self.user_port_serial.as_mut()
    }

    /// Attach the deterministic ESP-AT subset used by Rachel.
    pub fn attach_esp_at_modem(&mut self, cycles_per_bit: u32) {
        self.esp_at_modem = Some(EspAtModem::new(cycles_per_bit));
        self.user_port_serial = None;
        self.esp_at_tcp_bridge = None;
    }

    pub fn esp_at_modem_mut(&mut self) -> Option<&mut EspAtModem> {
        self.esp_at_modem.as_mut()
    }

    /// Attach ESP-AT to a real non-blocking TCP transport. Connections are
    /// made only after the emulated client sends `AT+CIPSTART`.
    pub fn attach_esp_at_tcp_bridge(&mut self, cycles_per_bit: u32, frame_size: usize) {
        self.esp_at_tcp_bridge = Some(EspAtTcpBridge::new(cycles_per_bit, frame_size));
        self.esp_at_modem = None;
        self.user_port_serial = None;
    }

    pub fn esp_at_tcp_bridge(&self) -> Option<&EspAtTcpBridge> {
        self.esp_at_tcp_bridge.as_ref()
    }

    /// Inject a `.PRG` image into RAM and queue a launch command so it runs
    /// itself. The first two bytes are the little-endian load address; the rest
    /// is copied there. BASIC's end-of-program / start-of-variables pointers
    /// (`$2D`-`$32`) are set just past the program, then the launch command is
    /// placed in the KERNAL keyboard buffer (`$0277`, count at `$C6`) so the
    /// editor runs it once the machine is at READY: `RUN` for a BASIC program,
    /// or `SYS <load-address>` (`sys = true`) for a machine-code program (whose
    /// first byte is its entry point).
    ///
    /// The machine must already be booted to READY and configured with RAM that
    /// puts the BASIC start (`TXTTAB`) at the PRG's load address — e.g. a `$1201`
    /// program needs the `+8K` block.
    ///
    /// # Errors
    ///
    /// Returns an error when no machine is loaded, the image is too short, or
    /// a `.t64` holds no program.
    pub fn autoload_prg(&mut self, bytes: &[u8], sys: bool) -> Result<(), String> {
        let bytes = &*Self::prg_from(bytes)?;
        let machine = self.machine.as_mut().ok_or("VIC-20 not initialised")?;
        if bytes.len() < 3 {
            return Err("PRG image too short".into());
        }
        let load = u16::from(bytes[0]) | (u16::from(bytes[1]) << 8);
        for (i, &byte) in bytes[2..].iter().enumerate() {
            let offset = u16::try_from(i).map_err(|_| "PRG larger than 64 KB")?;
            machine.poke(load.wrapping_add(offset), byte);
        }
        let body = u16::try_from(bytes.len() - 2).map_err(|_| "PRG larger than 64 KB")?;
        let end = load.wrapping_add(body);
        let [lo, hi] = end.to_le_bytes();
        // VARTAB / ARYTAB / STREND all point just past the program.
        for base in [0x2Du16, 0x2F, 0x31] {
            machine.poke(base, lo);
            machine.poke(base + 1, hi);
        }
        // Queue the launch command + RETURN (PETSCII == ASCII for these chars).
        let command = if sys {
            format!("SYS{load}\r")
        } else {
            "RUN\r".to_owned()
        };
        for (i, &byte) in command.as_bytes().iter().enumerate() {
            let offset = u16::try_from(i).map_err(|_| "launch command too long")?;
            machine.poke(0x0277 + offset, byte);
        }
        let count = u8::try_from(command.len()).map_err(|_| "launch command too long")?;
        machine.poke(0x00C6, count); // NDX: characters queued
        Ok(())
    }

    /// The PRG in a program image: the image itself, or the first program in a
    /// `.t64`. A `.t64` holds programs, not a tape signal, so it goes here and
    /// not in the tape deck.
    fn prg_from(bytes: &[u8]) -> Result<Cow<'_, [u8]>, String> {
        if [&b"C64 tape"[..], b"C64S tape"]
            .iter()
            .any(|signature| bytes.starts_with(signature))
        {
            let program = extract_first_program(bytes).map_err(|error| error.to_string())?;
            return Ok(Cow::Owned(program.prg_bytes()));
        }
        Ok(Cow::Borrowed(bytes))
    }

    /// RAM configuration implied by the three canonical VIC-20 BASIC load
    /// addresses. An arbitrary machine-code load keeps the caller's chosen
    /// cartridges; a PRG gives no other expansion metadata.
    ///
    /// `$0401` and `$1001` name an exact machine: the 3K expander alone, and
    /// the unexpanded 5K machine. `$1201` names only a floor — BLK1 must be
    /// fitted for BASIC's program area to start there, but BLK2, BLK3 and the
    /// 3K expander may also be present, and a caller who asked for them keeps
    /// them rather than having a larger program truncated.
    fn expansion_for_prg(
        bytes: &[u8],
        current: Vic20RamExpansion,
    ) -> Result<Vic20RamExpansion, String> {
        if bytes.len() < 3 {
            return Err("PRG image too short".into());
        }
        let load = u16::from_le_bytes([bytes[0], bytes[1]]);
        Ok(match load {
            0x0401 => Vic20RamExpansion::EXP_3K,
            0x1001 => Vic20RamExpansion::NONE,
            0x1201 => Vic20RamExpansion {
                blk1: true,
                ..current
            },
            _ => current,
        })
    }

    #[must_use]
    pub fn model(&self) -> Model {
        self.model
    }

    pub(crate) fn set_time(&mut self, time: MachineTime) {
        self.time = time;
    }

    pub(crate) fn cartridge_image(&self) -> Option<&[u8]> {
        self.cartridge_image.as_deref()
    }

    pub(crate) fn set_cartridge_image(&mut self, image: Option<Vec<u8>>) {
        self.cartridge_image = image;
    }

    /// RAM expansion cartridges currently fitted, including any block added to
    /// satisfy a loaded PRG's canonical BASIC start address.
    #[must_use]
    pub fn ram_expansion(&self) -> Vic20RamExpansion {
        self.ram_expansion
    }

    /// Total installed expansion RAM in KiB.
    #[must_use]
    pub fn ram_expansion_kb(&self) -> usize {
        self.ram_expansion.total_kib()
    }

    /// Install a machine restored from a snapshot, re-deriving the host RGBA
    /// framebuffer from its live state. Replaces the cold-boot rebuild on the
    /// restore path so the resumed machine keeps its CPU/VIA/VIC-I/RAM state.
    pub(crate) fn set_machine(&mut self, machine: Option<Vic20>) {
        if let Some(machine) = &machine {
            let width = machine.framebuffer_width();
            let height = machine.framebuffer_height();
            self.rgba_width = width;
            self.rgba_height = height;
            self.rgba_framebuffer = vec![0; (width * height * 4) as usize];
        }
        self.ram_expansion = machine
            .as_ref()
            .map_or(Vic20RamExpansion::NONE, Vic20::expansion);
        self.machine = machine;
        self.update_rgba_framebuffer();
    }

    pub(crate) fn machine_model(&self) -> Vic20Model {
        match self.model {
            Model::Vic20Pal => Vic20Model::Pal,
            Model::Vic20Ntsc => Vic20Model::Ntsc,
        }
    }

    fn rebuild_machine(&mut self) {
        let Some(machine) = self.machine.as_ref() else {
            return;
        };
        let machine = machine.cold_boot(self.ram_expansion);
        self.set_machine(Some(machine));
        self.reset_drive();
    }

    /// Restart the drive with the computer, as the serial bus's reset line
    /// does. Its disk stays in.
    fn reset_drive(&mut self) {
        let disk = self.current_disk();
        self.iec_bus = IecBus::new();
        self.drive8 = self.drive_rom.as_deref().map(|rom| {
            let mut drive = new_drive(rom).expect("the DOS ROM was accepted when it was fitted");
            if let Some(disk) = &disk {
                load_disk(&mut drive, disk).expect("the drive has already held this disk");
            }
            drive
        });
        self.disk = disk;
    }

    fn update_rgba_framebuffer(&mut self) {
        let Some(machine) = self.machine.as_ref() else {
            self.rgba_framebuffer.fill(0);
            return;
        };
        // ARGB words to RGBA bytes.
        let (rgba, _) = self.rgba_framebuffer.as_chunks_mut::<4>();
        for (&pixel, bytes) in machine.framebuffer().iter().zip(rgba) {
            *bytes = pixel.rotate_left(8).to_be_bytes();
        }
    }
}

impl emu198x_shell::FamilyRuntime for Vic20Runtime {
    type Model = Model;
    fn variant_ids() -> &'static [&'static str] {
        &Model::VARIANT_IDS
    }
    fn model_from_id(id: &str) -> Option<Model> {
        Model::from_variant_id(id)
    }
    fn variant_id(model: Model) -> &'static str {
        model.variant_id()
    }
    fn profile_for(model: Model) -> MachineProfile {
        profile_for(model)
    }
    fn known_firmware(model: Model) -> &'static [emu198x_shell::KnownFirmware] {
        crate::known_firmware::known_firmware(model)
    }

    fn rom_convention() -> emu198x_shell::RomConvention {
        emu198x_shell::RomConvention {
            env_var: Some("EMU198X_VIC20_ROM_DIR"),
            dirs: &["commodore-vic-20"],
        }
    }
    fn firmware_sources(model: Model) -> Vec<emu198x_shell::FirmwareSource> {
        model.firmware_sources()
    }
    fn from_firmware(
        model: Model,
        firmware: &emu198x_shell::FirmwareSet<'_>,
    ) -> Result<Self, MachineError> {
        Self::from_firmware(model, firmware)
    }
    fn replacement(&self, model: Model, firmware: &FirmwareSet<'_>) -> Result<Self, MachineError> {
        let mut replacement = Self::from_firmware(model, firmware)?;
        replacement.set_ram_expansion(self.ram_expansion());
        if let Some(image) = &self.cartridge_image {
            let mut media = MediaSet::new();
            media.push(emu198x_shell::MediaImage::new(
                "cartridge-1",
                MediaKind::Cartridge,
                image,
            ));
            replacement.load_media(&media)?;
        }
        if let (Some(old), Some(new)) = (&self.machine, &mut replacement.machine) {
            *new.datasette_mut() = old.datasette().clone();
        }
        // The drive is its own box: changing the computer leaves it connected.
        if replacement.drive_rom.is_none()
            && let Some(rom) = &self.drive_rom
        {
            replacement.attach_drive_1541(rom.clone())?;
        }
        if replacement.drive8.is_some()
            && let Some(disk) = self.current_disk()
        {
            replacement.insert_disk(disk)?;
        }
        Ok(replacement)
    }
    fn native_frame_ticks(&self) -> u64 {
        self.model.frame_ticks()
    }
}

fn new_drive(dos_rom: &[u8]) -> Result<Drive1541, MachineError> {
    Drive1541::new(Drive1541Config { dos_rom }).map_err(|err| MachineError::InvalidFirmware {
        id: DRIVE_1541_FIRMWARE_ID.to_owned(),
        reason: err.to_string(),
    })
}

/// Load a D64 or G64 image.
fn load_disk(drive: &mut Drive1541, disk: &InsertedDisk) -> Result<(), String> {
    if disk.bytes.starts_with(G64_SIGNATURE) {
        drive.load_g64_bytes_writable(&disk.bytes, disk.writable)
    } else {
        drive.load_d64_bytes_writable(&disk.bytes, disk.writable)
    }
    .map_err(|err| err.to_string())
}

/// The CPU clock: a quarter of the VIC's pixel clock.
fn cpu_hz(model: Model) -> u64 {
    match model {
        Model::Vic20Ntsc => (emu198x_mos_vic_i::NTSC_PIXEL_CLOCK_HZ / 4.0) as u64,
        Model::Vic20Pal => (emu198x_mos_vic_i::PAL_PIXEL_CLOCK_HZ / 4.0) as u64,
    }
}

impl Vic20Runtime {
    /// Put a tape in the deck, or a blank one to record on.
    fn load_tape(&mut self, image: &MediaImage<'_>) -> Result<(), MachineError> {
        let machine = self
            .machine
            .as_mut()
            .ok_or_else(|| MachineError::MissingFirmware {
                id: KERNAL_FIRMWARE_ID.to_owned(),
            })?;
        if image.writable {
            machine.insert_blank_writable_tape();
            return Ok(());
        }
        machine
            .load_tap_bytes(image.bytes)
            .map_err(|reason| MachineError::InvalidMedia {
                slot: image.slot.as_ref().to_owned(),
                reason,
            })
    }

    fn run_window(
        &mut self,
        target: MachineTime,
        one_frame: bool,
        host: &mut HostIo<'_>,
    ) -> Result<RunResult, MachineError> {
        if self.machine.is_none() {
            return Ok(RunResult::new(self.time, StopReason::WaitingForInput));
        }

        for event in host.input_events {
            if let Some(machine) = self.machine.as_mut() {
                apply_input_event(machine, &mut self.controller_cache, event);
            }
        }

        while self.time < target {
            let machine = self.machine.as_mut().expect("machine checked above");
            let bridge = &mut self.esp_at_tcp_bridge;
            let modem = &mut self.esp_at_modem;
            let serial = &mut self.user_port_serial;
            let drive = &mut self.drive8;
            let cpu_hz = cpu_hz(self.model);
            let mut run_drive = |cycles: u64, bus: &mut IecBus| {
                if let Some(drive) = drive {
                    drive.sync_iec_bus(bus);
                    // Run the drive through every cycle that ends before the
                    // computer's next one does.
                    let ends_by = u128::from(cycles + 1) * u128::from(DRIVE_CPU_HZ);
                    while u128::from(drive.cycles() + 1) * u128::from(cpu_hz) < ends_by {
                        drive.tick_with_iec_bus(bus);
                    }
                }
            };
            // A user-port device hears every cycle. A drive only has to be up
            // to date when the computer uses the bus.
            let (ticks, completed) = if bridge.is_none() && modem.is_none() && serial.is_none() {
                machine.run_native_frame_ahead(&mut self.iec_bus, &mut run_drive)
            } else {
                machine.run_native_frame_with_bus(&mut self.iec_bus, &mut |cb2, cycles, bus| {
                    run_drive(cycles, bus);
                    if let Some(bridge) = bridge {
                        bridge.tick(cb2)
                    } else if let Some(modem) = modem {
                        modem.tick(cb2)
                    } else if let Some(serial) = serial {
                        serial.tick(cb2)
                    } else {
                        true
                    }
                })
            };
            // Drain the VIC's audio for the frame just run before releasing the
            // machine borrow for the framebuffer conversion below.
            let audio = machine.take_vic_audio();
            let inject_prg =
                self.pending_prg.is_some() && machine.frame_count() >= PRG_AUTOLOAD_FRAME;
            self.time = self.time.saturating_add(ticks);
            if inject_prg {
                let bytes = self.pending_prg.take().expect("checked above");
                self.autoload_prg(&bytes, false)
                    .map_err(|reason| MachineError::InvalidMedia {
                        slot: "program-1".to_owned(),
                        reason,
                    })?;
            }
            self.update_rgba_framebuffer();

            if !one_frame || completed {
                host.frame_sink.push_frame(FramePacket {
                    signal: None,
                    timestamp: self.time,
                    format: PixelFormat::Rgba8888,
                    width: self.rgba_width,
                    height: self.rgba_height,
                    palette: None,
                    pixels: &self.rgba_framebuffer,
                })?;
            }

            host.audio_sink.push_audio(AudioPacket {
                timestamp: self.time,
                sample_rate: AUDIO_SAMPLE_RATE,
                channels: 1,
                samples: &audio,
            })?;
            if one_frame {
                return Ok(RunResult::new(
                    self.time,
                    if completed {
                        StopReason::ReachedTarget
                    } else {
                        StopReason::NoFrame
                    },
                ));
            }
        }

        Ok(RunResult::new(self.time, StopReason::ReachedTarget))
    }
}

impl MachineCore for Vic20Runtime {
    fn set_machine<Q: emu198x_shell::SessionQueryProvider<Self>>(
        session: &mut emu198x_shell::HeadlessSession<Self, Q>,
        machine: &str,
    ) -> Result<emu198x_shell::VariantSwitched, emu198x_shell::LoaderError> {
        emu198x_shell::swap_variant(session, machine)
    }

    fn profile(&self) -> &MachineProfile {
        &self.profile
    }

    fn time(&self) -> MachineTime {
        self.time
    }

    fn reset(&mut self, _kind: ResetKind) {
        self.rebuild_machine();
        self.time = MachineTime::default();
    }

    fn load_media(&mut self, media: &MediaSet<'_>) -> Result<(), MachineError> {
        for image in &media.images {
            let slot = image.slot.as_ref();
            match image.kind {
                MediaKind::Cartridge if slot == "cartridge-1" => {
                    let machine =
                        self.machine
                            .as_mut()
                            .ok_or_else(|| MachineError::MissingFirmware {
                                id: KERNAL_FIRMWARE_ID.to_owned(),
                            })?;
                    machine
                        .insert_cartridge_bytes(image.bytes)
                        .map_err(|reason| MachineError::InvalidMedia {
                            slot: slot.to_owned(),
                            reason,
                        })?;
                    self.cartridge_image = Some(image.bytes.to_vec());
                }
                MediaKind::Tape if slot == "tape-1" => self.load_tape(image)?,
                MediaKind::Disk if slot == "drive-8" => self.insert_disk(InsertedDisk {
                    bytes: image.bytes.to_vec(),
                    writable: image.writable,
                })?,
                MediaKind::Cartridge | MediaKind::Tape | MediaKind::Disk => {
                    return Err(MachineError::UnknownMediaSlot {
                        slot: slot.to_owned(),
                    });
                }
                MediaKind::Program if slot == "program-1" => {
                    let invalid = |reason| MachineError::InvalidMedia {
                        slot: slot.to_owned(),
                        reason,
                    };
                    let prg = Self::prg_from(image.bytes).map_err(invalid)?;
                    let expansion =
                        Self::expansion_for_prg(&prg, self.ram_expansion).map_err(invalid)?;
                    if expansion != self.ram_expansion {
                        self.ram_expansion = expansion;
                        self.rebuild_machine();
                    }
                    self.pending_prg = Some(prg.into_owned());
                }
                MediaKind::Program => {
                    return Err(MachineError::UnknownMediaSlot {
                        slot: slot.to_owned(),
                    });
                }
                kind => return Err(MachineError::UnsupportedMediaKind { kind }),
            }
        }
        Ok(())
    }

    fn eject_media(&mut self, slot: &str) -> Result<(), MachineError> {
        match slot {
            "tape-1" => {
                if let Some(machine) = &mut self.machine {
                    *machine.datasette_mut() = Datasette::new();
                }
                Ok(())
            }
            "drive-8" => {
                if let Some(drive) = &mut self.drive8 {
                    drive.eject_disk();
                }
                self.disk = None;
                Ok(())
            }
            "cartridge-1" | "program-1" => Err(MachineError::UnsupportedOperation {
                operation: "eject_media",
            }),
            _ => Err(MachineError::UnknownMediaSlot {
                slot: slot.to_owned(),
            }),
        }
    }

    fn run_frame(&mut self, host: &mut HostIo<'_>) -> Result<RunResult, MachineError> {
        self.run_window(MachineTime::new(u64::MAX), true, host)
    }

    fn run_until(
        &mut self,
        target: MachineTime,
        host: &mut HostIo<'_>,
    ) -> Result<RunResult, MachineError> {
        self.run_window(target, false, host)
    }

    fn snapshot(&self) -> Result<Vec<u8>, MachineError> {
        snapshot::encode(self)
    }

    fn restore(&mut self, bytes: &[u8]) -> Result<(), MachineError> {
        snapshot::decode(self, bytes)
    }

    /// The Datasette's PLAY and STOP keys.
    fn command(&mut self, command: &ControlCommand) -> Result<(), MachineError> {
        if let ControlCommand::MediaTransport(command) = command {
            if command.slot != "tape-1" {
                return Err(MachineError::UnknownMediaSlot {
                    slot: command.slot.as_ref().to_owned(),
                });
            }
            let deck = self
                .machine
                .as_mut()
                .ok_or_else(|| MachineError::MissingFirmware {
                    id: KERNAL_FIRMWARE_ID.to_owned(),
                })?
                .datasette_mut();
            match command.action {
                MediaTransportAction::Start => deck.play(),
                MediaTransportAction::Stop => deck.stop(),
                _ => {
                    return Err(MachineError::UnsupportedOperation {
                        operation: "media-transport",
                    });
                }
            }
            return Ok(());
        }
        Err(MachineError::UnsupportedOperation {
            operation: command.operation_name(),
        })
    }

    /// Eight pixels per machine cycle. On NTSC that is the VIC-II's clock, so a
    /// VIC-20 and a C64 share a pixel shape there and diverge on PAL, where
    /// their cycle rates differ.
    fn display(&self) -> Option<Display> {
        Display::television_for_region(
            self.profile().region,
            emu198x_mos_vic_i::PAL_PIXEL_CLOCK_HZ,
            emu198x_mos_vic_i::NTSC_PIXEL_CLOCK_HZ,
        )
    }

    fn capabilities(&self) -> CapabilitySet {
        self.profile.capabilities.clone()
    }

    emu198x_shell::debug_target_hooks!();
    fn keyboard_target(&self) -> Option<&dyn emu198x_shell::KeyboardTarget> {
        self.machine
            .is_some()
            .then_some(&KEYBOARD as &dyn emu198x_shell::KeyboardTarget)
    }
}

// 6502 debug target via the shared macro (lazy `machine: Option<Vic20>`).
emu198x_shell::impl_6502_debug_primitives!(Vic20Runtime);

#[cfg(test)]
mod tests {
    use super::*;
    use format198x_commodore_c64_t64::{T64Program, encode};

    fn load_program(runtime: &mut Vic20Runtime, bytes: &[u8]) -> Result<(), MachineError> {
        let mut media = MediaSet::new();
        media.push(MediaImage::new("program-1", MediaKind::Program, bytes));
        runtime.load_media(&media)
    }

    #[test]
    fn program_media_selects_the_expansion_from_its_load_address() {
        for (load, expected) in [
            (0x0401u16, Vic20RamExpansion::EXP_3K),
            (0x1001, Vic20RamExpansion::NONE),
            (0x1201, Vic20RamExpansion::EXP_8K),
        ] {
            let mut runtime = Vic20Runtime::blank(Model::Vic20Ntsc);
            let [lo, hi] = load.to_le_bytes();
            load_program(&mut runtime, &[lo, hi, 0x00]).expect("valid PRG");
            assert_eq!(runtime.ram_expansion, expected, "load ${load:04X}");
            assert_eq!(runtime.pending_prg.as_deref(), Some(&[lo, hi, 0x00][..]));
        }
    }

    #[test]
    fn expanded_basic_prg_keeps_cartridges_beyond_the_one_it_needs() {
        // BLK2, BLK3 and the 3K expander all leave the BASIC start at $1201,
        // so inference must add BLK1 without evicting anything already fitted.
        for spec in ["8k", "16k", "24k", "3k+8k", "24k+8k@a000"] {
            let requested = Vic20RamExpansion::parse(spec).expect("valid spec");
            let mut runtime = Vic20Runtime::blank(Model::Vic20Ntsc);
            runtime.set_ram_expansion(requested);
            load_program(&mut runtime, &[0x01, 0x12, 0x00]).expect("valid PRG");
            assert_eq!(runtime.ram_expansion, requested, "{spec}");
        }
    }

    #[test]
    fn expanded_basic_prg_fits_blk1_when_it_is_missing() {
        for (spec, expected) in [
            ("none", "8k"),
            ("3k", "3k+8k"),
            ("8k@4000", "16k"),
            ("8k@a000", "8k+8k@a000"),
        ] {
            let mut runtime = Vic20Runtime::blank(Model::Vic20Ntsc);
            runtime.set_ram_expansion(Vic20RamExpansion::parse(spec).expect("valid spec"));
            load_program(&mut runtime, &[0x01, 0x12, 0x00]).expect("valid PRG");
            assert_eq!(runtime.ram_expansion.to_string(), expected, "from {spec}");
        }
    }

    #[test]
    fn a_3k_program_evicts_the_blocks_that_would_move_the_basic_start() {
        // $0401 is only reachable with the 3K expander and no BLK1.
        let mut runtime = Vic20Runtime::blank(Model::Vic20Ntsc);
        runtime.set_ram_expansion(Vic20RamExpansion::EXP_24K);
        load_program(&mut runtime, &[0x01, 0x04, 0x00]).expect("valid PRG");
        assert_eq!(runtime.ram_expansion, Vic20RamExpansion::EXP_3K);
    }

    #[test]
    fn a_t64_loads_its_first_program() {
        let program = |name: &str, data: &[u8]| T64Program {
            name: name.to_owned(),
            start_address: 0x1201,
            end_address: 0,
            data: data.to_vec(),
        };
        let image =
            encode("DEMO", &[program("ONE", &[1, 2, 3]), program("TWO", &[9])]).expect("valid T64");
        let mut runtime = Vic20Runtime::blank(Model::Vic20Ntsc);
        load_program(&mut runtime, &image).expect("T64 loads");
        assert_eq!(runtime.ram_expansion, Vic20RamExpansion::EXP_8K);
        assert_eq!(
            runtime.pending_prg.as_deref(),
            Some(&[0x01, 0x12, 1, 2, 3][..])
        );

        let error = load_program(&mut runtime, &image[..0x30]).expect_err("cut short");
        assert!(matches!(error, MachineError::InvalidMedia { .. }));
    }

    #[test]
    fn short_program_media_is_rejected_at_the_slot_boundary() {
        let mut runtime = Vic20Runtime::blank(Model::Vic20Ntsc);
        let error = load_program(&mut runtime, &[0x01, 0x12]).expect_err("header only");
        assert!(
            matches!(error, MachineError::InvalidMedia { ref slot, .. } if slot == "program-1")
        );
    }
}
