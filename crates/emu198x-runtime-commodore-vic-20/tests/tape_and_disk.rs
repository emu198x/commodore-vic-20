//! The Datasette and the 1541, through the runtime's media slots (emu198x#364).
//!
//! The `#[ignore]`d tests need the VIC-20 ROMs at
//! `~/.emu198x/roms/commodore-vic-20/`, and the disk one `1541.rom` there or
//! with the C64's. In each, the KERNAL saves a program and a fresh machine
//! loads it back.

use std::path::PathBuf;

use emu198x_runtime_commodore_vic_20::{
    BASIC_FIRMWARE_ID, CHAR_FIRMWARE_ID, KERNAL_FIRMWARE_ID, Model, Vic20RamExpansion,
    Vic20Runtime, Vic20SessionQueryProvider,
};
use emu198x_shell::{
    ControlCommand, FamilyRuntime, FirmwareImage, FirmwareSet, HeadlessSession, MachineCore,
    MachineError, MediaImage, MediaKind, MediaSet, MediaTransportAction, MediaTransportCommand,
    ResetKind,
};

type Session = HeadlessSession<Vic20Runtime, Vic20SessionQueryProvider>;

fn load(
    runtime: &mut Vic20Runtime,
    slot: &'static str,
    kind: MediaKind,
    bytes: &[u8],
    writable: bool,
) -> Result<(), MachineError> {
    let mut media = MediaSet::new();
    media.push(MediaImage::new(slot, kind, bytes).writable(writable));
    runtime.load_media(&media)
}

fn transport(slot: &'static str, action: MediaTransportAction) -> ControlCommand {
    ControlCommand::MediaTransport(MediaTransportCommand::new(slot, action))
}

/// A formatted, empty 35-track disk.
fn blank_disk() -> Vec<u8> {
    let mut image = vec![0u8; 174_848];
    let bam = 357 * 256;
    image[bam..bam + 3].copy_from_slice(&[18, 1, b'A']);
    for track in 1..=35usize {
        let sectors = match track {
            1..=17 => 21,
            18 => 19,
            19..=24 => 19,
            25..=30 => 18,
            _ => 17,
        };
        // Track 18 holds the directory: its first two sectors are taken.
        let free = if track == 18 {
            ((1u32 << sectors) - 1) & !3
        } else {
            (1u32 << sectors) - 1
        };
        let entry = bam + track * 4;
        image[entry] = u8::try_from(free.count_ones()).expect("at most 21");
        image[entry + 1..entry + 4].copy_from_slice(&free.to_le_bytes()[..3]);
    }
    image[bam + 0x90..bam + 0xAB].fill(0xA0);
    image[bam + 0x90..bam + 0x94].copy_from_slice(b"TEST");
    image[bam + 0xA2..bam + 0xA4].copy_from_slice(b"01");
    image[bam + 0xA5..bam + 0xA7].copy_from_slice(b"2A");
    image[bam + 0x101] = 0xFF;
    image
}

fn synthetic() -> Vic20Runtime {
    let mut runtime = Vic20Runtime::new(
        Model::Vic20Pal,
        vec![0xEA; 8192],
        vec![0; 8192],
        vec![0; 4096],
    )
    .expect("ROM sizes");
    runtime
        .attach_drive_1541(vec![0xEA; 0x4000])
        .expect("DOS size");
    runtime
}

#[test]
fn a_disk_needs_the_drive_rom() {
    let mut runtime = Vic20Runtime::new(
        Model::Vic20Pal,
        vec![0xEA; 8192],
        vec![0; 8192],
        vec![0; 4096],
    )
    .expect("ROM sizes");
    let err = load(
        &mut runtime,
        "drive-8",
        MediaKind::Disk,
        &blank_disk(),
        false,
    )
    .expect_err("no drive");
    assert!(
        matches!(err, MachineError::MissingFirmware { ref id } if id == "commodore-1541-dos-rom")
    );
}

#[test]
fn media_stays_in_through_a_reset_and_a_change_of_ram() {
    let mut runtime = synthetic();
    load(
        &mut runtime,
        "drive-8",
        MediaKind::Disk,
        &blank_disk(),
        false,
    )
    .expect("disk");
    load(&mut runtime, "tape-1", MediaKind::Tape, &[], true).expect("blank tape");
    runtime.reset(ResetKind::Hard);
    runtime.set_ram_expansion(Vic20RamExpansion::EXP_8K);
    assert!(runtime.disk_inserted());
    assert_eq!(runtime.flush_drive8_image(), Some(blank_disk()));
    assert!(runtime.flush_tape_image().expect("encodes").is_some());

    runtime.eject_media("drive-8").expect("disk ejects");
    runtime.eject_media("tape-1").expect("tape ejects");
    runtime.reset(ResetKind::Hard);
    assert!(!runtime.disk_inserted());
    assert_eq!(runtime.flush_drive8_image(), None);
    assert_eq!(runtime.flush_tape_image().expect("encodes"), None);
}

#[test]
fn the_drive_stays_connected_when_the_region_changes() {
    let mut runtime = synthetic();
    load(
        &mut runtime,
        "drive-8",
        MediaKind::Disk,
        &blank_disk(),
        false,
    )
    .expect("disk");
    let (kernal, basic, chars) = (vec![0xEA; 8192], vec![0; 8192], vec![0; 4096]);
    let mut firmware = FirmwareSet::new();
    for (id, bytes) in [
        (KERNAL_FIRMWARE_ID, &kernal),
        (BASIC_FIRMWARE_ID, &basic),
        (CHAR_FIRMWARE_ID, &chars),
    ] {
        firmware.push(FirmwareImage::new(id, bytes));
    }
    let ntsc = runtime
        .replacement(Model::Vic20Ntsc, &firmware)
        .expect("NTSC machine");
    assert_eq!(ntsc.flush_drive8_image(), Some(blank_disk()));
}

#[test]
fn a_saved_state_keeps_the_drive_and_its_disk() {
    let mut runtime = synthetic();
    load(
        &mut runtime,
        "drive-8",
        MediaKind::Disk,
        &blank_disk(),
        true,
    )
    .expect("disk");
    let mut session =
        HeadlessSession::new_with_query_provider(runtime, 71 * 312, Vic20SessionQueryProvider);
    session.run_frames(2).expect("runs");
    let saved = session.machine().snapshot().expect("saves");

    let mut restored = synthetic();
    restored.restore(&saved).expect("restores");
    assert!(restored.disk_inserted());
    assert_eq!(restored.snapshot().expect("saves again"), saved);
    let mut restored =
        HeadlessSession::new_with_query_provider(restored, 71 * 312, Vic20SessionQueryProvider);
    session.run_frames(3).expect("runs on");
    restored.run_frames(3).expect("runs on");
    assert_eq!(
        restored.machine().snapshot().expect("restored"),
        session.machine().snapshot().expect("original")
    );
}

#[test]
fn only_the_deck_has_transport_keys() {
    let mut runtime = synthetic();
    load(&mut runtime, "tape-1", MediaKind::Tape, &[], true).expect("blank tape");
    let playing = |runtime: &Vic20Runtime| {
        runtime
            .machine()
            .expect("machine")
            .datasette()
            .sense_active()
    };
    runtime
        .command(&transport("tape-1", MediaTransportAction::Start))
        .expect("PLAY");
    assert!(playing(&runtime));
    runtime
        .command(&transport("tape-1", MediaTransportAction::Stop))
        .expect("STOP");
    assert!(!playing(&runtime));
    assert!(matches!(
        runtime.command(&transport("drive-8", MediaTransportAction::Start)),
        Err(MachineError::UnknownMediaSlot { .. })
    ));
}

fn rom(name: &str) -> Vec<u8> {
    let roms = PathBuf::from(std::env::var("HOME").expect("HOME")).join(".emu198x/roms");
    ["commodore-vic-20", "commodore-c64"]
        .iter()
        .find_map(|dir| std::fs::read(roms.join(dir).join(name)).ok())
        .unwrap_or_else(|| panic!("{name} not found under {}", roms.display()))
}

fn booted(model: Model, drive: bool) -> Session {
    let kernal = match model {
        Model::Vic20Ntsc => "kernal-ntsc.rom",
        Model::Vic20Pal => "kernal.rom",
    };
    let mut runtime =
        Vic20Runtime::new(model, rom(kernal), rom("basic.rom"), rom("char.rom")).expect("ROMs");
    if drive {
        runtime
            .attach_drive_1541(rom("1541.rom"))
            .expect("1541 DOS ROM");
    }
    let mut session = HeadlessSession::new_with_query_provider(
        runtime,
        model.frame_ticks(),
        Vic20SessionQueryProvider,
    );
    wait_for(&mut session, "READY.", 300);
    if drive {
        // The 1541 takes about a second longer to start than the computer,
        // and the KERNAL waits forever for a drive that is still starting.
        session.run_frames(100).expect("the drive starts");
    }
    session
}

/// The screen as text, for the letters, digits and punctuation BASIC prints.
fn screen(session: &Session) -> String {
    let machine = session.machine().machine().expect("machine");
    let base = u16::from(machine.peek(0x0288)) << 8;
    (0..506)
        .map(|cell| match machine.peek(base + cell) & 0x7F {
            code @ 1..=26 => char::from(code + 64),
            code @ 32..=63 => char::from(code),
            _ => ' ',
        })
        .collect()
}

fn wait_for(session: &mut Session, text: &str, frames: u32) {
    for _ in 0..frames {
        if screen(session).contains(text) {
            return;
        }
        session.run_frames(1).expect("runs");
    }
    panic!("no {text:?} in {frames} frames: {:?}", screen(session));
}

/// Type through the KERNAL's ten-character keyboard buffer.
fn type_text(session: &mut Session, text: &str) {
    for part in text.as_bytes().chunks(10) {
        let machine = session.machine_mut().machine_mut().expect("machine");
        for (at, &byte) in (0x0277u16..).zip(part) {
            machine.poke(at, byte);
        }
        machine.poke(0xC6, u8::try_from(part.len()).expect("at most ten"));
        session.run_frames(20).expect("types");
    }
}

fn save_and_load_a_tape(model: Model) {
    let mut session = booted(model, false);
    load(session.machine_mut(), "tape-1", MediaKind::Tape, &[], true).expect("blank tape");
    session
        .command(&transport("tape-1", MediaTransportAction::Start))
        .expect("RECORD and PLAY");
    type_text(&mut session, "10 PRINT\"ROUND\"+\"TRIP\"\rSAVE\"RT\"\r");
    wait_for(&mut session, "SAVING RT", 300);
    for _ in 0..3_000 {
        session.run_frames(1).expect("records");
        let text = screen(&session);
        if text
            .split("SAVING RT")
            .nth(1)
            .is_some_and(|after| after.contains("READY."))
        {
            break;
        }
    }
    let tap = session
        .machine()
        .flush_tape_image()
        .expect("encodes")
        .expect("writable");

    let mut session = booted(model, false);
    load(
        session.machine_mut(),
        "tape-1",
        MediaKind::Tape,
        &tap,
        false,
    )
    .expect("recorded tape");
    session
        .command(&transport("tape-1", MediaTransportAction::Start))
        .expect("PLAY");
    type_text(&mut session, "LOAD\rRUN\r");
    wait_for(&mut session, "FOUND RT", 1_500);
    wait_for(&mut session, "ROUNDTRIP", 3_000);
}

#[test]
#[ignore = "FIXTURE: needs VIC-20 ROM set — run with --ignored"]
fn pal_loads_back_a_tape_it_saved() {
    save_and_load_a_tape(Model::Vic20Pal);
}

#[test]
#[ignore = "FIXTURE: needs VIC-20 ROM set — run with --ignored"]
fn ntsc_loads_back_a_tape_it_saved() {
    save_and_load_a_tape(Model::Vic20Ntsc);
}

fn save_and_load_a_disk(model: Model) {
    let mut session = booted(model, true);
    load(
        session.machine_mut(),
        "drive-8",
        MediaKind::Disk,
        &blank_disk(),
        true,
    )
    .expect("blank disk");
    type_text(&mut session, "10 PRINT\"ROUND\"+\"TRIP\"\rSAVE\"RT\",8\r");
    wait_for(&mut session, "SAVING RT", 300);
    session.run_frames(900).expect("saves");
    let disk = session.machine().flush_drive8_image().expect("disk");
    assert_ne!(disk, blank_disk());

    let mut session = booted(model, true);
    load(
        session.machine_mut(),
        "drive-8",
        MediaKind::Disk,
        &disk,
        false,
    )
    .expect("saved disk");
    type_text(&mut session, "LOAD\"*\",8\rRUN\r");
    wait_for(&mut session, "ROUNDTRIP", 1_500);
}

#[test]
#[ignore = "FIXTURE: needs VIC-20 and 1541 ROMs — run with --ignored"]
fn pal_loads_back_a_disk_it_saved() {
    save_and_load_a_disk(Model::Vic20Pal);
}

#[test]
#[ignore = "FIXTURE: needs VIC-20 and 1541 ROMs — run with --ignored"]
fn ntsc_loads_back_a_disk_it_saved() {
    save_and_load_a_disk(Model::Vic20Ntsc);
}
