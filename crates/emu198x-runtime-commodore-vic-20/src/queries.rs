//! Family-owned query surface for the VIC-20 runtime.

use crate::machine::Vic20Machine as Vic20;
use emu198x_shell::{QueryError, QueryResult, SessionQueryProvider};
use serde_json::json;

use crate::runtime::Vic20Runtime;

pub(crate) const VIC20_QUERY_PATHS: &[&str] = &[
    "cpu.pc",
    "drive8.attached",
    "drive8.disk.inserted",
    "firmware.loaded",
    "machine.frame_count",
    "machine.master_clock",
    "machine.region",
    "ram.expansion",
    "ram.expansion_kb",
    "tape.loaded",
    "tape.motor_on",
    "tape.playing",
    "tape.pulse_count",
    "tape.pulse_index",
    "tape.sense",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vic20SessionQueryProvider;

impl SessionQueryProvider<Vic20Runtime> for Vic20SessionQueryProvider {
    fn query_paths(&self, _machine: &Vic20Runtime, prefix: Option<&str>) -> Vec<String> {
        let mut paths: Vec<String> = VIC20_QUERY_PATHS
            .iter()
            .copied()
            .filter(|p| prefix.is_none_or(|prefix| p.starts_with(prefix)))
            .map(str::to_owned)
            .collect();
        paths.sort_unstable();
        paths
    }

    fn query(&self, machine: &Vic20Runtime, path: &str) -> Result<Option<QueryResult>, QueryError> {
        let value = match path {
            "firmware.loaded" => json!(machine.machine().is_some()),
            "ram.expansion" => json!(machine.ram_expansion().to_string()),
            "ram.expansion_kb" => json!(machine.ram_expansion_kb()),
            "machine.region" => json!(format!("{:?}", machine.model().region())),
            "machine.frame_count" => json!(machine.machine().map_or(0, Vic20::frame_count)),
            "machine.master_clock" => {
                json!(machine.machine().map_or(0, Vic20::master_clock))
            }
            "drive8.attached" => json!(machine.drive8().is_some()),
            "drive8.disk.inserted" => json!(machine.disk_inserted()),
            "tape.loaded" => json!(loaded(machine, path)?.datasette().is_loaded()),
            "tape.motor_on" => json!(loaded(machine, path)?.datasette().motor_on()),
            "tape.playing" => json!(loaded(machine, path)?.datasette().is_playing()),
            "tape.pulse_count" => json!(loaded(machine, path)?.datasette().pulse_count()),
            "tape.pulse_index" => json!(loaded(machine, path)?.datasette().pulse_index()),
            "tape.sense" => json!(loaded(machine, path)?.datasette().sense_active()),
            "cpu.pc" => json!(loaded(machine, path)?.cpu().regs.pc),
            _ => return Ok(None),
        };
        Ok(Some(QueryResult {
            path: path.to_owned(),
            value,
        }))
    }
}

fn loaded<'a>(runtime: &'a Vic20Runtime, path: &str) -> Result<&'a Vic20, QueryError> {
    runtime
        .machine()
        .ok_or_else(|| QueryError::UnavailablePath {
            path: path.to_owned(),
            reason: "ROMs not loaded",
        })
}
