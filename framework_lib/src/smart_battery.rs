// Smart Battery System (SBS) protocol support
// Reference: https://www.ti.com/lit/ug/sluua43a/sluua43a.pdf
// Based on driver/battery/smart.c and include/battery_smart.h from EC codebase

use alloc::string::String;
use alloc::vec::Vec;

use rand::random;
use sha1::{Digest, Sha1};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::thread;
use std::time::Duration;

use crate::chromium_ec::i2c_passthrough::*;
use crate::chromium_ec::{CrosEc, EcError, EcResult};

/// Raw battery data that can be dumped to a file and loaded later
#[derive(Default)]
pub struct BatteryData {
    pub mode: u16,
    pub serial_num: u16,
    pub manufacture_date: u16,
    pub temperature: u16,
    pub voltage: u16,
    pub cell_voltage1: u16,
    pub cell_voltage2: u16,
    pub cell_voltage3: u16,
    pub cell_voltage4: u16,
    pub cycle_count: u16,
    pub device_name: String,
    pub manufacturer_name: String,
    pub current: u16,
    pub avg_current: u16,
    pub rel_state_of_charge: u16,
    pub abs_state_of_charge: u16,
    pub remaining_capacity: u16,
    pub full_charge_capacity: u16,
    pub charging_current: u16,
    pub charging_voltage: u16,
    pub battery_status: u16,
    pub design_capacity: u16,
    pub design_voltage: u16,
    pub device_chemistry: String,
    // Optional registers (None if the gauge refused them or the dump predates them)
    pub remaining_capacity_alarm: Option<u16>,
    pub remaining_time_alarm: Option<u16>,
    pub max_error: Option<u16>,
    pub run_time_to_empty: Option<u16>,
    pub avg_time_to_empty: Option<u16>,
    pub avg_time_to_full: Option<u16>,
    pub specification_info: Option<u16>,
    pub btp_discharge_set: Option<u16>,
    pub btp_charge_set: Option<u16>,
    pub soh_percent: Option<u16>,
    pub max_turbo_power: Option<u16>,
    pub sus_turbo_power: Option<u16>,
    pub turbo_pack_r: Option<u16>,
    pub turbo_sys_r: Option<u16>,
    pub turbo_edv: Option<u16>,
    pub max_turbo_current: Option<u16>,
    pub sus_turbo_current: Option<u16>,
    pub manufacturer_info: String,
    // ManufacturerAccess data (may be empty if the gauge refused it)
    pub state_of_health: Vec<u8>,
    pub operation_status: u32,
    pub safety_alert: u32,
    pub safety_status: u32,
    pub pf_alert: u32,
    pub pf_status: u32,
    pub lifetime1: Vec<u8>,
    pub lifetime2: Vec<u8>,
    pub lifetime3: Vec<u8>,
    pub lifetime4: Vec<u8>,
    pub lifetime5: Vec<u8>,
    pub firmware_version: Vec<u8>, // MAC 0x0002 response (up to 14 bytes)
    pub charging_status: Vec<u8>,
    pub gauging_status: Vec<u8>,
    pub da_status1: Vec<u8>,
    pub da_status2: Vec<u8>,
    pub cb_status: Vec<u8>,
    // Impedance Track data, empty if the gauge doesn't support it
    pub gauge_status1: Vec<u8>,
    pub gauge_status2: Vec<u8>,
    pub gauge_status3: Vec<u8>,
    /// LifeTime Data Blocks 6-12 (R3+): Time in each RSOC range, one block per temperature range
    pub lifetime_temp_soc: [Vec<u8>; 7],
    /// Charge temperature ranges from data flash, only available when unsealed
    pub temp_ranges: Vec<u8>,
}

impl BatteryData {
    /// Write raw data to a file in a simple text format
    pub fn write_to_file(&self, path: &Path) -> io::Result<()> {
        let mut file = File::create(path)?;
        writeln!(file, "# Smart Battery Raw Data Dump")?;
        writeln!(file, "# Format: key=hex_value or key=string")?;
        writeln!(file)?;
        writeln!(file, "mode={:04X}", self.mode)?;
        writeln!(file, "serial_num={:04X}", self.serial_num)?;
        writeln!(file, "manufacture_date={:04X}", self.manufacture_date)?;
        writeln!(file, "temperature={:04X}", self.temperature)?;
        writeln!(file, "voltage={:04X}", self.voltage)?;
        writeln!(file, "cell_voltage1={:04X}", self.cell_voltage1)?;
        writeln!(file, "cell_voltage2={:04X}", self.cell_voltage2)?;
        writeln!(file, "cell_voltage3={:04X}", self.cell_voltage3)?;
        writeln!(file, "cell_voltage4={:04X}", self.cell_voltage4)?;
        writeln!(file, "cycle_count={:04X}", self.cycle_count)?;
        writeln!(file, "device_name={}", self.device_name)?;
        writeln!(file, "manufacturer_name={}", self.manufacturer_name)?;
        writeln!(file, "current={:04X}", self.current)?;
        writeln!(file, "avg_current={:04X}", self.avg_current)?;
        writeln!(file, "rel_state_of_charge={:04X}", self.rel_state_of_charge)?;
        writeln!(file, "abs_state_of_charge={:04X}", self.abs_state_of_charge)?;
        writeln!(file, "remaining_capacity={:04X}", self.remaining_capacity)?;
        writeln!(
            file,
            "full_charge_capacity={:04X}",
            self.full_charge_capacity
        )?;
        writeln!(file, "charging_current={:04X}", self.charging_current)?;
        writeln!(file, "charging_voltage={:04X}", self.charging_voltage)?;
        writeln!(file, "battery_status={:04X}", self.battery_status)?;
        writeln!(file, "design_capacity={:04X}", self.design_capacity)?;
        writeln!(file, "design_voltage={:04X}", self.design_voltage)?;
        writeln!(file, "device_chemistry={}", self.device_chemistry)?;
        let optional = [
            ("remaining_capacity_alarm", self.remaining_capacity_alarm),
            ("remaining_time_alarm", self.remaining_time_alarm),
            ("max_error", self.max_error),
            ("run_time_to_empty", self.run_time_to_empty),
            ("avg_time_to_empty", self.avg_time_to_empty),
            ("avg_time_to_full", self.avg_time_to_full),
            ("specification_info", self.specification_info),
            ("btp_discharge_set", self.btp_discharge_set),
            ("btp_charge_set", self.btp_charge_set),
            ("soh_percent", self.soh_percent),
            ("max_turbo_power", self.max_turbo_power),
            ("sus_turbo_power", self.sus_turbo_power),
            ("turbo_pack_r", self.turbo_pack_r),
            ("turbo_sys_r", self.turbo_sys_r),
            ("turbo_edv", self.turbo_edv),
            ("max_turbo_current", self.max_turbo_current),
            ("sus_turbo_current", self.sus_turbo_current),
        ];
        for (key, value) in optional {
            if let Some(value) = value {
                writeln!(file, "{}={:04X}", key, value)?;
            }
        }
        writeln!(file, "manufacturer_info={}", self.manufacturer_info)?;
        writeln!(
            file,
            "state_of_health={}",
            hex_encode(&self.state_of_health)
        )?;
        writeln!(file, "operation_status={:08X}", self.operation_status)?;
        writeln!(file, "safety_alert={:08X}", self.safety_alert)?;
        writeln!(file, "safety_status={:08X}", self.safety_status)?;
        writeln!(file, "pf_alert={:08X}", self.pf_alert)?;
        writeln!(file, "pf_status={:08X}", self.pf_status)?;
        writeln!(file, "lifetime1={}", hex_encode(&self.lifetime1))?;
        writeln!(file, "lifetime2={}", hex_encode(&self.lifetime2))?;
        writeln!(file, "lifetime3={}", hex_encode(&self.lifetime3))?;
        writeln!(file, "lifetime4={}", hex_encode(&self.lifetime4))?;
        writeln!(file, "lifetime5={}", hex_encode(&self.lifetime5))?;
        writeln!(
            file,
            "firmware_version={}",
            hex_encode(&self.firmware_version)
        )?;
        writeln!(
            file,
            "charging_status={}",
            hex_encode(&self.charging_status)
        )?;
        writeln!(file, "gauging_status={}", hex_encode(&self.gauging_status))?;
        writeln!(file, "da_status1={}", hex_encode(&self.da_status1))?;
        writeln!(file, "da_status2={}", hex_encode(&self.da_status2))?;
        writeln!(file, "cb_status={}", hex_encode(&self.cb_status))?;
        writeln!(file, "temp_ranges={}", hex_encode(&self.temp_ranges))?;
        writeln!(file, "gauge_status1={}", hex_encode(&self.gauge_status1))?;
        writeln!(file, "gauge_status2={}", hex_encode(&self.gauge_status2))?;
        writeln!(file, "gauge_status3={}", hex_encode(&self.gauge_status3))?;
        for (i, block) in self.lifetime_temp_soc.iter().enumerate() {
            writeln!(file, "lifetime{}={}", i + 6, hex_encode(block))?;
        }
        Ok(())
    }

    /// Read raw data from a dump file
    pub fn read_from_file(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        let mut data = BatteryData::default();

        for line in reader.lines() {
            let line = line?;
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                match key {
                    "mode" => data.mode = u16::from_str_radix(value, 16).unwrap_or(0),
                    "serial_num" => data.serial_num = u16::from_str_radix(value, 16).unwrap_or(0),
                    "manufacture_date" => {
                        data.manufacture_date = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "temperature" => data.temperature = u16::from_str_radix(value, 16).unwrap_or(0),
                    "voltage" => data.voltage = u16::from_str_radix(value, 16).unwrap_or(0),
                    "cell_voltage1" => {
                        data.cell_voltage1 = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "cell_voltage2" => {
                        data.cell_voltage2 = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "cell_voltage3" => {
                        data.cell_voltage3 = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "cell_voltage4" => {
                        data.cell_voltage4 = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "cycle_count" => data.cycle_count = u16::from_str_radix(value, 16).unwrap_or(0),
                    "device_name" => data.device_name = value.to_string(),
                    "manufacturer_name" => data.manufacturer_name = value.to_string(),
                    "current" => data.current = u16::from_str_radix(value, 16).unwrap_or(0),
                    "avg_current" => data.avg_current = u16::from_str_radix(value, 16).unwrap_or(0),
                    "rel_state_of_charge" => {
                        data.rel_state_of_charge = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "abs_state_of_charge" => {
                        data.abs_state_of_charge = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "remaining_capacity" => {
                        data.remaining_capacity = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "full_charge_capacity" => {
                        data.full_charge_capacity = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "charging_current" => {
                        data.charging_current = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "charging_voltage" => {
                        data.charging_voltage = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "battery_status" => {
                        data.battery_status = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "design_capacity" => {
                        data.design_capacity = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "design_voltage" => {
                        data.design_voltage = u16::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "device_chemistry" => data.device_chemistry = value.to_string(),
                    "remaining_capacity_alarm" => {
                        data.remaining_capacity_alarm = u16::from_str_radix(value, 16).ok()
                    }
                    "remaining_time_alarm" => {
                        data.remaining_time_alarm = u16::from_str_radix(value, 16).ok()
                    }
                    "max_error" => data.max_error = u16::from_str_radix(value, 16).ok(),
                    "run_time_to_empty" => {
                        data.run_time_to_empty = u16::from_str_radix(value, 16).ok()
                    }
                    "avg_time_to_empty" => {
                        data.avg_time_to_empty = u16::from_str_radix(value, 16).ok()
                    }
                    "avg_time_to_full" => {
                        data.avg_time_to_full = u16::from_str_radix(value, 16).ok()
                    }
                    "specification_info" => {
                        data.specification_info = u16::from_str_radix(value, 16).ok()
                    }
                    "btp_discharge_set" => {
                        data.btp_discharge_set = u16::from_str_radix(value, 16).ok()
                    }
                    "btp_charge_set" => data.btp_charge_set = u16::from_str_radix(value, 16).ok(),
                    "soh_percent" => data.soh_percent = u16::from_str_radix(value, 16).ok(),
                    "max_turbo_power" => data.max_turbo_power = u16::from_str_radix(value, 16).ok(),
                    "sus_turbo_power" => data.sus_turbo_power = u16::from_str_radix(value, 16).ok(),
                    "turbo_pack_r" => data.turbo_pack_r = u16::from_str_radix(value, 16).ok(),
                    "turbo_sys_r" => data.turbo_sys_r = u16::from_str_radix(value, 16).ok(),
                    "turbo_edv" => data.turbo_edv = u16::from_str_radix(value, 16).ok(),
                    "max_turbo_current" => {
                        data.max_turbo_current = u16::from_str_radix(value, 16).ok()
                    }
                    "sus_turbo_current" => {
                        data.sus_turbo_current = u16::from_str_radix(value, 16).ok()
                    }
                    "manufacturer_info" => data.manufacturer_info = value.to_string(),
                    "state_of_health" => data.state_of_health = hex_decode(value),
                    "operation_status" => {
                        data.operation_status = u32::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "safety_alert" => {
                        data.safety_alert = u32::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "safety_status" => {
                        data.safety_status = u32::from_str_radix(value, 16).unwrap_or(0)
                    }
                    "pf_alert" => data.pf_alert = u32::from_str_radix(value, 16).unwrap_or(0),
                    "pf_status" => data.pf_status = u32::from_str_radix(value, 16).unwrap_or(0),
                    "lifetime1" => data.lifetime1 = hex_decode(value),
                    "lifetime2" => data.lifetime2 = hex_decode(value),
                    "lifetime3" => data.lifetime3 = hex_decode(value),
                    "lifetime4" => data.lifetime4 = hex_decode(value),
                    "lifetime5" => data.lifetime5 = hex_decode(value),
                    "firmware_version" => data.firmware_version = hex_decode(value),
                    "charging_status" => data.charging_status = hex_decode(value),
                    "gauging_status" => data.gauging_status = hex_decode(value),
                    "da_status1" => data.da_status1 = hex_decode(value),
                    "da_status2" => data.da_status2 = hex_decode(value),
                    "cb_status" => data.cb_status = hex_decode(value),
                    "temp_ranges" => data.temp_ranges = hex_decode(value),
                    "gauge_status1" => data.gauge_status1 = hex_decode(value),
                    "gauge_status2" => data.gauge_status2 = hex_decode(value),
                    "gauge_status3" => data.gauge_status3 = hex_decode(value),
                    _ => {
                        // lifetime6 to lifetime12, ignore other unknown keys for forward compatibility
                        let block = key
                            .strip_prefix("lifetime")
                            .and_then(|n| n.parse::<usize>().ok());
                        if let Some(n @ 6..=12) = block {
                            data.lifetime_temp_soc[n - 6] = hex_decode(value);
                        }
                    }
                }
            }
        }
        Ok(data)
    }
}

fn hex_encode(data: &[u8]) -> String {
    data.iter().map(|b| format!("{:02X}", b)).collect()
}

fn hex_decode(s: &str) -> Vec<u8> {
    let (pairs, _) = s.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .filter_map(|pair| {
            let pair = core::str::from_utf8(pair).ok()?;
            u8::from_str_radix(pair, 16).ok()
        })
        .collect()
}

fn finish_unsealed<T>(result: EcResult<T>, seal_result: EcResult<()>) -> EcResult<T> {
    match (result, seal_result) {
        (result, Ok(())) => result,
        (Ok(_), Err(seal_error)) => Err(EcError::DeviceError(format!(
            "Failed to re-seal battery: {:?}",
            seal_error
        ))),
        (Err(error), Err(seal_error)) => Err(EcError::DeviceError(format!(
            "Battery operation failed: {:?}. Also failed to re-seal battery: {:?}",
            error, seal_error
        ))),
    }
}

#[repr(u16)]
enum SmartBatReg {
    Mode = 0x03,
    Temp = 0x08,
    Voltage = 0x09,
    Current = 0x0A,
    AverageCurrent = 0x0B,
    RelativeStateOfCharge = 0x0D,
    AbsoluteStateOfCharge = 0x0E,
    RemainingCapacity = 0x0F,
    FullChargeCapacity = 0x10,
    ChargingCurrent = 0x14,
    ChargingVoltage = 0x15,
    BatteryStatus = 0x16,
    CycleCount = 0x17,
    DesignCapacity = 0x18,
    DesignVoltage = 0x19,
    ManufactureDate = 0x1B,
    SerialNum = 0x1C,
    ManufacturerName = 0x20,
    DeviceName = 0x21,
    DeviceChemistry = 0x22,
    Authenticate = 0x2F,
    CellVoltage4 = 0x3C,
    CellVoltage3 = 0x3D,
    CellVoltage2 = 0x3E,
    CellVoltage1 = 0x3F,
}

/// Optional SBS registers, readable in SEALED mode on bq40z50.
/// Not all of them exist on every firmware revision.
#[repr(u16)]
enum OptionalReg {
    RemainingCapacityAlarm = 0x01,
    RemainingTimeAlarm = 0x02,
    MaxError = 0x0C,
    RunTimeToEmpty = 0x11,
    AverageTimeToEmpty = 0x12,
    AverageTimeToFull = 0x13,
    SpecificationInfo = 0x1A,
    BtpDischargeSet = 0x4A,
    BtpChargeSet = 0x4B,
    StateOfHealth = 0x4F,
    MaxTurboPwr = 0x59,
    SusTurboPwr = 0x5A,
    TurboPackR = 0x5B,
    TurboSysR = 0x5C,
    TurboEdv = 0x5D,
    MaxTurboCurr = 0x5E,
    SusTurboCurr = 0x5F,
    ManufacturerInfo = 0x70,
}

/// ManufacturerAccess sub-commands, read through ManufacturerBlockAccess (0x44)
/// The gauge also has SBS register aliases with the same numbers, but those
/// are not accessible in SEALED mode, while these MAC commands are.
/// On EC Console can read these with battmfgacc command if CONFIG_CMD_BATT_MFG_ACCESS
#[repr(u16)]
enum ManufReg {
    SafetyAlert = 0x50,
    SafetyStatus = 0x51,
    PFAlert = 0x52,
    PFStatus = 0x53,
    OperationStatus = 0x54,
    ChargingStatus = 0x55,
    GaugingStatus = 0x56,
    LifeTimeDataBlock1 = 0x60,
    LifeTimeDataBlock2 = 0x61,
    LifeTimeDataBlock3 = 0x62,
    LifeTimeDataBlock4 = 0x63,
    LifeTimeDataBlock5 = 0x64,
    LifeTimeDataBlock6 = 0x65,
    DAStatus1 = 0x71,
    DAStatus2 = 0x72,
    GaugeStatus1 = 0x73,
    GaugeStatus2 = 0x74,
    GaugeStatus3 = 0x75,
    CBStatus = 0x76,
    Soh = 0x77,
}

/// Decode OperationStatus register bits (BQ40z50)
/// Based on TI bq40z50-R2 (SLUUA43A) and bq40z50-R3 (SLUUBU5A) datasheets
fn decode_operation_status(value: u32, is_r3: bool) -> Vec<&'static str> {
    let mut flags = Vec::new();
    if value & (1 << 0) != 0 {
        flags.push("PRES (System Present Low)");
    }
    if value & (1 << 1) != 0 {
        flags.push("DSG (Discharge FET On)");
    }
    if value & (1 << 2) != 0 {
        flags.push("CHG (Charge FET On)");
    }
    if value & (1 << 3) != 0 {
        flags.push("PCHG (Precharge FET On)");
    }
    if value & (1 << 4) != 0 && is_r3 {
        flags.push("ACTHR (Accumulated Charge Threshold)");
    }
    if value & (1 << 5) != 0 {
        flags.push("FUSE (Fuse Active)");
    }
    if value & (1 << 6) != 0 && is_r3 {
        flags.push("EMSHUT (Emergency FET Shutdown)");
    }
    if value & (1 << 7) != 0 {
        flags.push("BTP_INT (Battery Trip Point)");
    }
    // Bits 8-9: Security mode (00=Reserved, 01=FullAccess, 10=Unsealed, 11=Sealed)
    let sec_mode = (value >> 8) & 0x03;
    match sec_mode {
        1 => flags.push("SEC=FullAccess"),
        2 => flags.push("SEC=Unsealed"),
        3 => flags.push("SEC=Sealed"),
        _ => {}
    }
    if value & (1 << 10) != 0 {
        flags.push("SDV (Shutdown Low Voltage)");
    }
    if value & (1 << 11) != 0 {
        flags.push("SS (Safety Status)");
    }
    if value & (1 << 12) != 0 {
        flags.push("PF (Permanent Failure)");
    }
    if value & (1 << 13) != 0 {
        flags.push("XDSG (Discharge Disabled)");
    }
    if value & (1 << 14) != 0 {
        flags.push("XCHG (Charge Disabled)");
    }
    if value & (1 << 15) != 0 {
        flags.push("SLEEP (Sleep Mode)");
    }
    if value & (1 << 16) != 0 {
        flags.push("SDM (Shutdown Command)");
    }
    if value & (1 << 17) != 0 {
        flags.push("LED (LED Display)");
    }
    if value & (1 << 18) != 0 {
        flags.push("AUTH (Authentication)");
    }
    if value & (1 << 19) != 0 {
        flags.push("AUTOCALM (Auto CC Offset)");
    }
    if value & (1 << 20) != 0 {
        flags.push("CAL (Calibration)");
    }
    if value & (1 << 21) != 0 {
        flags.push("CAL_OFFSET (Cal Offset)");
    }
    if value & (1 << 22) != 0 {
        flags.push("XL (400kHz Mode)");
    }
    if value & (1 << 23) != 0 {
        flags.push("SLEEPM (Sleep Cmd Active)");
    }
    if value & (1 << 24) != 0 {
        flags.push("INIT (Initialization)");
    }
    if value & (1 << 25) != 0 {
        flags.push("SMBLCAL (SMBus Cal)");
    }
    if value & (1 << 26) != 0 {
        flags.push("SLPAD (Sleep via Adapter)");
    }
    if value & (1 << 27) != 0 {
        flags.push("SLPCC (Sleep via CC)");
    }
    if value & (1 << 28) != 0 {
        flags.push("CB (Cell Balancing)");
    }
    if value & (1 << 29) != 0 {
        if is_r3 {
            flags.push("DISCONN (System Disconnect)");
        } else {
            flags.push("EMSHUT (Emergency Shutdown)");
        }
    }
    if value & (1 << 30) != 0 && is_r3 {
        flags.push("PSSHUT (Power Saving Shutdown)");
    }
    if value & (1 << 31) != 0 && is_r3 {
        flags.push("IOSHUT (IO-Based Shutdown)");
    }
    flags
}

/// Decode SafetyAlert register bits (BQ40z50)
/// Based on TI bq40z50-R2 (SLUUA43A) and bq40z50-R3 (SLUUBU5A) datasheets
///
/// SafetyAlert and SafetyStatus share most bits, but the non-latched
/// overload and short-circuit bits (AOLD, ASCC, ASCD) exist only in
/// SafetyStatus, while the timeout suspend bits (PTOS, CTOS) exist only
/// in SafetyAlert.
fn decode_safety_alert(value: u32) -> Vec<&'static str> {
    decode_safety_bits(value, false)
}

/// Decode SafetyStatus register bits (BQ40z50)
fn decode_safety_status(value: u32) -> Vec<&'static str> {
    decode_safety_bits(value, true)
}

fn decode_safety_bits(value: u32, is_status: bool) -> Vec<&'static str> {
    let mut flags = Vec::new();
    if value & (1 << 0) != 0 {
        flags.push("CUV (Cell Under-Voltage)");
    }
    if value & (1 << 1) != 0 {
        flags.push("COV (Cell Over-Voltage)");
    }
    if value & (1 << 2) != 0 {
        flags.push("OCC1 (Over-Current Charge Tier1)");
    }
    if value & (1 << 3) != 0 {
        flags.push("OCC2 (Over-Current Charge Tier2)");
    }
    if value & (1 << 4) != 0 {
        flags.push("OCD1 (Over-Current Discharge Tier1)");
    }
    if value & (1 << 5) != 0 {
        flags.push("OCD2 (Over-Current Discharge Tier2)");
    }
    if value & (1 << 6) != 0 && is_status {
        flags.push("AOLD (Overload in Discharge)");
    }
    if value & (1 << 7) != 0 {
        flags.push("AOLDL (Overload in Discharge Latch)");
    }
    if value & (1 << 8) != 0 && is_status {
        flags.push("ASCC (Short-Circuit Charge)");
    }
    if value & (1 << 9) != 0 {
        flags.push("ASCCL (Short-Circuit Charge Latch)");
    }
    if value & (1 << 10) != 0 && is_status {
        flags.push("ASCD (Short-Circuit Discharge)");
    }
    if value & (1 << 11) != 0 {
        flags.push("ASCDL (Short-Circuit Discharge Latch)");
    }
    if value & (1 << 12) != 0 {
        flags.push("OTC (Over-Temp Charge)");
    }
    if value & (1 << 13) != 0 {
        flags.push("OTD (Over-Temp Discharge)");
    }
    if value & (1 << 14) != 0 {
        flags.push("CUVC (Cell Under-Voltage Compensated)");
    }
    if value & (1 << 16) != 0 {
        flags.push("OTF (Over-Temp FET)");
    }
    if value & (1 << 18) != 0 {
        flags.push("PTO (Precharge Timeout)");
    }
    if value & (1 << 19) != 0 && !is_status {
        flags.push("PTOS (Precharge Timeout Suspend)");
    }
    if value & (1 << 20) != 0 {
        flags.push("CTO (Charge Timeout)");
    }
    if value & (1 << 21) != 0 && !is_status {
        flags.push("CTOS (Charge Timeout Suspend)");
    }
    if value & (1 << 22) != 0 {
        flags.push("OC (Overcharge)");
    }
    if value & (1 << 23) != 0 {
        flags.push("CHGC (Overcharge Current)");
    }
    if value & (1 << 24) != 0 {
        flags.push("CHGV (Overcharge Voltage)");
    }
    if value & (1 << 25) != 0 {
        flags.push("PCHGC (Over Precharge Current)");
    }
    if value & (1 << 26) != 0 {
        flags.push("UTC (Under-Temp Charge)");
    }
    if value & (1 << 27) != 0 {
        flags.push("UTD (Under-Temp Discharge)");
    }
    if value & (1 << 28) != 0 {
        flags.push("COVL (Cell Over-Voltage Latch)");
    }
    if value & (1 << 29) != 0 {
        flags.push("OCDL (Over-Current Discharge Latch)");
    }
    flags
}

/// Decode PFAlert/PFStatus register bits (BQ40z50)
/// Based on TI bq40z50-R2 (SLUUA43A) and bq40z50-R3 (SLUUBU5A) datasheets
fn decode_pf_status(value: u32, is_r3: bool) -> Vec<&'static str> {
    let mut flags = Vec::new();
    // Lower 16 bits (PFAlert 0x0052 / PFStatus 0x0053)
    if value & (1 << 0) != 0 {
        flags.push("SUV (Safety Cell Under-Voltage)");
    }
    if value & (1 << 1) != 0 {
        flags.push("SOV (Safety Cell Over-Voltage)");
    }
    if value & (1 << 2) != 0 {
        flags.push("SOCC (Safety Over-Current Charge)");
    }
    if value & (1 << 3) != 0 {
        flags.push("SOCD (Safety Over-Current Discharge)");
    }
    if value & (1 << 4) != 0 {
        flags.push("SOT (Safety Over-Temp Cell)");
    }
    if value & (1 << 5) != 0 {
        flags.push("COVL (Cell Over-Voltage Latch)");
    }
    if value & (1 << 6) != 0 {
        flags.push("SOTF (Safety Over-Temp FET)");
    }
    if value & (1 << 7) != 0 {
        flags.push("QIM (QMax Imbalance)");
    }
    if value & (1 << 8) != 0 {
        flags.push("CB (Cell Balancing Failure)");
    }
    if value & (1 << 9) != 0 {
        flags.push("IMP (Impedance Failure)");
    }
    if value & (1 << 10) != 0 {
        flags.push("CD (Coulomb Counter Failure)");
    }
    if value & (1 << 11) != 0 {
        flags.push("VIMR (Voltage Imbalance at Rest)");
    }
    if value & (1 << 12) != 0 {
        flags.push("VIMA (Voltage Imbalance Active)");
    }
    if value & (1 << 13) != 0 {
        flags.push("AOLDL (Overload in Discharge Latch)");
    }
    if value & (1 << 14) != 0 {
        flags.push("ASCCL (Short-Circuit Charge Latch)");
    }
    if value & (1 << 15) != 0 {
        flags.push("ASCDL (Short-Circuit Discharge Latch)");
    }
    // Upper 16 bits
    if value & (1 << 16) != 0 {
        flags.push("CFETF (Charge FET Failure)");
    }
    if value & (1 << 17) != 0 {
        flags.push("DFETF (Discharge FET Failure)");
    }
    if value & (1 << 18) != 0 {
        flags.push("OCDL (Over-Current Discharge Latch)");
    }
    if value & (1 << 19) != 0 {
        flags.push("FUSE (Chemical Fuse Failure)");
    }
    if value & (1 << 20) != 0 {
        flags.push("AFER (AFE Register Failure)");
    }
    if value & (1 << 21) != 0 {
        flags.push("AFEC (AFE Communication Failure)");
    }
    if value & (1 << 22) != 0 {
        flags.push("2LVL (Second Level Safety)");
    }
    if value & (1 << 23) != 0 {
        flags.push("PTC (Open PTC Failure)");
    }
    if value & (1 << 24) != 0 {
        flags.push("IFC (Instruction Flash Checksum)");
    }
    if value & (1 << 25) != 0 {
        if is_r3 {
            flags.push("FORCE (Manual PF)");
        } else {
            flags.push("OPNCELL (Open Cell Voltage Connection)");
        }
    }
    if value & (1 << 26) != 0 {
        flags.push("DFW (Data Flash Wearout)");
    }
    if value & (1 << 28) != 0 {
        flags.push("TS1 (Open Thermistor TS1)");
    }
    if value & (1 << 29) != 0 {
        flags.push("TS2 (Open Thermistor TS2)");
    }
    if value & (1 << 30) != 0 {
        flags.push("TS3 (Open Thermistor TS3)");
    }
    if value & (1 << 31) != 0 {
        flags.push("TS4 (Open Thermistor TS4)");
    }
    flags
}

/// Decode ChargingStatus bits (BQ40z50)
/// Based on TI bq40z50-R2 (SLUUA43A), bq40z50-R3 (SLUUBU5A) and bq40z50-R4 (SLUUCH2) datasheets
/// R3 inserted SU at bit 13, which shifts the bits above it by one.
/// R4 has the same layout as R3 and adds the degradation mode in bits 22-23.
fn decode_charging_status(value: u32, is_r3: bool) -> Vec<&'static str> {
    let mut flags = Vec::new();
    // Temperature range flags
    let bits = [
        (0, "UT (Under-Temperature)"),
        (1, "LT (Low Temperature)"),
        (2, "STL (Standard Temperature Low)"),
        (3, "RT (Recommended Temperature)"),
        (4, "STH (Standard Temperature High)"),
        (5, "HT (High Temperature)"),
        (6, "OT (Over-Temperature)"),
        (8, "PV (Precharge Voltage Region)"),
        (9, "LV (Low Voltage Region)"),
        (10, "MV (Mid Voltage Region)"),
        (11, "HV (High Voltage Region)"),
        (12, "IN (Charge Inhibit)"),
    ];
    let upper: &[(u32, &str)] = if is_r3 {
        &[
            (13, "SU (Charge Suspend)"),
            (14, "MCHG (Maintenance Charge)"),
            (15, "VCT (Charge Termination)"),
            (16, "CCR (Charging Current Rate of Change)"),
            (17, "CVR (Charging Voltage Rate of Change)"),
            (18, "CCC (Charging Loss Compensation)"),
            (19, "NCT (Near Charge Termination)"),
            (20, "ERM (Elevated RSOC Mode)"),
            (21, "ERETM (Elevated RSOC and Temperature Mode)"),
        ]
    } else {
        &[
            (13, "MCHG (Maintenance Charge)"),
            (14, "VCT (Charge Termination)"),
            (15, "CCR (Charging Current Rate of Change)"),
            (16, "CVR (Charging Voltage Rate of Change)"),
            (17, "CCC (Charging Loss Compensation)"),
        ]
    };
    for (bit, name) in bits.iter().chain(upper.iter()) {
        if value & (1 << bit) != 0 {
            flags.push(*name);
        }
    }
    // Reserved on R3, so always 0 there
    if is_r3 {
        match (value >> 22) & 0x03 {
            1 => flags.push("DEG=CycleCount (Cycle Count Based Charge Degradation)"),
            2 => flags.push("DEG=SOH (SOH Based Charge Degradation)"),
            3 => flags.push("DEG=Runtime (Runtime Based Charge Degradation)"),
            _ => {}
        }
    }
    flags
}

/// Decode GaugingStatus bits (BQ40z50), same on R2, R3 and R4
/// except OCVPRED, which only R4 has.
fn decode_gauging_status(value: u32) -> Vec<&'static str> {
    let bits = [
        (0, "FD (Fully Discharged)"),
        (1, "FC (Fully Charged)"),
        (2, "TD (Terminate Discharge)"),
        (3, "TC (Terminate Charge)"),
        (4, "BAL_EN (Cell Balancing Possible)"),
        (5, "EDV (End-of-Discharge Voltage Reached)"),
        (6, "DSG (Charging Not Detected)"),
        (7, "CF (Condition Cycle Needed)"),
        (8, "REST (OCV Reading Taken)"),
        (10, "R_DIS (Resistance Updates Disabled)"),
        (11, "VOK (Voltages OK for QMax Update)"),
        (12, "QEN (Impedance Track Enabled)"),
        (13, "SLPQMax (OCV Update in Sleep)"),
        (14, "OCVPRED (Fast OCV Prediction in Relax)"),
        (15, "NSFM (Negative Ra Scale Factor)"),
        (16, "VDQ (Discharge Qualified for Learning)"),
        (17, "QMax (Toggles on QMax Update)"),
        (18, "RX (Toggles on Resistance Update)"),
        (19, "LDMD (Constant Power Load Mode)"),
        (20, "OCVFR (OCV in Flat Region)"),
    ];
    bits.iter()
        .filter(|(bit, _)| value & (1 << bit) != 0)
        .map(|(_, name)| *name)
        .collect()
}

/// Combine up to 4 little endian bytes into a u32
fn le_u32(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .take(4)
        .enumerate()
        .fold(0, |acc, (i, b)| acc | (*b as u32) << (i * 8))
}

/// Decode BatteryStatus register bits (SBS spec)
fn decode_battery_status(value: u16) -> Vec<&'static str> {
    let mut flags = Vec::new();
    // Error code (bits 0-3)
    match value & 0x0F {
        0 => {}
        1 => flags.push("EC=Busy"),
        2 => flags.push("EC=ReservedCommand"),
        3 => flags.push("EC=Unsupported"),
        4 => flags.push("EC=AccessDenied"),
        5 => flags.push("EC=Overflow"),
        6 => flags.push("EC=BadSize"),
        7 => flags.push("EC=Unknown"),
        _ => flags.push("EC=Reserved"),
    }
    if value & (1 << 4) != 0 {
        flags.push("FD (Fully Discharged)");
    }
    if value & (1 << 5) != 0 {
        flags.push("FC (Fully Charged)");
    }
    if value & (1 << 6) != 0 {
        flags.push("DSG (Discharging)");
    }
    if value & (1 << 7) != 0 {
        flags.push("INIT (Initialization)");
    }
    if value & (1 << 8) != 0 {
        flags.push("RTA (Remaining Time Alarm)");
    }
    if value & (1 << 9) != 0 {
        flags.push("RCA (Remaining Capacity Alarm)");
    }
    if value & (1 << 11) != 0 {
        flags.push("TDA (Terminate Discharge Alarm)");
    }
    if value & (1 << 12) != 0 {
        flags.push("OTA (Over Temperature Alarm)");
    }
    if value & (1 << 14) != 0 {
        flags.push("TCA (Terminate Charge Alarm)");
    }
    if value & (1 << 15) != 0 {
        flags.push("OCA (Over-Charged Alarm)");
    }
    flags
}

/// Print status flags with hex value (for Safety/PF registers)
fn print_status_flags(label: &str, value: u32, flags: Vec<&str>) {
    if value == 0 {
        println!("{}: (OK)", label);
    } else {
        println!("{}: 0x{:08X}", label, value);
        for flag in flags {
            println!("  - {}", flag);
        }
    }
}

/// Print operation status flags on multiple lines
fn print_operation_status(value: u32, is_r3: bool) {
    let flags = decode_operation_status(value, is_r3);
    println!("Operation Status: 0x{:08X}", value);
    for flag in flags {
        println!("  - {}", flag);
    }
}

/// Calculates the HMAC using TI's specific nested SHA-1 method.
/// Formula: SHA1( Key || SHA1( Key || Challenge ) )
/// Note: TI batteries expect bytes in reversed order
fn calculate_ti_hmac(key: &[u8; 16], challenge: &[u8; 20]) -> [u8; 20] {
    // Reverse challenge bytes as per TI spec
    let mut challenge_rev = *challenge;
    challenge_rev.reverse();

    // 1. Inner Hash: SHA1( Key + Challenge_reversed )
    let mut inner_hasher = Sha1::new();
    inner_hasher.update(key);
    inner_hasher.update(challenge_rev);
    let inner_digest = inner_hasher.finalize();

    // 2. Outer Hash: SHA1( Key + Inner_Digest )
    let mut outer_hasher = Sha1::new();
    outer_hasher.update(key);
    outer_hasher.update(inner_digest);
    let outer_digest = outer_hasher.finalize();

    // Convert GenericArray to standard [u8; 20] and reverse for output
    let mut result = [0u8; 20];
    result.copy_from_slice(&outer_digest);
    result.reverse();
    result
}

/// Reads a line from stdin without echoing (for sensitive input like keys)
///
/// If stdin isn't a terminal (e.g. input is piped in), there is no echo to
/// disable, so just read the line.
fn read_password() -> io::Result<String> {
    use std::io::IsTerminal;

    if io::stdin().is_terminal() {
        return read_password_tty();
    }

    let mut input = String::new();
    io::stdin().lock().read_line(&mut input)?;
    // End the prompt line
    println!();
    Ok(input)
}

#[cfg(unix)]
fn read_password_tty() -> io::Result<String> {
    use nix::sys::termios::{self, LocalFlags, SetArg};
    use std::io::BufRead;
    use std::os::fd::AsFd;

    let stdin = io::stdin();
    let fd = stdin.as_fd();

    // Save original terminal settings
    let original = termios::tcgetattr(fd)?;

    // Disable echo
    let mut noecho = original.clone();
    noecho.local_flags.remove(LocalFlags::ECHO);
    termios::tcsetattr(fd, SetArg::TCSANOW, &noecho)?;

    // Read the line
    let mut input = String::new();
    let result = stdin.lock().read_line(&mut input);

    // Restore original settings
    termios::tcsetattr(fd, SetArg::TCSANOW, &original)?;

    // Print newline since echo was disabled
    println!();

    result?;
    Ok(input)
}

#[cfg(windows)]
fn read_password_tty() -> io::Result<String> {
    use std::io::BufRead;
    use windows::Win32::System::Console::{
        GetConsoleMode, GetStdHandle, SetConsoleMode, CONSOLE_MODE, ENABLE_ECHO_INPUT,
        STD_INPUT_HANDLE,
    };

    unsafe {
        let handle = GetStdHandle(STD_INPUT_HANDLE)
            .map_err(|e| io::Error::other(format!("Failed to get stdin handle: {}", e)))?;

        let mut mode = CONSOLE_MODE::default();
        GetConsoleMode(handle, &mut mode)
            .map_err(|e| io::Error::other(format!("Failed to get console mode: {}", e)))?;

        // Disable echo
        let noecho = CONSOLE_MODE(mode.0 & !ENABLE_ECHO_INPUT.0);
        SetConsoleMode(handle, noecho)
            .map_err(|e| io::Error::other(format!("Failed to set console mode: {}", e)))?;

        // Read the line
        let mut input = String::new();
        let result = io::stdin().lock().read_line(&mut input);

        // Restore original mode
        let _ = SetConsoleMode(handle, mode);

        // Print newline since echo was disabled
        println!();

        result?;
        Ok(input)
    }
}

pub struct SmartBattery {
    i2c_port: u8,
    i2c_addr: u16,
}

impl Default for SmartBattery {
    fn default() -> Self {
        Self::new()
    }
}

impl SmartBattery {
    pub fn new() -> Self {
        SmartBattery {
            // Same on all our Nuvoton ECs
            i2c_port: 3,
            // 0x0B 7-bit, 0x16 8-bit address
            // Same for all our batteries, they use the same IC
            i2c_addr: 0x16,
        }
    }

    /// Unseal and check that the gauge actually left SEALED mode.
    /// The gauge doesn't report a wrong key, it just stays sealed.
    fn unseal(&self, ec: &CrosEc, key1: u16, key2: u16) -> EcResult<()> {
        // The EC writes its own commands to ManufacturerAccess, which can
        // land between the two key words. So try a second time.
        const ATTEMPTS: usize = 2;
        for _ in 0..ATTEMPTS {
            self.smbus_write_block(ec, 0x00, &key2.to_le_bytes())?;
            self.smbus_write_block(ec, 0x00, &key1.to_le_bytes())?;
            thread::sleep(Duration::from_millis(100));

            // OperationStatus bits 8-9: 11 = SEALED
            let status = self.mac_u32(ec, ManufReg::OperationStatus as u16)?;
            if (status >> 8) & 0x03 != 0x03 {
                return Ok(());
            }
        }
        Err(EcError::DeviceError(
            "Battery is still sealed after sending the unseal key. Check the key: \
             the lower 16 bits are sent first, e.g. 36720414 sends 0x0414 then 0x3672"
                .to_string(),
        ))
    }

    fn seal(&self, ec: &CrosEc) -> EcResult<()> {
        self.smbus_write_block(ec, 0x00, &[0x30, 0x00])
    }

    /// Raw I2C read without SMBus block length prefix handling.
    /// Guarantees the returned buffer holds exactly `len` bytes.
    fn read_raw(&self, ec: &CrosEc, addr: u16, len: u16) -> EcResult<Vec<u8>> {
        let i2c_response = i2c_read(ec, self.i2c_port, self.i2c_addr >> 1, addr, len)?;
        i2c_response.is_successful()?;
        if i2c_response.data.len() != len as usize {
            return Err(EcError::DeviceError(format!(
                "Expected {} bytes but EC returned {} from register 0x{:02X}",
                len,
                i2c_response.data.len(),
                addr
            )));
        }
        Ok(i2c_response.data)
    }

    fn read_i16(&self, ec: &CrosEc, addr: u16) -> EcResult<u16> {
        let data = self.read_raw(ec, addr, 2)?;
        Ok(u16::from_le_bytes([data[0], data[1]]))
    }

    fn read_string(&self, ec: &CrosEc, addr: u16) -> EcResult<String> {
        // SMBus strings are length-prefixed
        let str_bytes = self.read_block(ec, addr, 0x1F)?;
        Ok(String::from_utf8_lossy(&str_bytes).to_string())
    }

    /// Read an SMBus block, returning whatever length the device provides (up to `max_len`).
    /// The first byte on the wire is the length, which must not exceed the bytes we read.
    fn read_block(&self, ec: &CrosEc, addr: u16, max_len: u16) -> EcResult<Vec<u8>> {
        let data = self.read_raw(ec, addr, max_len + 1)?;
        let actual_len = data[0] as usize;
        if actual_len > max_len as usize {
            return Err(EcError::DeviceError(format!(
                "Block length {} exceeds maximum {} from register 0x{:02X}",
                actual_len, max_len, addr
            )));
        }
        Ok(data[1..=actual_len].to_vec())
    }

    fn smbus_write_block(&self, ec: &CrosEc, reg: u8, data: &[u8]) -> EcResult<()> {
        i2c_write_block(ec, self.i2c_port, self.i2c_addr >> 1, reg, data)?.is_successful()
    }

    /// Read a ManufacturerAccess block command by writing the sub-command
    /// to register 0x00 and reading the response from 0x44.
    /// The response starts with the sub-command it belongs to.
    ///
    /// The EC reads OperationStatus (0x0054) the same way on every charge loop
    /// iteration (battery_get_disconnect_state() for batteries with
    /// FUEL_GAUGE_FLAG_MFGACC), so the response can belong to the EC's command
    /// if it was sent in between ours. In that case try again.
    fn mac_read(&self, ec: &CrosEc, subcmd: u16, max_len: u16) -> EcResult<Vec<u8>> {
        self.mac_request(ec, subcmd, max_len, false)
    }

    /// Send `subcmd` and read the response from ManufacturerBlockAccess (0x44).
    /// With `block_write` the command is sent as an SMBus block write to 0x44,
    /// otherwise as a word write to ManufacturerAccess (0x00).
    fn mac_request(
        &self,
        ec: &CrosEc,
        subcmd: u16,
        max_len: u16,
        block_write: bool,
    ) -> EcResult<Vec<u8>> {
        const ATTEMPTS: usize = 3;
        // Sub-command plus up to 32 bytes of data. Always read the maximum,
        // because a response to another command can be longer than ours.
        const MAC_MAX_LEN: u16 = 34;
        let mut data = Vec::new();
        for _ in 0..ATTEMPTS {
            if block_write {
                // Byte count, then the command. Must not send more than the
                // command, any further bytes would be written to data flash.
                let [lo, hi] = subcmd.to_le_bytes();
                self.smbus_write_block(ec, 0x44, &[2, lo, hi])?;
            } else {
                self.smbus_write_block(ec, 0x00, &subcmd.to_le_bytes())?;
            }
            data = self.read_block(ec, 0x44, MAC_MAX_LEN)?;
            if data.get(..2) != Some(&subcmd.to_le_bytes()[..]) {
                continue;
            }
            if data.len() > max_len as usize {
                return Err(EcError::DeviceError(format!(
                    "MAC 0x{:04X} response length {} exceeds maximum {}",
                    subcmd,
                    data.len(),
                    max_len
                )));
            }
            return Ok(data);
        }
        Err(EcError::DeviceError(format!(
            "MAC 0x{:04X} response is for a different command: {:02X?}",
            subcmd, data
        )))
    }

    /// Read `len` bytes of data flash starting at `addr` (0x4000-0x5FFF).
    /// Only works while unsealed (or in DF Read Only mode, which our packs don't use).
    /// The response starts with the address, followed by 32 bytes of data flash.
    fn df_read(&self, ec: &CrosEc, addr: u16, len: u16) -> EcResult<Vec<u8>> {
        let data = self.mac_request(ec, addr, 34, true)?;
        let data = &data[2..];
        if data.len() < len as usize {
            return Err(EcError::DeviceError(format!(
                "Expected {} bytes but got {} from data flash 0x{:04X}",
                len,
                data.len(),
                addr
            )));
        }
        Ok(data[..len as usize].to_vec())
    }

    /// Read a ManufacturerAccess block command, returning up to `max_len`
    /// bytes of data without the sub-command prefix.
    fn mac_block(&self, ec: &CrosEc, subcmd: u16, max_len: u16) -> EcResult<Vec<u8>> {
        let mut data = self.mac_read(ec, subcmd, max_len + 2)?;
        data.drain(..2);
        Ok(data)
    }

    /// Read a ManufacturerAccess block command with exactly `len` bytes of data
    fn mac_bytes(&self, ec: &CrosEc, subcmd: u16, len: u16) -> EcResult<Vec<u8>> {
        let data = self.mac_block(ec, subcmd, len)?;
        if data.len() != len as usize {
            return Err(EcError::DeviceError(format!(
                "Expected {} bytes but got {} from MAC 0x{:04X}",
                len,
                data.len(),
                subcmd
            )));
        }
        Ok(data)
    }

    /// Read a 32-bit value from a ManufacturerAccess block command
    fn mac_u32(&self, ec: &CrosEc, subcmd: u16) -> EcResult<u32> {
        let data = self.mac_bytes(ec, subcmd, 4)?;
        Ok(u32::from_le_bytes([data[0], data[1], data[2], data[3]]))
    }

    /// Authenticate the battery using SHA-1 HMAC challenge-response
    pub fn authenticate_battery(&self, ec: &CrosEc, auth_key: &[u8; 16]) -> EcResult<bool> {
        // 1. Generate a random 20-byte challenge
        let challenge: [u8; 20] = random();

        println!("Step 1: Sending Challenge...");

        // SMBus Block Write format: [Byte_Count, Data...]
        // The register address is handled by smbus_write_block
        let mut write_buf = Vec::new();
        write_buf.push(20); // Byte Count (0x14)
        write_buf.extend_from_slice(&challenge);

        self.smbus_write_block(ec, SmartBatReg::Authenticate as u8, &write_buf)?;

        // 2. Wait for the gauge to calculate (Datasheet says 250ms)
        println!("Step 2: Waiting 250ms...");
        thread::sleep(Duration::from_millis(250));

        // 3. Calculate expected result locally while waiting
        let expected_response = calculate_ti_hmac(auth_key, &challenge);

        // 4. Read Response from Authenticate register
        // SMBus Block Read format: [Length] + [Data...]
        println!("Step 3: Reading Response...");

        // Read 21 bytes (1 byte length + 20 bytes signature) from Authenticate register
        let raw_response = self.read_raw(ec, SmartBatReg::Authenticate as u16, 21)?;

        // 5. Parse and Compare
        // First byte is the length, should be 20
        let response_len = raw_response[0] as usize;
        if response_len != 20 {
            return Err(EcError::DeviceError(format!(
                "Expected 20-byte response, got {} bytes (first byte: 0x{:02X})",
                response_len, raw_response[0]
            )));
        }

        let device_response = &raw_response[1..21];

        println!("Expected: {:02X?}", expected_response);
        println!("Received: {:02X?}", device_response);

        if device_response == expected_response {
            println!("SUCCESS: Battery is genuine.");
            Ok(true)
        } else {
            println!("FAILURE: Signature mismatch.");
            Ok(false)
        }
    }

    /// Interactive authentication - prompts for unseal key and authentication key
    pub fn interactive_authenticate(&self, ec: &CrosEc) -> EcResult<()> {
        // Collect both keys before changing the gauge's seal state.
        println!("Some batteries require unsealing before authentication.");
        print!("Unseal key in hex (e.g. 04143672), or enter to skip: ");
        io::stdout()
            .flush()
            .map_err(|e| EcError::DeviceError(format!("Failed to flush stdout: {}", e)))?;

        let unseal_input = read_password()
            .map_err(|e| EcError::DeviceError(format!("Failed to read key: {}", e)))?;
        let unseal_input = unseal_input.trim();
        let unseal_key = if unseal_input.is_empty() {
            None
        } else {
            Some(
                u32::from_str_radix(unseal_input, 16)
                    .map_err(|e| EcError::DeviceError(format!("Invalid unseal key: {}", e)))?,
            )
        };

        // Now prompt for authentication key
        print!("Auth key in hex (32 chars, e.g. 00112233...EEFF): ");
        io::stdout()
            .flush()
            .map_err(|e| EcError::DeviceError(format!("Failed to flush stdout: {}", e)))?;

        let input_text = read_password()
            .map_err(|e| EcError::DeviceError(format!("Failed to read key: {}", e)))?;
        let input_text = input_text.trim();
        if input_text.is_empty() {
            println!("No key provided, aborting.");
            return Ok(());
        }

        if input_text.len() != 32 {
            return Err(EcError::DeviceError(format!(
                "Key must be 32 hex characters (16 bytes), got {} characters",
                input_text.len()
            )));
        }
        if !input_text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(EcError::DeviceError(
                "Authentication key contains a non-hex character".to_string(),
            ));
        }

        let mut auth_key = [0u8; 16];
        for i in 0..16 {
            auth_key[i] = u8::from_str_radix(&input_text[i * 2..i * 2 + 2], 16).map_err(|e| {
                EcError::DeviceError(format!("Invalid hex at position {}: {}", i * 2, e))
            })?;
        }

        let result = if let Some(key) = unseal_key {
            println!("Unsealing battery...");
            self.unseal(ec, (key >> 16) as u16, key as u16)?;
            thread::sleep(Duration::from_millis(100));
            let result = self.authenticate_battery(ec, &auth_key);
            println!("Re-sealing battery...");
            finish_unsealed(result, self.seal(ec))?
        } else {
            self.authenticate_battery(ec, &auth_key)?
        };

        match result {
            true => println!("Authentication successful - battery is genuine."),
            false => println!("Authentication failed - battery signature mismatch."),
        }

        Ok(())
    }

    /// Print battery information interactively (prompts for unseal key)
    pub fn dump_data(&self, ec: &CrosEc) -> EcResult<()> {
        // Prompt for unseal key to access ManufacturerAccess data
        print!("Enter unseal key in hex (e.g. 04143672), or press enter to skip: ");
        io::stdout()
            .flush()
            .map_err(|e| EcError::DeviceError(format!("Failed to flush stdout: {}", e)))?;
        let input_text = read_password()
            .map_err(|e| EcError::DeviceError(format!("Failed to read key: {}", e)))?;
        let input_text = input_text.trim();

        let unseal_key = if input_text.is_empty() {
            None
        } else {
            Some(
                u32::from_str_radix(input_text, 16)
                    .map_err(|e| EcError::DeviceError(format!("Invalid key: {}", e)))?,
            )
        };

        let data = self.collect_data(ec, unseal_key)?;
        display_battery_data(&data);

        Ok(())
    }

    /// Collect raw battery data into a struct (for dumping or analysis)
    #[allow(clippy::field_reassign_with_default)]
    pub fn collect_data(&self, ec: &CrosEc, unseal_key: Option<u32>) -> EcResult<BatteryData> {
        let mut data = BatteryData::default();

        // Basic registers (no unseal required)
        data.mode = self.read_i16(ec, SmartBatReg::Mode as u16)?;
        data.serial_num = self.read_i16(ec, SmartBatReg::SerialNum as u16)?;
        data.manufacture_date = self.read_i16(ec, SmartBatReg::ManufactureDate as u16)?;
        data.temperature = self.read_i16(ec, SmartBatReg::Temp as u16)?;
        data.voltage = self.read_i16(ec, SmartBatReg::Voltage as u16)?;
        // Per datasheet: 0x3C=Cell4, 0x3D=Cell3, 0x3E=Cell2, 0x3F=Cell1
        data.cell_voltage1 = self.read_i16(ec, SmartBatReg::CellVoltage1 as u16)?;
        data.cell_voltage2 = self.read_i16(ec, SmartBatReg::CellVoltage2 as u16)?;
        data.cell_voltage3 = self.read_i16(ec, SmartBatReg::CellVoltage3 as u16)?;
        data.cell_voltage4 = self.read_i16(ec, SmartBatReg::CellVoltage4 as u16)?;

        // Read firmware version (MAC 0x0002, available in SEALED mode)
        data.firmware_version = self.mac_read(ec, 0x0002, 14).unwrap_or_default();
        data.cycle_count = self.read_i16(ec, SmartBatReg::CycleCount as u16)?;
        data.device_name = self.read_string(ec, SmartBatReg::DeviceName as u16)?;
        data.manufacturer_name = self.read_string(ec, SmartBatReg::ManufacturerName as u16)?;
        data.current = self.read_i16(ec, SmartBatReg::Current as u16)?;
        data.avg_current = self.read_i16(ec, SmartBatReg::AverageCurrent as u16)?;
        data.rel_state_of_charge = self.read_i16(ec, SmartBatReg::RelativeStateOfCharge as u16)?;
        data.abs_state_of_charge = self.read_i16(ec, SmartBatReg::AbsoluteStateOfCharge as u16)?;
        data.remaining_capacity = self.read_i16(ec, SmartBatReg::RemainingCapacity as u16)?;
        data.full_charge_capacity = self.read_i16(ec, SmartBatReg::FullChargeCapacity as u16)?;
        data.charging_current = self.read_i16(ec, SmartBatReg::ChargingCurrent as u16)?;
        data.charging_voltage = self.read_i16(ec, SmartBatReg::ChargingVoltage as u16)?;
        data.battery_status = self.read_i16(ec, SmartBatReg::BatteryStatus as u16)?;
        data.design_capacity = self.read_i16(ec, SmartBatReg::DesignCapacity as u16)?;
        data.design_voltage = self.read_i16(ec, SmartBatReg::DesignVoltage as u16)?;
        data.device_chemistry = self.read_string(ec, SmartBatReg::DeviceChemistry as u16)?;

        let read_opt = |reg: OptionalReg| self.read_i16(ec, reg as u16).ok();
        data.remaining_capacity_alarm = read_opt(OptionalReg::RemainingCapacityAlarm);
        data.remaining_time_alarm = read_opt(OptionalReg::RemainingTimeAlarm);
        data.max_error = read_opt(OptionalReg::MaxError);
        data.run_time_to_empty = read_opt(OptionalReg::RunTimeToEmpty);
        data.avg_time_to_empty = read_opt(OptionalReg::AverageTimeToEmpty);
        data.avg_time_to_full = read_opt(OptionalReg::AverageTimeToFull);
        data.specification_info = read_opt(OptionalReg::SpecificationInfo);
        data.btp_discharge_set = read_opt(OptionalReg::BtpDischargeSet);
        data.btp_charge_set = read_opt(OptionalReg::BtpChargeSet);
        data.soh_percent = read_opt(OptionalReg::StateOfHealth);
        data.max_turbo_power = read_opt(OptionalReg::MaxTurboPwr);
        data.sus_turbo_power = read_opt(OptionalReg::SusTurboPwr);
        data.turbo_pack_r = read_opt(OptionalReg::TurboPackR);
        data.turbo_sys_r = read_opt(OptionalReg::TurboSysR);
        data.turbo_edv = read_opt(OptionalReg::TurboEdv);
        data.max_turbo_current = read_opt(OptionalReg::MaxTurboCurr);
        data.sus_turbo_current = read_opt(OptionalReg::SusTurboCurr);
        data.manufacturer_info = self
            .read_string(ec, OptionalReg::ManufacturerInfo as u16)
            .unwrap_or_default();

        if let Some(key) = unseal_key {
            self.unseal(ec, (key >> 16) as u16, key as u16)?;

            // Always re-seal, even if one of the reads fails
            let result = self.read_mac_status(ec, &mut data);
            if result.is_ok() {
                if let Err(err) = self.read_temp_ranges(ec, &mut data) {
                    error!("Failed to read temperature ranges: {:?}", err);
                }
            }
            finish_unsealed(result, self.seal(ec))?;
        } else if let Err(err) = self.read_mac_status(ec, &mut data) {
            // Accessible in SEALED mode on our packs, but don't fail if one doesn't allow it
            debug!("Failed to read MAC status while sealed: {:?}", err);
        }

        Ok(data)
    }

    /// Read the charge temperature ranges from data flash. Needs unsealing.
    /// The data flash layout differs between gauge revisions (R2, R3 and R4
    /// all use different addresses), so only read it on R3 firmware (03.xx),
    /// which our packs use. Reading another revision's address returns
    /// unrelated data, e.g. the Elevated Degrade settings at R4's 0x4F03.
    fn read_temp_ranges(&self, ec: &CrosEc, data: &mut BatteryData) -> EcResult<()> {
        // MAC 0x0002 response: [subcmd(2), device(2), fw major, fw minor, ...]
        let fw_major = data.firmware_version.get(4);
        if fw_major != Some(&0x03) {
            debug!("Temperature ranges not supported on FW {:02X?}", fw_major);
            return Ok(());
        }
        // T1, T2, T5, T6, T3, T4, Hysteresis
        data.temp_ranges = self.df_read(ec, 0x4DC2, 14)?;
        Ok(())
    }

    /// Read status and lifetime data through ManufacturerBlockAccess
    fn read_mac_status(&self, ec: &CrosEc, data: &mut BatteryData) -> EcResult<()> {
        data.state_of_health = self.mac_bytes(ec, ManufReg::Soh as u16, 4)?;
        data.operation_status = self.mac_u32(ec, ManufReg::OperationStatus as u16)?;
        data.safety_alert = self.mac_u32(ec, ManufReg::SafetyAlert as u16)?;
        data.safety_status = self.mac_u32(ec, ManufReg::SafetyStatus as u16)?;
        data.pf_alert = self.mac_u32(ec, ManufReg::PFAlert as u16)?;
        data.pf_status = self.mac_u32(ec, ManufReg::PFStatus as u16)?;
        data.lifetime1 = self.mac_bytes(ec, ManufReg::LifeTimeDataBlock1 as u16, 32)?;
        data.lifetime2 = self.mac_block(ec, ManufReg::LifeTimeDataBlock2 as u16, 20)?;
        data.lifetime3 = self.mac_block(ec, ManufReg::LifeTimeDataBlock3 as u16, 16)?;
        data.lifetime4 = self.mac_block(ec, ManufReg::LifeTimeDataBlock4 as u16, 32)?;
        data.lifetime5 = self.mac_block(ec, ManufReg::LifeTimeDataBlock5 as u16, 32)?;
        // 2 bytes on R2, 3 bytes on R3
        data.charging_status = self.mac_block(ec, ManufReg::ChargingStatus as u16, 3)?;
        data.gauging_status = self.mac_block(ec, ManufReg::GaugingStatus as u16, 3)?;
        data.da_status1 = self.mac_bytes(ec, ManufReg::DAStatus1 as u16, 32)?;
        // 14 bytes on R2, 16 on R3 per TRM, 24 on R4 and R3 FW 03.09
        data.da_status2 = self.mac_block(ec, ManufReg::DAStatus2 as u16, 32)?;
        // 8 bytes on R2, 19 on R3
        data.cb_status = self.mac_block(ec, ManufReg::CBStatus as u16, 32)?;

        // Not on every firmware revision, so don't fail without them
        data.gauge_status1 = self
            .mac_block(ec, ManufReg::GaugeStatus1 as u16, 32)
            .unwrap_or_default();
        data.gauge_status2 = self
            .mac_block(ec, ManufReg::GaugeStatus2 as u16, 32)
            .unwrap_or_default();
        // 24 bytes on R3, 32 on R4
        data.gauge_status3 = self
            .mac_block(ec, ManufReg::GaugeStatus3 as u16, 32)
            .unwrap_or_default();
        for (i, block) in data.lifetime_temp_soc.iter_mut().enumerate() {
            let subcmd = ManufReg::LifeTimeDataBlock6 as u16 + i as u16;
            *block = self.mac_block(ec, subcmd, 32).unwrap_or_default();
        }
        Ok(())
    }

    /// Dump battery data to a file
    pub fn dump_to_file(&self, ec: &CrosEc, path: &Path) -> EcResult<()> {
        // Prompt for unseal key
        print!("Enter unseal key in hex (e.g. 04143672), or press enter to skip: ");
        io::stdout()
            .flush()
            .map_err(|e| EcError::DeviceError(format!("Failed to flush stdout: {}", e)))?;
        let input_text = read_password()
            .map_err(|e| EcError::DeviceError(format!("Failed to read key: {}", e)))?;
        let input_text = input_text.trim();

        let unseal_key = if input_text.is_empty() {
            None
        } else {
            Some(
                u32::from_str_radix(input_text, 16)
                    .map_err(|e| EcError::DeviceError(format!("Invalid key: {}", e)))?,
            )
        };

        let data = self.collect_data(ec, unseal_key)?;
        data.write_to_file(path)
            .map_err(|e| EcError::DeviceError(format!("Failed to write file: {}", e)))?;

        println!("Battery data saved to {}", path.display());
        Ok(())
    }
}

/// Decode cell balancing times from LifeTime Data Block 2, in hours.
/// R2 returns 8 bytes (4×u8 counters, 4×u8 CB times in 2 hour units).
/// R3 returns 20 bytes (4×u8 counters, 4×u32 CB times in seconds).
fn lifetime2_cb_hours(lt2: &[u8]) -> Option<[f64; 4]> {
    match lt2.len() {
        8 => Some([lt2[4], lt2[5], lt2[6], lt2[7]].map(|t| t as f64 * 2.0)),
        20 => {
            let secs = |i: usize| u32::from_le_bytes([lt2[i], lt2[i + 1], lt2[i + 2], lt2[i + 3]]);
            Some([
                secs(4) as f64 / 3600.0,
                secs(8) as f64 / 3600.0,
                secs(12) as f64 / 3600.0,
                secs(16) as f64 / 3600.0,
            ])
        }
        _ => None,
    }
}

fn le_u16_at(bytes: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([bytes[i], bytes[i + 1]])
}

/// QMax (chemical capacity) of each cell in mAh, from GaugeStatus3
fn gauge_qmax(data: &BatteryData) -> Option<[u16; 4]> {
    let gs3 = &data.gauge_status3;
    (gs3.len() >= 8).then(|| [0, 1, 2, 3].map(|cell| le_u16_at(gs3, cell * 2)))
}

/// Last temperature compensated resistance of each cell in mOhm, from GaugeStatus1.
/// The gauge reports it in 2^-10 Ohm units.
fn gauge_cell_resistance(data: &BatteryData) -> Option<[f32; 4]> {
    let gs1 = &data.gauge_status1;
    (gs1.len() >= 32)
        .then(|| [0, 1, 2, 3].map(|cell| le_u16_at(gs1, 24 + cell * 2) as f32 * 1000.0 / 1024.0))
}

/// Learned status of the resistance table (LStatus) from GaugeStatus2
fn gauge_lstatus(data: &BatteryData) -> Option<u8> {
    (data.gauge_status2.len() >= 2).then(|| data.gauge_status2[1])
}

fn decode_lstatus(lstatus: u8) -> Vec<&'static str> {
    let mut flags = Vec::new();
    // CF1, CF0: QMax learning status
    match lstatus & 0x03 {
        0 => {}
        1 => flags.push("QMax updated in learning cycle"),
        _ => flags.push("QMax and Ra updated in learning cycle"),
    }
    flags.push(if lstatus & (1 << 2) != 0 {
        "Impedance Track enabled"
    } else {
        "Impedance Track disabled"
    });
    flags.push(if lstatus & (1 << 3) != 0 {
        "QMax updated in field"
    } else {
        "QMax not updated in field"
    });
    flags
}

/// Charge temperature ranges of LifeTime Data Blocks 6-12 and ChargingStatus.
/// The temperature thresholds are configured per pack in data flash, which we
/// can only read while unsealed. See KNOWN_TEMP_RANGES for sealed packs.
const TEMP_RANGES: [&str; 7] = ["UT", "LT", "STL", "RT", "STH", "HT", "OT"];

/// Charge temperature range thresholds of packs we've read them from while
/// unsealed, to show them while sealed. In data flash format (0.1K):
/// T1, T2, T5, T6, T3, T4, Hysteresis.
/// The EC's battery config only has the outer limits (T1, T4) as
/// charging_min_c and charging_max_c, so the others must come from the pack.
const KNOWN_TEMP_RANGES: &[(&str, &str, [i16; 7])] = &[
    // 85Wh, FW 03.09: 0, 20, 45, 45, 52, 55C, 1C
    (
        "NVT",
        "FRANDBAT01",
        [2732, 2932, 3182, 3182, 3252, 3282, 10],
    ),
    // 61Wh, FW 03.09: 0, 20, 45, 45, 45, 55C, 1C
    (
        "NVT",
        "FRANGWAT01",
        [2732, 2932, 3182, 3182, 3182, 3282, 10],
    ),
    // 55Wh, FW 03.09: 0, 20, 45, 45, 45, 55C, 1C
    (
        "NVT",
        "Framework Laptop",
        [2732, 2932, 3182, 3182, 3182, 3282, 10],
    ),
    // 74Wh, FW 03.09: 0, 10, 25, 35, 45, 60C, 0C
    ("ATC", "FRANEDA", [2732, 2832, 2982, 3082, 3182, 3332, 0]),
    // 50Wh, FW 03.09: 0, 10, 10, 45, 60, 60C, 0C
    ("ATC", "FRANDZG", [2732, 2832, 2832, 3182, 3332, 3332, 0]),
];

/// Temperature above which time spent counts as aging the battery faster
const HOT_TEMP_C: f32 = 45.0;

struct TempRanges {
    /// Thresholds in C, in ascending order (T1, T2, T5, T6, T3, T4),
    /// which separate the TEMP_RANGES
    thresholds: [f32; 6],
    hysteresis: f32,
    /// Read from the battery, rather than known for this pack
    from_battery: bool,
}

/// Charge temperature range thresholds, read from data flash (R3 layout)
/// while unsealed, or known for this pack.
fn temp_range_thresholds(data: &BatteryData) -> Option<TempRanges> {
    let (values, from_battery): ([i16; 7], bool) = if data.temp_ranges.len() == 14 {
        let tr = &data.temp_ranges;
        (
            core::array::from_fn(|i| i16::from_le_bytes([tr[i * 2], tr[i * 2 + 1]])),
            true,
        )
    } else {
        let (_, _, values) = KNOWN_TEMP_RANGES.iter().find(|(manuf, device, _)| {
            *manuf == data.manufacturer_name && *device == data.device_name
        })?;
        (*values, false)
    };
    // I2 values in 0.1K, hysteresis in 0.1K
    // TI's defaults use 2732 for 0C, e.g. T2 = 2852 is 12C
    Some(TempRanges {
        thresholds: core::array::from_fn(|i| values[i] as f32 / 10.0 - 273.2),
        hysteresis: values[6] as f32 / 10.0,
        from_battery,
    })
}
/// RSOC ranges in each of LifeTime Data Blocks 6-12, the first one is configurable
const SOC_RANGES: [&str; 8] = [
    ">=95%", ">=90%", ">=80%", ">=60%", ">=40%", ">=20%", ">=10%", ">=0%",
];

/// Time spent in each temperature and RSOC range, in hours.
/// Each of the LifeTime Data Blocks 6-12 holds 8×u32 seconds.
fn lifetime_temp_soc_hours(data: &BatteryData) -> Option<[[f64; 8]; 7]> {
    if data.lifetime_temp_soc.iter().any(|block| block.len() < 32) {
        return None;
    }
    Some(core::array::from_fn(|temp| {
        let block = &data.lifetime_temp_soc[temp];
        core::array::from_fn(|soc| {
            let i = soc * 4;
            u32::from_le_bytes([block[i], block[i + 1], block[i + 2], block[i + 3]]) as f64 / 3600.0
        })
    }))
}

/// Determine if the battery is bq40z50-R3 based on available data.
/// R3 returns 4-byte LifeTime3 (1×u32), R2 returns 16-byte (8×u16).
/// Defaults to R3 when no lifetime data is available.
fn is_r3(data: &BatteryData) -> bool {
    // TODO: Use firmware_version device number once R2/R3 values are confirmed
    data.lifetime3.len() != 16
}

/// Display decoded battery data from a BatteryData struct
pub fn display_battery_data(data: &BatteryData) {
    // Identity
    println!("Device Name:   {}", data.device_name);
    println!("Manuf Name:    {}", data.manufacturer_name);
    println!("Serial Num:    {:04X}", data.serial_num);
    let day = data.manufacture_date & 0x1F;
    let month = (data.manufacture_date >> 5) & 0x0F;
    let year = (data.manufacture_date >> 9) + 1980;
    println!("Manuf Date:    {:04}-{:02}-{:02}", year, month, day);
    if !data.device_chemistry.is_empty() {
        println!("Chemistry:     {}", data.device_chemistry);
    }
    if !data.manufacturer_info.is_empty() {
        println!("Manuf Info:    {}", data.manufacturer_info);
    }
    if let Some(spec) = data.specification_info {
        // Version in bits 4-7, revision in bits 0-3
        let version = match (spec >> 4) & 0x0F {
            1 => "1.0",
            2 => "1.1",
            3 => "1.1 with PEC",
            _ => "Unknown",
        };
        println!("SBS Version:   {} (Rev {})", version, spec & 0x0F);
    }
    if data.firmware_version.len() >= 6 {
        // MAC 0x0002 response: [subcmd_echo(2), device_num(2), fw_ver(2), build(2), ...]
        // Unlike other MAC responses, these fields are big endian (DDddVVvvBBbb in the TRM).
        // For example 45 00 03 09 00 49 is device 0x4500, FW 03.09, build 0x0049
        let fw = &data.firmware_version;
        let device_num = u16::from_be_bytes([fw[2], fw[3]]);
        // Version is hex coded, e.g. 0x0110 is 1.10
        let fw_major = fw[4];
        let fw_minor = fw[5];
        let build = if fw.len() >= 8 {
            format!(" Build=0x{:04X}", u16::from_be_bytes([fw[6], fw[7]]))
        } else {
            String::new()
        };
        println!(
            "FW Version:    Device=0x{:04X} FW={:02X}.{:02X}{}",
            device_num, fw_major, fw_minor, build
        );
    } else if !data.firmware_version.is_empty() {
        println!("FW Version:    {}", hex_encode(&data.firmware_version));
    }
    println!("Mode:          0x{:04X}", data.mode);

    // Dynamic state
    let temp_c = (data.temperature as f32 / 10.0) - 273.15;
    println!("Temperature:   {:.1}C", temp_c);

    println!(
        "Voltage:       {}.{:03}V",
        data.voltage / 1000,
        data.voltage % 1000
    );
    println!(
        "  Cell 1:      {}.{:03}V",
        data.cell_voltage1 / 1000,
        data.cell_voltage1 % 1000
    );
    println!(
        "  Cell 2:      {}.{:03}V",
        data.cell_voltage2 / 1000,
        data.cell_voltage2 % 1000
    );
    println!(
        "  Cell 3:      {}.{:03}V",
        data.cell_voltage3 / 1000,
        data.cell_voltage3 % 1000
    );
    println!(
        "  Cell 4:      {}.{:03}V",
        data.cell_voltage4 / 1000,
        data.cell_voltage4 % 1000
    );

    // Current
    let current_ma = data.current as i16;
    let avg_current_ma = data.avg_current as i16;
    println!(
        "Current:       {:.3}A (avg {:.3}A)",
        current_ma as f32 / 1000.0,
        avg_current_ma as f32 / 1000.0
    );

    // 65535 means not charging/discharging
    let minutes = |time: Option<u16>| time.filter(|&t| t != 0xFFFF);
    if let Some(time) = minutes(data.run_time_to_empty) {
        let avg = minutes(data.avg_time_to_empty)
            .map(|avg| format!(" (avg {}min)", avg))
            .unwrap_or_default();
        println!("Time to Empty: {}min{}", time, avg);
    }
    if let Some(time) = minutes(data.avg_time_to_full) {
        println!("Time to Full:  {}min", time);
    }

    // Charge state - check CAPACITY_MODE (bit 15 of mode)
    let capacity_10mwh = data.mode & 0x8000 != 0;
    let fmt_capacity = |cap: u16| {
        if capacity_10mwh {
            format!("{:.2}Wh", cap as f32 / 100.0)
        } else {
            format!("{}mAh", cap)
        }
    };
    if capacity_10mwh {
        println!(
            "Charge:        {}% ({:.2} / {:.2} Wh)",
            data.rel_state_of_charge,
            data.remaining_capacity as f32 / 100.0,
            data.full_charge_capacity as f32 / 100.0
        );
        println!(
            "Design:        {:.2}Wh @ {}.{:03}V",
            data.design_capacity as f32 / 100.0,
            data.design_voltage / 1000,
            data.design_voltage % 1000
        );
    } else {
        println!(
            "Charge:        {}% ({} / {} mAh)",
            data.rel_state_of_charge, data.remaining_capacity, data.full_charge_capacity
        );
        println!(
            "Design:        {}mAh @ {}.{:03}V",
            data.design_capacity,
            data.design_voltage / 1000,
            data.design_voltage % 1000
        );
    }
    if let Some(soh) = data.soh_percent {
        println!("Health:        {}% of design capacity", soh);
    }
    if let Some(max_error) = data.max_error {
        println!("Max Error:     {}%", max_error);
    }
    if let (Some(cap), Some(time)) = (data.remaining_capacity_alarm, data.remaining_time_alarm) {
        println!("Alarms:        Below {} or {}min", fmt_capacity(cap), time);
    }
    if let (Some(dsg), Some(chg)) = (data.btp_discharge_set, data.btp_charge_set) {
        println!(
            "Trip Points:   Discharge {}, Charge {}",
            fmt_capacity(dsg),
            fmt_capacity(chg)
        );
    }

    // Charging info (only if actually charging — DSG bit clear)
    let is_discharging = data.battery_status & (1 << 6) != 0;
    if data.charging_current > 0 && !is_discharging {
        println!(
            "Charging:      {:.3}A @ {}.{:03}V",
            data.charging_current as f32 / 1000.0,
            data.charging_voltage / 1000,
            data.charging_voltage % 1000
        );
    }

    // Battery status
    let status_flags = decode_battery_status(data.battery_status);
    if status_flags.is_empty() {
        println!("Bat Status:    0x{:04X}", data.battery_status);
    } else {
        println!(
            "Bat Status:    0x{:04X} [{}]",
            data.battery_status,
            status_flags.join(", ")
        );
    }

    println!("Cycle Count:   {}", data.cycle_count);

    // Turbo (peak power) capability. The gauge reports discharge as negative.
    if let (Some(max_pwr), Some(sus_pwr)) = (data.max_turbo_power, data.sus_turbo_power) {
        println!("Turbo:");
        println!(
            "  Max Power (10ms):       {:.2}W",
            (max_pwr as i16).unsigned_abs() as f32 / 100.0
        );
        println!(
            "  Sustained Power (10s):  {:.2}W",
            (sus_pwr as i16).unsigned_abs() as f32 / 100.0
        );
        if let Some(cur) = data.max_turbo_current {
            println!(
                "  Max Current:            {:.3}A",
                (cur as i16).unsigned_abs() as f32 / 1000.0
            );
        }
        if let Some(cur) = data.sus_turbo_current {
            println!(
                "  Sustained Current:      {:.3}A",
                (cur as i16).unsigned_abs() as f32 / 1000.0
            );
        }
        if let Some(r) = data.turbo_pack_r {
            println!("  Pack Resistance:        {}mOhm", r);
        }
        if let Some(r) = data.turbo_sys_r {
            println!("  System Resistance:      {}mOhm", r);
        }
        if let Some(edv) = data.turbo_edv {
            println!(
                "  Min System Voltage:     {}.{:03}V",
                edv / 1000,
                edv % 1000
            );
        }
    }

    // ManufacturerAccess status and lifetime data
    if !data.state_of_health.is_empty() {
        let soh = &data.state_of_health;
        println!(
            "StateOfHealth: {}mAh, {}.{:02}Wh",
            u16::from_le_bytes([soh[0], soh[1]]),
            u16::from_le_bytes([soh[2], soh[3]]) / 100,
            u16::from_le_bytes([soh[2], soh[3]]) % 100,
        );
        let r3 = is_r3(data);
        print_operation_status(data.operation_status, r3);
        print_status_flags(
            "Safety Alert",
            data.safety_alert,
            decode_safety_alert(data.safety_alert),
        );
        print_status_flags(
            "Safety Status",
            data.safety_status,
            decode_safety_status(data.safety_status),
        );
        print_status_flags(
            "PF Alert",
            data.pf_alert,
            decode_pf_status(data.pf_alert, r3),
        );
        print_status_flags(
            "PF Status",
            data.pf_status,
            decode_pf_status(data.pf_status, r3),
        );

        if !data.charging_status.is_empty() {
            let value = le_u32(&data.charging_status);
            println!("Charging Status: 0x{:06X}", value);
            for flag in decode_charging_status(value, r3) {
                println!("  - {}", flag);
            }
        }
        if let Some(ranges) = temp_range_thresholds(data) {
            let TempRanges {
                thresholds,
                hysteresis,
                from_battery,
            } = ranges;
            if from_battery {
                println!("Charge Temperature Ranges:");
            } else {
                println!("Charge Temperature Ranges (known for this pack, not read):");
            }
            println!("  {:<4}< {:.1}C", TEMP_RANGES[0], thresholds[0]);
            for (i, name) in TEMP_RANGES[1..6].iter().enumerate() {
                // A range is unused if both thresholds are the same
                if thresholds[i] >= thresholds[i + 1] {
                    println!("  {:<4}(not used)", name);
                } else {
                    println!(
                        "  {:<4}{:.1}C - {:.1}C",
                        name,
                        thresholds[i],
                        thresholds[i + 1]
                    );
                }
            }
            println!("  {:<4}> {:.1}C", TEMP_RANGES[6], thresholds[5]);
            println!("  Hysteresis: {:.1}C", hysteresis);
        }
        if !data.gauging_status.is_empty() {
            let value = le_u32(&data.gauging_status);
            println!("Gauging Status: 0x{:06X}", value);
            for flag in decode_gauging_status(value) {
                println!("  - {}", flag);
            }
        }

        if data.da_status1.len() >= 32 {
            let da = &data.da_status1;
            let word = |i: usize| u16::from_le_bytes([da[i * 2], da[i * 2 + 1]]);
            println!("Cell Measurements:");
            for cell in 0..4 {
                // Current in mA and power in cW, both signed
                println!(
                    "  Cell {}: {}.{:03}V {:>7.3}A {:>7.2}W",
                    cell + 1,
                    word(cell) / 1000,
                    word(cell) % 1000,
                    word(6 + cell) as i16 as f32 / 1000.0,
                    word(10 + cell) as i16 as f32 / 100.0
                );
            }
            println!("  BAT Pin:  {}.{:03}V", word(4) / 1000, word(4) % 1000);
            println!("  PACK Pin: {}.{:03}V", word(5) / 1000, word(5) % 1000);
            println!(
                "  Power:    {:.2}W (avg {:.2}W)",
                word(14) as i16 as f32 / 100.0,
                word(15) as i16 as f32 / 100.0
            );
        }

        if data.da_status2.len() >= 14 {
            let da = &data.da_status2;
            // R3 and R4 add Gauging temperature
            let names = [
                "Internal", "TS1", "TS2", "TS3", "TS4", "Cell", "FET", "Gauging",
            ];
            println!("Temperatures:");
            for (i, name) in names.iter().enumerate().take(da.len() / 2) {
                let temp_c = u16::from_le_bytes([da[i * 2], da[i * 2 + 1]]) as f32 / 10.0 - 273.15;
                // Unused thermistor inputs read out of range
                if (-40.0..=125.0).contains(&temp_c) {
                    println!("  {:<10}{:.1}C", format!("{}:", name), temp_c);
                } else {
                    println!("  {:<10}(not connected)", format!("{}:", name));
                }
            }

            // R4 and newer R3 firmware (our 03.09) append the cell voltages
            // without IR loss compensation. The R4 TRM also lists a User
            // Temperature before them, but our packs return 24 bytes, so
            // take the last 4 words.
            if da.len() >= 24 {
                let start = da.len() - 8;
                println!("Uncompensated Cell Voltages:");
                for cell in 0..4 {
                    let i = start + cell * 2;
                    let mv = u16::from_le_bytes([da[i], da[i + 1]]);
                    println!("  Cell {}: {}.{:03}V", cell + 1, mv / 1000, mv % 1000);
                }
            }
        }

        if data.cb_status.len() >= 8 {
            let cb = &data.cb_status;
            println!("Cell Balancing:");
            for cell in 0..4 {
                let secs = u16::from_le_bytes([cb[cell * 2], cb[cell * 2 + 1]]);
                // R3 has a status byte with the balancing circuits that are active
                let active = cb.len() >= 19 && cb[18] & (1 << cell) != 0;
                println!(
                    "  Cell {} Time: {}s{}",
                    cell + 1,
                    secs,
                    if active { " (active)" } else { "" }
                );
            }
        }

        let qmax = gauge_qmax(data);
        let resistance = gauge_cell_resistance(data);
        if let Some(lstatus) = gauge_lstatus(data) {
            println!("Impedance Track: 0x{:02X}", lstatus);
            for flag in decode_lstatus(lstatus) {
                println!("  - {}", flag);
            }
        }
        if data.gauge_status1.len() >= 12 {
            let gs1 = &data.gauge_status1;
            println!(
                "  True FCC:  {}mAh, {}.{:02}Wh (before smoothing)",
                le_u16_at(gs1, 8),
                le_u16_at(gs1, 10) / 100,
                le_u16_at(gs1, 10) % 100
            );
        }
        if let (Some(qmax), Some(resistance)) = (qmax, resistance) {
            for cell in 0..4 {
                println!(
                    "  Cell {}: QMax {}mAh, Resistance {:.1}mOhm",
                    cell + 1,
                    qmax[cell],
                    resistance[cell]
                );
            }
        }

        if data.lifetime1.len() >= 32 {
            let lt1 = &data.lifetime1;
            println!("LifeTime1:");
            println!(
                "  Cell 1 Max Voltage: {}mV",
                u16::from_le_bytes([lt1[0], lt1[1]])
            );
            println!(
                "         Min Voltage: {}mV",
                u16::from_le_bytes([lt1[8], lt1[9]])
            );
            println!(
                "  Cell 2 Max Voltage: {}mV",
                u16::from_le_bytes([lt1[2], lt1[3]])
            );
            println!(
                "         Min Voltage: {}mV",
                u16::from_le_bytes([lt1[10], lt1[11]])
            );
            println!(
                "  Cell 3 Max Voltage: {}mV",
                u16::from_le_bytes([lt1[4], lt1[5]])
            );
            println!(
                "         Min Voltage: {}mV",
                u16::from_le_bytes([lt1[12], lt1[13]])
            );
            println!(
                "  Cell 4 Max Voltage: {}mV",
                u16::from_le_bytes([lt1[6], lt1[7]])
            );
            println!(
                "         Min Voltage: {}mV",
                u16::from_le_bytes([lt1[14], lt1[15]])
            );
            println!(
                "  Max Delta Cell Voltage: {}mV",
                u16::from_le_bytes([lt1[16], lt1[17]])
            );
            println!(
                "  Max Charge Current:     {:.2}A",
                u16::from_le_bytes([lt1[18], lt1[19]]) as f32 / 1000.0
            );
            println!(
                "  Max Discharge Current:  {:.2}A",
                i16::from_le_bytes([lt1[20], lt1[21]]).unsigned_abs() as f32 / 1000.0
            );
            println!(
                "  Max Avg Dsg Current:    {:.2}A",
                i16::from_le_bytes([lt1[22], lt1[23]]).unsigned_abs() as f32 / 1000.0
            );
            // Signed, in cW (10mW units)
            println!(
                "  Max Avg Dsg Power:      {:.2}W",
                i16::from_le_bytes([lt1[24], lt1[25]]).unsigned_abs() as f32 / 100.0
            );
            // Temperatures are signed 8-bit degrees Celsius
            println!("  Max Temp Cell:          {}C", lt1[26] as i8);
            println!("  Min Temp Cell:          {}C", lt1[27] as i8);
            println!("  Max Delta Cell Temp:    {}C", lt1[28] as i8);
            println!("  Max Temp Int Sensor:    {}C", lt1[29] as i8);
            println!("  Min Temp Int Sensor:    {}C", lt1[30] as i8);
            println!("  Max Temp FET:           {}C", lt1[31] as i8);
        }

        if let Some(cb_hours) = lifetime2_cb_hours(&data.lifetime2) {
            let lt2 = &data.lifetime2;
            println!("LifeTime2:");
            println!("  No. of Shutdowns:       {}", lt2[0]);
            println!("  No. of Partial Resets:  {}", lt2[1]);
            println!("  No. of Full Resets:     {}", lt2[2]);
            println!("  No. of WDT Resets:      {}", lt2[3]);
            for (i, hours) in cb_hours.iter().enumerate() {
                if lt2.len() == 20 {
                    // R3: u32 seconds
                    let secs = u32::from_le_bytes([
                        lt2[4 + i * 4],
                        lt2[5 + i * 4],
                        lt2[6 + i * 4],
                        lt2[7 + i * 4],
                    ]);
                    println!(
                        "  CB Time Cell {}:         {}s ({:.1}h)",
                        i + 1,
                        secs,
                        hours
                    );
                } else {
                    // R2: u8 in 2 hour units
                    println!("  CB Time Cell {}:         {}h", i + 1, hours);
                }
            }
        }

        if !data.lifetime3.is_empty() {
            println!("LifeTime3:");
            if data.lifetime3.len() == 4 {
                // R3 format: 1×u32 Total FW Runtime in seconds
                let runtime_s = u32::from_le_bytes([
                    data.lifetime3[0],
                    data.lifetime3[1],
                    data.lifetime3[2],
                    data.lifetime3[3],
                ]);
                let hours = runtime_s as f64 / 3600.0;
                println!(
                    "  Total FW Runtime:       {}s ({:.1}h / {:.1}d)",
                    runtime_s,
                    hours,
                    hours / 24.0
                );
            } else if data.lifetime3.len() == 16 {
                // R2 format: 8×u16 (runtime + 7 temperature time bins)
                let lt3 = &data.lifetime3;
                println!(
                    "  Total FW Runtime:       {}h",
                    u16::from_le_bytes([lt3[0], lt3[1]])
                );
                println!(
                    "  Time in Under Temp:     {}h",
                    u16::from_le_bytes([lt3[2], lt3[3]])
                );
                println!(
                    "  Time in Low Temp:       {}h",
                    u16::from_le_bytes([lt3[4], lt3[5]])
                );
                println!(
                    "  Time in Std Temp Low:   {}h",
                    u16::from_le_bytes([lt3[6], lt3[7]])
                );
                println!(
                    "  Time in Std Temp:       {}h",
                    u16::from_le_bytes([lt3[8], lt3[9]])
                );
                println!(
                    "  Time in Std Temp High:  {}h",
                    u16::from_le_bytes([lt3[10], lt3[11]])
                );
                println!(
                    "  Time in High Temp:      {}h",
                    u16::from_le_bytes([lt3[12], lt3[13]])
                );
                println!(
                    "  Time in Over Temp:      {}h",
                    u16::from_le_bytes([lt3[14], lt3[15]])
                );
            } else {
                println!("  Raw: {}", hex_encode(&data.lifetime3));
            }
        }

        if !data.lifetime4.is_empty() {
            println!("LifeTime4:");
            if data.lifetime4.len() >= 32 {
                let lt4 = &data.lifetime4;
                println!(
                    "  Cell Over-Voltage:        {} (last @ cycle {})",
                    u16::from_le_bytes([lt4[0], lt4[1]]),
                    u16::from_le_bytes([lt4[2], lt4[3]])
                );
                println!(
                    "  Cell Under-Voltage:       {} (last @ cycle {})",
                    u16::from_le_bytes([lt4[4], lt4[5]]),
                    u16::from_le_bytes([lt4[6], lt4[7]])
                );
                println!(
                    "  Over-Current Discharge 1: {} (last @ cycle {})",
                    u16::from_le_bytes([lt4[8], lt4[9]]),
                    u16::from_le_bytes([lt4[10], lt4[11]])
                );
                println!(
                    "  Over-Current Discharge 2: {} (last @ cycle {})",
                    u16::from_le_bytes([lt4[12], lt4[13]]),
                    u16::from_le_bytes([lt4[14], lt4[15]])
                );
                println!(
                    "  Over-Current Charge 1:    {} (last @ cycle {})",
                    u16::from_le_bytes([lt4[16], lt4[17]]),
                    u16::from_le_bytes([lt4[18], lt4[19]])
                );
                println!(
                    "  Over-Current Charge 2:    {} (last @ cycle {})",
                    u16::from_le_bytes([lt4[20], lt4[21]]),
                    u16::from_le_bytes([lt4[22], lt4[23]])
                );
                println!(
                    "  Overload in Discharge:    {} (last @ cycle {})",
                    u16::from_le_bytes([lt4[24], lt4[25]]),
                    u16::from_le_bytes([lt4[26], lt4[27]])
                );
                println!(
                    "  Short-Circuit Discharge:  {} (last @ cycle {})",
                    u16::from_le_bytes([lt4[28], lt4[29]]),
                    u16::from_le_bytes([lt4[30], lt4[31]])
                );
            }
        }

        if !data.lifetime5.is_empty() {
            println!("LifeTime5:");
            if data.lifetime5.len() >= 32 {
                let lt5 = &data.lifetime5;
                println!(
                    "  Short-Circuit Charge:     {} (last @ cycle {})",
                    u16::from_le_bytes([lt5[0], lt5[1]]),
                    u16::from_le_bytes([lt5[2], lt5[3]])
                );
                println!(
                    "  Over-Temp Charge:         {} (last @ cycle {})",
                    u16::from_le_bytes([lt5[4], lt5[5]]),
                    u16::from_le_bytes([lt5[6], lt5[7]])
                );
                println!(
                    "  Over-Temp Discharge:      {} (last @ cycle {})",
                    u16::from_le_bytes([lt5[8], lt5[9]]),
                    u16::from_le_bytes([lt5[10], lt5[11]])
                );
                println!(
                    "  Over-Temp FET:            {} (last @ cycle {})",
                    u16::from_le_bytes([lt5[12], lt5[13]]),
                    u16::from_le_bytes([lt5[14], lt5[15]])
                );
                println!(
                    "  Valid Charge Terminations:{} (last @ cycle {})",
                    u16::from_le_bytes([lt5[16], lt5[17]]),
                    u16::from_le_bytes([lt5[18], lt5[19]])
                );
                println!(
                    "  QMax Updates:             {} (last @ cycle {})",
                    u16::from_le_bytes([lt5[20], lt5[21]]),
                    u16::from_le_bytes([lt5[22], lt5[23]])
                );
                println!(
                    "  Resistance Updates:       {} (last @ cycle {})",
                    u16::from_le_bytes([lt5[24], lt5[25]]),
                    u16::from_le_bytes([lt5[26], lt5[27]])
                );
                println!(
                    "  Ra Disable:               {} (last @ cycle {})",
                    u16::from_le_bytes([lt5[28], lt5[29]]),
                    u16::from_le_bytes([lt5[30], lt5[31]])
                );
            }
        }

        if let Some(hours) = lifetime_temp_soc_hours(data) {
            // Thresholds are only known when unsealed or for known packs
            let labels: [String; 7] = match temp_range_thresholds(data) {
                Some(TempRanges { thresholds: t, .. }) => core::array::from_fn(|i| {
                    let range = match i {
                        0 => format!("<{:.0}C", t[0]),
                        6 => format!(">{:.0}C", t[5]),
                        _ if t[i - 1] >= t[i] => "unused".to_string(),
                        _ => format!("{:.0}-{:.0}C", t[i - 1], t[i]),
                    };
                    format!("{:<4}{:>7}", TEMP_RANGES[i], range)
                }),
                None => TEMP_RANGES.map(|name| format!("{:<4}", name)),
            };
            let width = labels[0].len();
            println!("Time in Temperature and Charge Ranges (hours):");
            print!("  {:<width$}", "RSOC");
            for soc in SOC_RANGES {
                print!("{:>8}", soc);
            }
            println!();
            for (label, row) in labels.iter().zip(hours.iter()) {
                print!("  {}", label);
                for h in row {
                    print!("{:>8.1}", h);
                }
                println!();
            }
        }
    }

    // Print health analysis at the end
    analyze_health(data);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Info,
    Warning,
    Issue,
}

#[derive(Debug)]
pub struct Finding {
    pub severity: Severity,
    pub message: String,
}

/// Capacity relative to design capacity in percent.
/// Prefers the StateOfHealth FCC, which the gauge simulates at 25C and a
/// typical load, over the runtime FCC that changes with load and temperature.
fn capacity_retention(data: &BatteryData) -> Option<f32> {
    if data.design_capacity == 0 {
        return None;
    }
    let capacity_10mwh = data.mode & 0x8000 != 0;
    let soh = &data.state_of_health;
    let full = match (soh.len() >= 4, capacity_10mwh) {
        (true, false) => le_u16_at(soh, 0),
        (true, true) => le_u16_at(soh, 2),
        (false, _) => data.full_charge_capacity,
    };
    (full > 0).then(|| full as f32 / data.design_capacity as f32 * 100.0)
}

/// Spread between the largest and smallest value relative to the smallest, in percent
fn spread_percent(values: &[f32]) -> Option<f32> {
    let min = values.iter().cloned().fold(f32::INFINITY, f32::min);
    let max = values.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    (min > 0.0).then(|| (max - min) / min * 100.0)
}

/// Analyze battery health, returning findings sorted by severity, most severe first.
/// Thresholds follow the bq40z50 protection and permanent fail defaults where there is one.
pub fn health_findings(data: &BatteryData) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut add = |severity, message: String| findings.push(Finding { severity, message });
    let r3 = is_r3(data);
    let cycles = data.cycle_count;

    // Protection and permanent fail status
    if data.safety_status != 0 {
        add(
            Severity::Issue,
            format!(
                "Safety protection active: {}",
                decode_safety_status(data.safety_status).join(", ")
            ),
        );
    }
    if data.pf_status != 0 {
        add(
            Severity::Issue,
            format!(
                "Permanent failure: {}",
                decode_pf_status(data.pf_status, r3).join(", ")
            ),
        );
    }
    if data.safety_alert != 0 {
        add(
            Severity::Warning,
            format!(
                "Safety protection about to trip: {}",
                decode_safety_alert(data.safety_alert).join(", ")
            ),
        );
    }
    if data.pf_alert != 0 {
        add(
            Severity::Warning,
            format!(
                "Permanent failure about to trip: {}",
                decode_pf_status(data.pf_alert, r3).join(", ")
            ),
        );
    }

    // Battery status alarms
    // TCA and TDA are also set on normal charge termination and when nearly empty
    let fully_charged = data.battery_status & (1 << 5) != 0;
    if data.battery_status & (1 << 15) != 0 {
        add(Severity::Issue, "Over-Charged Alarm active".to_string());
    }
    if data.battery_status & (1 << 12) != 0 {
        add(Severity::Issue, "Over Temperature Alarm active".to_string());
    }
    if data.battery_status & (1 << 14) != 0 && !fully_charged {
        add(
            Severity::Warning,
            "Terminate Charge Alarm active before fully charged".to_string(),
        );
    }
    if data.battery_status & (1 << 11) != 0 && data.rel_state_of_charge > 10 {
        add(
            Severity::Warning,
            format!(
                "Terminate Discharge Alarm active at {}%",
                data.rel_state_of_charge
            ),
        );
    }
    if data.battery_status & (1 << 4) != 0 {
        add(Severity::Info, "Battery is fully discharged".to_string());
    }

    // Charging currently blocked
    if data.operation_status & (1 << 14) != 0 && !fully_charged {
        add(Severity::Info, "Charging is disabled (XCHG)".to_string());
    }
    if data.operation_status & (1 << 13) != 0 {
        add(Severity::Info, "Discharging is disabled (XDSG)".to_string());
    }
    if !data.charging_status.is_empty() {
        let charging = le_u32(&data.charging_status);
        if charging & (1 << 12) != 0 {
            add(
                Severity::Info,
                "Charge inhibited, temperature outside of charging range".to_string(),
            );
        }
        if r3 && charging & (1 << 13) != 0 {
            add(
                Severity::Info,
                "Charge suspended, temperature outside of charging range".to_string(),
            );
        }
    }

    // Capacity
    if let Some(retention) = capacity_retention(data) {
        if retention < 50.0 {
            add(
                Severity::Issue,
                format!("Severe capacity degradation: {:.0}%", retention),
            );
        } else if retention < 70.0 {
            add(
                Severity::Warning,
                format!("Significant capacity degradation: {:.0}%", retention),
            );
        } else if retention < 80.0 {
            add(
                Severity::Warning,
                format!("Moderate capacity degradation: {:.0}%", retention),
            );
        }
        // Typical cells keep 80% for 500+ cycles, so ~4% per 100 cycles
        if cycles >= 50 && retention < 100.0 {
            let loss_per_100 = (100.0 - retention) / cycles as f32 * 100.0;
            if loss_per_100 > 8.0 {
                add(
                    Severity::Warning,
                    format!(
                        "Capacity fading quickly: {:.1}% per 100 cycles",
                        loss_per_100
                    ),
                );
            }
        }
    }

    // Cell voltage balance. Cells diverge naturally when nearly empty, so like
    // the gauge's voltage imbalance check, only consider it above 3.5V.
    let cells = [
        data.cell_voltage1,
        data.cell_voltage2,
        data.cell_voltage3,
        data.cell_voltage4,
    ];
    let max_cell = *cells.iter().max().unwrap();
    let cell_delta = max_cell - cells.iter().min().unwrap();
    if max_cell >= 3500 && cell_delta > 100 {
        add(
            Severity::Warning,
            format!("Cell imbalance: {}mV difference (>100mV)", cell_delta),
        );
    }

    // Cell capacity and resistance balance, both learned by Impedance Track
    if let Some(qmax) = gauge_qmax(data) {
        if let Some(spread) = spread_percent(&qmax.map(|q| q as f32)) {
            // Default QMax imbalance permanent fail threshold is 10%
            if spread >= 10.0 {
                add(
                    Severity::Issue,
                    format!("Cell capacity imbalance: QMax differs by {:.1}%", spread),
                );
            } else if spread >= 5.0 {
                add(
                    Severity::Warning,
                    format!("Cell capacity imbalance: QMax differs by {:.1}%", spread),
                );
            }
        }
    }
    if let Some(resistance) = gauge_cell_resistance(data) {
        if let Some(spread) = spread_percent(&resistance) {
            if spread >= 50.0 {
                add(
                    Severity::Warning,
                    format!("Cell resistance imbalance: differs by {:.0}%", spread),
                );
            }
        }
    }
    if let Some(cb_hours) = lifetime2_cb_hours(&data.lifetime2) {
        let max = cb_hours.iter().cloned().fold(0.0, f64::max);
        let min = cb_hours.iter().cloned().fold(f64::INFINITY, f64::min);
        // Default cell balancing permanent fail delta threshold is 40h
        if max - min >= 40.0 {
            add(
                Severity::Warning,
                format!(
                    "Cells need very different balancing: {:.1}h vs {:.1}h",
                    max, min
                ),
            );
        }
    }

    // Lifetime extremes
    if data.lifetime1.len() >= 32 {
        let lt1 = &data.lifetime1;
        let max_delta = le_u16_at(lt1, 16);
        if max_delta > 300 {
            add(
                Severity::Warning,
                format!(
                    "Historical cell imbalance: {}mV max delta recorded",
                    max_delta
                ),
            );
        }
        let min_cell = [8, 10, 12, 14].map(|i| le_u16_at(lt1, i));
        let min_cell = min_cell.iter().min().unwrap();
        if *min_cell < 2500 {
            add(
                Severity::Warning,
                format!(
                    "Cell deeply discharged: {}.{:03}V lowest recorded",
                    min_cell / 1000,
                    min_cell % 1000
                ),
            );
        }

        // Signed 8-bit degrees Celsius
        let max_temp = lt1[26] as i8;
        let min_temp = lt1[27] as i8;
        if max_temp > 55 {
            add(
                Severity::Warning,
                format!("High temperature recorded: {}C max", max_temp),
            );
        }
        if min_temp < 5 {
            add(
                Severity::Info,
                format!("Low temperature recorded: {}C min", min_temp),
            );
        }
    }

    if let Some(&wdt_resets) = data.lifetime2.get(3) {
        if wdt_resets > 0 {
            add(
                Severity::Warning,
                format!("{} gauge watchdog resets", wdt_resets),
            );
        }
    }

    // Safety events: count and cycle count of the last one
    let event = |block: &[u8], i: usize| (le_u16_at(block, i), le_u16_at(block, i + 2));
    if data.lifetime4.len() >= 32 {
        let lt4 = &data.lifetime4;
        let warnings = [
            (0, "cell over-voltage"),
            (4, "cell under-voltage (drained to empty)"),
            (8, "over-current discharge (tier 1)"),
            (12, "over-current discharge (tier 2)"),
            (16, "over-current charge (tier 1)"),
            (20, "over-current charge (tier 2)"),
            (24, "overload in discharge"),
        ];
        for (i, name) in warnings {
            let (count, last) = event(lt4, i);
            if count > 0 {
                add(
                    Severity::Warning,
                    format!("{} {} events, last at cycle {}", count, name, last),
                );
            }
        }
        let (count, last) = event(lt4, 28);
        if count > 0 {
            add(
                Severity::Issue,
                format!(
                    "{} short-circuit in discharge events, last at cycle {}",
                    count, last
                ),
            );
        }
    }

    if data.lifetime5.len() >= 32 {
        let lt5 = &data.lifetime5;
        let (count, last) = event(lt5, 0);
        if count > 0 {
            add(
                Severity::Issue,
                format!(
                    "{} short-circuit in charge events, last at cycle {}",
                    count, last
                ),
            );
        }
        for (i, name) in [
            (4, "over-temperature in charge"),
            (8, "over-temperature in discharge"),
            (12, "FET over-temperature"),
        ] {
            let (count, last) = event(lt5, i);
            if count > 0 {
                add(
                    Severity::Warning,
                    format!("{} {} events, last at cycle {}", count, name, last),
                );
            }
        }

        // Gauge learning. QMax only updates after a qualified OCV reading
        // before and after enough charge has passed.
        let (terminations, last_termination) = event(lt5, 16);
        let (qmax_updates, last_qmax) = event(lt5, 20);
        let (ra_updates, _) = event(lt5, 24);
        let (ra_disables, _) = event(lt5, 28);
        const LEARN_HINT: &str =
            "charge to 100%, rest 2h, discharge by at least 40% at 10-40C, rest 5h";
        if qmax_updates == 0 && cycles >= 10 {
            add(
                Severity::Warning,
                format!("Gauge never learned the capacity. To learn, {}", LEARN_HINT),
            );
        } else if qmax_updates > 0 && cycles.saturating_sub(last_qmax) >= 30 {
            add(
                Severity::Warning,
                format!(
                    "Gauge capacity not re-learned since cycle {}. To learn, {}",
                    last_qmax, LEARN_HINT
                ),
            );
        }

        if cycles > 10 && terminations < (cycles * 8 / 10) {
            add(
                Severity::Info,
                format!(
                    "Rarely charged to full: {} terminations over {} cycles",
                    terminations, cycles
                ),
            );
        } else if terminations > 0 && cycles.saturating_sub(last_termination) >= 30 {
            add(
                Severity::Info,
                format!("Not charged to full since cycle {}", last_termination),
            );
        }

        // How often resistance (Ra) table updates were disabled relative to updates
        if ra_updates > 0 {
            let disable_rate = (ra_disables as f32 / ra_updates as f32) * 100.0;
            if disable_rate > 20.0 {
                add(
                    Severity::Warning,
                    format!(
                        "Resistance updates disabled often: {} disables over {} updates ({:.1}%)",
                        ra_disables, ra_updates, disable_rate
                    ),
                );
            }
        }
    }

    if let Some(max_error) = data.max_error {
        if max_error > 10 {
            add(
                Severity::Warning,
                format!("Charge estimate may be off by up to {}%", max_error),
            );
        }
    }
    let gauging = le_u32(&data.gauging_status);
    let it_disabled = !data.gauging_status.is_empty() && gauging & (1 << 12) == 0;
    let lstatus_disabled = gauge_lstatus(data).is_some_and(|l| l & (1 << 2) == 0);
    if it_disabled || lstatus_disabled {
        add(
            Severity::Warning,
            "Impedance Track gauging is disabled".to_string(),
        );
    }
    if gauging & (1 << 7) != 0 {
        add(
            Severity::Warning,
            "Gauge requests a condition cycle (full charge and discharge)".to_string(),
        );
    }

    // Usage: high temperature and high charge speed up aging
    if let Some(hours) = lifetime_temp_soc_hours(data) {
        let total: f64 = hours.iter().flatten().sum();
        // With known thresholds, count the ranges starting at 45C or above.
        // Our packs reduce charging above 45C (T5/T6) and the EC doesn't
        // start charging above 45C on most packs.
        // Otherwise fall back to the HT and OT rows.
        let (hot_rows, description) = match temp_range_thresholds(data) {
            Some(ranges) => (
                (1..TEMP_RANGES.len())
                    .filter(|&i| ranges.thresholds[i - 1] >= HOT_TEMP_C)
                    .collect::<Vec<_>>(),
                format!("above {:.0}C", HOT_TEMP_C),
            ),
            None => (vec![5, 6], "in high temperature ranges".to_string()),
        };
        let hot: f64 = hot_rows.iter().flat_map(|&i| hours[i].iter()).sum();
        if total > 0.0 && hot / total >= 0.05 {
            add(
                Severity::Warning,
                format!(
                    "Spent {:.0}% of the time {}",
                    hot / total * 100.0,
                    description
                ),
            );
        }
        // >=95% and >=90% columns
        let full: f64 = hours.iter().map(|row| row[0] + row[1]).sum();
        if total > 0.0 && full / total >= 0.5 {
            add(
                Severity::Warning,
                format!(
                    "Spent {:.0}% of the time above 90% charge, consider setting a charge limit",
                    full / total * 100.0
                ),
            );
        }
    }

    findings.sort_by_key(|f| core::cmp::Reverse(f.severity));
    findings
}

/// Analyze battery health and print a summary
pub fn analyze_health(data: &BatteryData) {
    println!("\n=== Battery Health Analysis ===\n");

    let findings = health_findings(data);
    let worst = findings.first().map(|f| f.severity);
    match worst {
        Some(Severity::Issue) => println!("Status: NEEDS ATTENTION"),
        Some(Severity::Warning) => println!("Status: GOOD (with notes)"),
        _ => {
            println!("Status: HEALTHY");
            println!("  No issues detected. Battery is operating normally.");
        }
    }
    for finding in &findings {
        let label = match finding.severity {
            Severity::Issue => "Issue",
            Severity::Warning => "Note",
            Severity::Info => "Info",
        };
        println!("  {}: {}", label, finding.message);
    }

    // Print summary stats
    println!("\nSummary:");
    println!("  Cycle count: {}", data.cycle_count);
    if data.design_capacity > 0 && data.full_charge_capacity > 0 {
        let capacity_10mwh = data.mode & 0x8000 != 0;
        let retention = (data.full_charge_capacity as f32 / data.design_capacity as f32) * 100.0;
        if capacity_10mwh {
            println!(
                "  Capacity: {:.2} / {:.2} Wh ({:.0}%)",
                data.full_charge_capacity as f32 / 100.0,
                data.design_capacity as f32 / 100.0,
                retention
            );
        } else {
            println!(
                "  Capacity: {} / {} mAh ({:.0}%)",
                data.full_charge_capacity, data.design_capacity, retention
            );
        }
    }
    if !data.state_of_health.is_empty() {
        let soh_mah = le_u16_at(&data.state_of_health, 0);
        let soh_cwh = le_u16_at(&data.state_of_health, 2);
        let retention = capacity_retention(data)
            .map(|r| format!(" ({:.0}% of design)", r))
            .unwrap_or_default();
        println!(
            "  State of Health: {}mAh ({}.{:02}Wh){}",
            soh_mah,
            soh_cwh / 100,
            soh_cwh % 100,
            retention
        );
    }
    let cells = [
        data.cell_voltage1,
        data.cell_voltage2,
        data.cell_voltage3,
        data.cell_voltage4,
    ];
    let cell_delta = cells.iter().max().unwrap() - cells.iter().min().unwrap();
    println!("  Current cell balance: {}mV spread", cell_delta);
    if let Some(qmax) = gauge_qmax(data) {
        let spread = spread_percent(&qmax.map(|q| q as f32))
            .map(|s| format!(" ({:.1}% spread)", s))
            .unwrap_or_default();
        println!(
            "  Cell capacity (QMax): {} / {} / {} / {} mAh{}",
            qmax[0], qmax[1], qmax[2], qmax[3], spread
        );
    }
    if let Some(r) = gauge_cell_resistance(data) {
        println!(
            "  Cell resistance: {:.1} / {:.1} / {:.1} / {:.1} mOhm",
            r[0], r[1], r[2], r[3]
        );
    }
    if let Some(cb_times) = lifetime2_cb_hours(&data.lifetime2) {
        println!(
            "  Cell balancing time: {:.1}h / {:.1}h / {:.1}h / {:.1}h",
            cb_times[0], cb_times[1], cb_times[2], cb_times[3]
        );
    }
    if let Some(hours) = lifetime_temp_soc_hours(data) {
        let total: f64 = hours.iter().flatten().sum();
        let full: f64 = hours.iter().map(|row| row[0] + row[1]).sum();
        if total > 0.0 {
            println!(
                "  Time above 90% charge: {:.0}h of {:.0}h ({:.0}%)",
                full,
                total,
                full / total * 100.0
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn test_bins_path(filename: &str) -> PathBuf {
        let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("test_bins");
        path.push(filename);
        path
    }

    #[test]
    fn test_parse_battery_dump() {
        let path = test_bins_path("battery_00E3.txt");
        if !path.exists() {
            // Skip test if dump file doesn't exist yet
            eprintln!("Skipping test: {:?} not found", path);
            return;
        }

        let data = BatteryData::read_from_file(&path).expect("Failed to read dump file");

        // Basic info
        assert_eq!(data.mode, 0x6001);
        assert_eq!(data.serial_num, 0x00E3);
        assert!(!data.device_name.is_empty());
        assert!(!data.manufacturer_name.is_empty());

        // Verify temperature is reasonable (0-100C range in 0.1K units)
        let temp_c = (data.temperature as f32 / 10.0) - 273.15;
        assert!(
            temp_c > 0.0 && temp_c < 100.0,
            "Temperature {} out of range",
            temp_c
        );

        // Verify voltage is reasonable (10-20V for 4-cell pack)
        let voltage_v = data.voltage as f32 / 1000.0;
        assert!(
            voltage_v > 10.0 && voltage_v < 25.0,
            "Voltage {} out of range",
            voltage_v
        );

        // Verify cell voltages add up approximately to total
        let cell_sum =
            data.cell_voltage1 + data.cell_voltage2 + data.cell_voltage3 + data.cell_voltage4;
        let diff = (cell_sum as i32 - data.voltage as i32).abs();
        assert!(
            diff < 100,
            "Cell voltages don't add up: {} vs {}",
            cell_sum,
            data.voltage
        );
    }

    #[test]
    fn test_parse_lifetime_data() {
        let path = test_bins_path("battery_00E3.txt");
        if !path.exists() {
            eprintln!("Skipping test: {:?} not found", path);
            return;
        }

        let data = BatteryData::read_from_file(&path).expect("Failed to read dump file");

        // Check lifetime1 has expected length
        if !data.lifetime1.is_empty() {
            assert_eq!(data.lifetime1.len(), 32, "LifeTime1 should be 32 bytes");

            // Check cell max voltages are reasonable (3.0-4.5V)
            for i in 0..4 {
                let max_v = u16::from_le_bytes([data.lifetime1[i * 2], data.lifetime1[i * 2 + 1]]);
                assert!(
                    max_v > 3000 && max_v < 4600,
                    "Cell {} max voltage {} out of range",
                    i + 1,
                    max_v
                );
            }

            // Check temperatures are reasonable
            let max_temp = data.lifetime1[26] as i8;
            let min_temp = data.lifetime1[27] as i8;
            assert!(max_temp < 100, "Max temp {} too high", max_temp);
            assert!(
                min_temp < max_temp || min_temp == 0,
                "Min temp {} > max temp {}",
                min_temp,
                max_temp
            );

            // Max Avg Dsg Power is signed cW; the dump's -7899 means 78.99W
            let power_cw = i16::from_le_bytes([data.lifetime1[24], data.lifetime1[25]]);
            assert_eq!(power_cw, -7899);
            assert_eq!(power_cw.unsigned_abs() / 100, 78);
        }

        // Check lifetime2 has expected length (8 bytes on R2, 20 bytes on R3)
        if !data.lifetime2.is_empty() {
            assert!(
                data.lifetime2.len() == 8 || data.lifetime2.len() == 20,
                "LifeTime2 should be 8 or 20 bytes, got {}",
                data.lifetime2.len()
            );
            assert!(lifetime2_cb_hours(&data.lifetime2).is_some());
        }
    }

    #[test]
    fn test_lifetime2_cb_hours() {
        // R3: 4 counters + 4×u32 seconds
        let r3 = hex_decode("0500050096950100CF670200AF740200B7940200");
        let hours = lifetime2_cb_hours(&r3).unwrap();
        assert!((hours[0] - 103830.0 / 3600.0).abs() < 1e-9);
        assert!((hours[3] - 169143.0 / 3600.0).abs() < 1e-9);

        // R2: 4 counters + 4×u8 in 2 hour units
        let r2 = hex_decode("0102030405060708");
        assert_eq!(lifetime2_cb_hours(&r2).unwrap(), [10.0, 12.0, 14.0, 16.0]);

        // Unknown layout
        assert!(lifetime2_cb_hours(&[0u8; 12]).is_none());
        assert!(lifetime2_cb_hours(&[]).is_none());
    }

    #[test]
    fn test_safety_decoders_differ() {
        // Bit 6 is AOLD only in SafetyStatus, bit 19 is PTOS only in SafetyAlert
        assert!(decode_safety_status(1 << 6).contains(&"AOLD (Overload in Discharge)"));
        assert!(decode_safety_alert(1 << 6).is_empty());
        assert!(decode_safety_alert(1 << 19).contains(&"PTOS (Precharge Timeout Suspend)"));
        assert!(decode_safety_status(1 << 19).is_empty());
        // Shared bit decodes the same in both
        assert_eq!(decode_safety_alert(1 << 0), decode_safety_status(1 << 0));
    }

    #[test]
    fn test_status_decoders() {
        // 3 byte ChargingStatus as read from an R3 pack
        let charging = le_u32(&hex_decode("040400"));
        assert_eq!(charging, 0x000404);
        assert_eq!(
            decode_charging_status(charging, true),
            ["STL (Standard Temperature Low)", "MV (Mid Voltage Region)"]
        );
        // R3 inserted SU at bit 13, shifting the bits above it
        assert_eq!(
            decode_charging_status(1 << 13, true),
            ["SU (Charge Suspend)"]
        );
        assert_eq!(
            decode_charging_status(1 << 13, false),
            ["MCHG (Maintenance Charge)"]
        );

        // R4 degradation mode in bits 22-23
        assert_eq!(
            decode_charging_status(2 << 22, true),
            ["DEG=SOH (SOH Based Charge Degradation)"]
        );

        let gauging = le_u32(&hex_decode("401909"));
        assert_eq!(gauging, 0x091940);
        assert!(decode_gauging_status(gauging).contains(&"QEN (Impedance Track Enabled)"));
        assert!(!decode_gauging_status(gauging).contains(&"FC (Fully Charged)"));
    }

    #[test]
    fn test_temp_range_thresholds() {
        let encode =
            |values: &[i16]| -> Vec<u8> { values.iter().flat_map(|v| v.to_le_bytes()).collect() };
        // R3 data flash defaults: T1, T2, T5, T6, T3, T4, Hysteresis
        let data = BatteryData {
            temp_ranges: encode(&[2732, 2852, 2932, 2982, 3032, 3282, 10]),
            ..Default::default()
        };
        let ranges = temp_range_thresholds(&data).unwrap();
        let expected = [0.0, 12.0, 20.0, 25.0, 30.0, 55.0];
        for (t, e) in ranges.thresholds.iter().zip(expected) {
            assert!((t - e).abs() < 0.01, "{} != {}", t, e);
        }
        assert_eq!(ranges.hysteresis, 1.0);
        assert!(ranges.from_battery);

        // Sealed, but a known pack
        let data = BatteryData {
            manufacturer_name: "NVT".to_string(),
            device_name: "FRANDBAT01".to_string(),
            ..Default::default()
        };
        let ranges = temp_range_thresholds(&data).unwrap();
        let expected = [0.0, 20.0, 45.0, 45.0, 52.0, 55.0];
        for (t, e) in ranges.thresholds.iter().zip(expected) {
            assert!((t - e).abs() < 0.01, "{} != {}", t, e);
        }
        assert!(!ranges.from_battery);

        let data = BatteryData {
            manufacturer_name: "ATC".to_string(),
            device_name: "FRANEDA".to_string(),
            ..Default::default()
        };
        let ranges = temp_range_thresholds(&data).unwrap();
        let expected = [0.0, 10.0, 25.0, 35.0, 45.0, 60.0];
        for (t, e) in ranges.thresholds.iter().zip(expected) {
            assert!((t - e).abs() < 0.01, "{} != {}", t, e);
        }
        assert_eq!(ranges.hysteresis, 0.0);
        assert!(!ranges.from_battery);

        // Thresholds of all known packs must be in ascending order
        for (manuf, device, values) in KNOWN_TEMP_RANGES {
            assert!(
                values[..6].windows(2).all(|w| w[0] <= w[1]),
                "{} {} thresholds not ascending",
                manuf,
                device
            );
        }

        // Not read (sealed), or the 24 bytes an earlier version read from
        // the R4 address, which are R3 Elevated Degrade settings
        assert!(temp_range_thresholds(&BatteryData::default()).is_none());
        let data = BatteryData {
            temp_ranges: encode(&[0x5A0E, 4000, 10000, 0x685A, 0x3310, 0, 0, 0, 0, 0, 0, 0]),
            ..Default::default()
        };
        assert!(temp_range_thresholds(&data).is_none());
    }

    #[test]
    fn test_optional_fields_roundtrip() {
        let data = BatteryData {
            max_error: Some(1),
            max_turbo_power: Some(0xD3A8),
            manufacturer_info: "FRANDBAT".to_string(),
            charging_status: vec![0x04, 0x04, 0x00],
            temp_ranges: vec![0xAC, 0x0A, 0x0A, 0x00],
            ..Default::default()
        };
        let path = std::env::temp_dir().join("framework_battery_optional_roundtrip.txt");
        data.write_to_file(&path).unwrap();
        let read = BatteryData::read_from_file(&path).unwrap();
        std::fs::remove_file(&path).unwrap();

        assert_eq!(read.max_error, Some(1));
        assert_eq!(read.max_turbo_power, Some(0xD3A8));
        assert_eq!(read.manufacturer_info, "FRANDBAT");
        assert_eq!(read.charging_status, [0x04, 0x04, 0x00]);
        assert_eq!(read.temp_ranges, [0xAC, 0x0A, 0x0A, 0x00]);
        // Missing from the dump, e.g. an older one, stays None
        assert_eq!(read.run_time_to_empty, None);
    }

    // Read from a bq40z50-R4 pack (FW 03.09) while sealed
    const GAUGE_STATUS1: &str = "A90ED1157705560933167222FB0B950BE803E803E803E8036100610062005C00";
    const GAUGE_STATUS2: &str = "030E03030303140700005E0F360F320F5B0F13024B0308000000000000000000";
    const GAUGE_STATUS3: &str = "F916FF161317E7165E0F360F320F5B0F13020800E8039A18600F400F400F600F";
    const LIFETIME8: &str = "E15A200019390D00A39508004A354F00D6A0470005950B00D95F0E00A7C81900";

    /// Healthy pack with all registers that the analysis looks at
    fn healthy_data() -> BatteryData {
        let mut data = BatteryData {
            mode: 0x6001,
            cycle_count: 15,
            design_capacity: 5491,
            full_charge_capacity: 5821,
            rel_state_of_charge: 68,
            battery_status: 0x00C0,
            cell_voltage1: 3951,
            cell_voltage2: 3956,
            cell_voltage3: 3953,
            cell_voltage4: 3951,
            max_error: Some(1),
            state_of_health: vec![0x67, 0x16, 0x6B, 0x22],
            charging_status: vec![0x04, 0x04, 0x00],
            gauging_status: vec![0x40, 0x19, 0x09],
            lifetime2: hex_decode("0500050096950100CF670200AF740200B7940200"),
            lifetime4: vec![0; 32],
            lifetime5: hex_decode(
                "0000000000000000000000000000000010000D000E000D0065010F0005000900",
            ),
            gauge_status1: hex_decode(GAUGE_STATUS1),
            gauge_status2: hex_decode(GAUGE_STATUS2),
            gauge_status3: hex_decode(GAUGE_STATUS3),
            ..Default::default()
        };
        for block in data.lifetime_temp_soc.iter_mut() {
            *block = vec![0; 32];
        }
        data.lifetime_temp_soc[2] = hex_decode(LIFETIME8);
        data
    }

    fn messages(data: &BatteryData, severity: Severity) -> Vec<String> {
        health_findings(data)
            .into_iter()
            .filter(|f| f.severity == severity)
            .map(|f| f.message)
            .collect()
    }

    #[test]
    fn test_gauge_status_decode() {
        let data = healthy_data();
        assert_eq!(gauge_qmax(&data), Some([5881, 5887, 5907, 5863]));
        let r = gauge_cell_resistance(&data).unwrap();
        assert!((r[0] - 94.7).abs() < 0.1, "{}", r[0]);
        assert!((r[3] - 89.8).abs() < 0.1, "{}", r[3]);
        assert_eq!(gauge_lstatus(&data), Some(0x0E));
        assert_eq!(
            decode_lstatus(0x0E),
            [
                "QMax and Ra updated in learning cycle",
                "Impedance Track enabled",
                "QMax updated in field"
            ]
        );
        assert_eq!(gauge_qmax(&BatteryData::default()), None);
    }

    #[test]
    fn test_lifetime_temp_soc_hours() {
        let mut data = healthy_data();
        let hours = lifetime_temp_soc_hours(&data).unwrap();
        // 0x00205AE1 seconds at >=95% in STL
        assert!((hours[2][0] - 589.0).abs() < 0.1, "{}", hours[2][0]);
        assert_eq!(hours[0], [0.0; 8]);

        // R2 doesn't have them
        data.lifetime_temp_soc[6].clear();
        assert!(lifetime_temp_soc_hours(&data).is_none());
    }

    #[test]
    fn test_health_findings_healthy() {
        let findings = health_findings(&healthy_data());
        assert!(findings.is_empty(), "{:?}", findings);
        assert_eq!(
            capacity_retention(&healthy_data()).map(f32::round),
            Some(104.0)
        );
    }

    #[test]
    fn test_health_findings_status() {
        let mut data = healthy_data();
        // Normal charge termination sets TCA together with FC
        data.battery_status = 0x4020;
        assert!(health_findings(&data).is_empty());
        data.battery_status = 0x4000;
        assert_eq!(
            messages(&data, Severity::Warning),
            ["Terminate Charge Alarm active before fully charged"]
        );

        let mut data = healthy_data();
        data.safety_status = 1 << 1;
        assert_eq!(
            messages(&data, Severity::Issue),
            ["Safety protection active: COV (Cell Over-Voltage)"]
        );
    }

    #[test]
    fn test_health_findings_cells() {
        let mut data = healthy_data();
        // Imbalance is expected near empty
        data.cell_voltage1 = 3200;
        data.cell_voltage2 = 3400;
        data.cell_voltage3 = 3450;
        data.cell_voltage4 = 3450;
        assert!(health_findings(&data).is_empty());
        let mut data = healthy_data();
        data.cell_voltage1 = 3800;
        data.cell_voltage2 = 3950;
        assert_eq!(
            messages(&data, Severity::Warning),
            ["Cell imbalance: 153mV difference (>100mV)"]
        );

        // One cell lost 12% of its capacity
        let mut data = healthy_data();
        data.gauge_status3[6..8].copy_from_slice(&5200u16.to_le_bytes());
        assert_eq!(
            messages(&data, Severity::Issue),
            ["Cell capacity imbalance: QMax differs by 13.6%"]
        );
    }

    #[test]
    fn test_health_findings_lifetime() {
        let mut data = healthy_data();
        // 3 CUV events, last at cycle 9
        data.lifetime4[4..8].copy_from_slice(&[3, 0, 9, 0]);
        assert_eq!(
            messages(&data, Severity::Warning),
            ["3 cell under-voltage (drained to empty) events, last at cycle 9"]
        );

        // Last QMax update long ago
        let mut data = healthy_data();
        data.cycle_count = 60;
        data.lifetime5[16..18].copy_from_slice(&60u16.to_le_bytes());
        data.lifetime5[18..20].copy_from_slice(&60u16.to_le_bytes());
        let warnings = messages(&data, Severity::Warning);
        assert_eq!(warnings.len(), 1, "{:?}", warnings);
        assert!(warnings[0].starts_with("Gauge capacity not re-learned since cycle 13"));

        // Mostly sitting at full charge
        let mut data = healthy_data();
        data.lifetime_temp_soc[2][..4].copy_from_slice(&(10000 * 3600u32).to_le_bytes());
        assert_eq!(
            messages(&data, Severity::Warning),
            ["Spent 73% of the time above 90% charge, consider setting a charge limit"]
        );

        // 1000h in STH (>=60% charge), which is 45-52C on FRANDBAT01
        let mut data = healthy_data();
        data.lifetime_temp_soc[4][12..16].copy_from_slice(&(1000 * 3600u32).to_le_bytes());
        // Unknown thresholds: Only HT and OT count as hot
        assert!(messages(&data, Severity::Warning).is_empty());
        data.manufacturer_name = "NVT".to_string();
        data.device_name = "FRANDBAT01".to_string();
        let warnings = messages(&data, Severity::Warning);
        assert_eq!(warnings.len(), 1, "{:?}", warnings);
        assert!(
            warnings[0].starts_with("Spent ") && warnings[0].ends_with("% of the time above 45C"),
            "{}",
            warnings[0]
        );
    }

    #[test]
    fn test_gauge_fields_roundtrip() {
        let data = healthy_data();
        let path = std::env::temp_dir().join("framework_battery_gauge_roundtrip.txt");
        data.write_to_file(&path).unwrap();
        let read = BatteryData::read_from_file(&path).unwrap();
        std::fs::remove_file(&path).unwrap();

        assert_eq!(read.gauge_status1, data.gauge_status1);
        assert_eq!(read.gauge_status2, data.gauge_status2);
        assert_eq!(read.gauge_status3, data.gauge_status3);
        assert_eq!(read.lifetime_temp_soc, data.lifetime_temp_soc);
        assert_eq!(read.lifetime5, data.lifetime5);
    }

    #[test]
    fn test_hex_encode_decode_roundtrip() {
        let original = vec![0x00, 0x11, 0x22, 0x33, 0xAA, 0xBB, 0xCC, 0xFF];
        let encoded = hex_encode(&original);
        let decoded = hex_decode(&encoded);
        assert_eq!(original, decoded);
        // Odd length and non-hex input must not panic
        assert_eq!(hex_decode("ABC"), vec![0xAB]);
        assert_eq!(hex_decode("ZZ"), Vec::<u8>::new());
        assert_eq!(hex_decode("é"), Vec::<u8>::new());
    }

    #[test]
    fn test_manufacture_date_decode() {
        // Test date decoding: Year*512 + Month*32 + Day
        // 2024-10-06 = (2024-1980)*512 + 10*32 + 6 = 44*512 + 320 + 6 = 22528 + 326 = 22854
        let mfg_date: u16 = 22854;
        let day = mfg_date & 0x1F;
        let month = (mfg_date >> 5) & 0x0F;
        let year = (mfg_date >> 9) + 1980;
        assert_eq!(day, 6);
        assert_eq!(month, 10);
        assert_eq!(year, 2024);
    }

    #[test]
    fn test_temperature_conversion() {
        // 35.5C in 0.1K units = (35.5 + 273.15) * 10 = 3086.5 ≈ 3087
        let temp_raw: u16 = 3087;
        let temp_c = (temp_raw as f32 / 10.0) - 273.15;
        assert!(
            (temp_c - 35.55).abs() < 0.1,
            "Temperature conversion failed: {}",
            temp_c
        );
    }
}
