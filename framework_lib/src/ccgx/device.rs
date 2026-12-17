//! Communicate with CCGX (CCG5, CCG6, CCG8) PD controllers
//!
//! The current implementation talks to them by tunneling I2C through EC host commands.

use alloc::format;
use alloc::vec::Vec;
#[cfg(feature = "uefi")]
use core::prelude::rust_2021::derive;

use crate::ccgx::{AppVersion, BaseVersion, ControllerVersion};
use crate::chromium_ec::i2c_passthrough::*;
use crate::chromium_ec::{CrosEc, EcError, EcResult};
use crate::os_specific;
use crate::util::{Config, Platform};

use super::*;

const _HPI_FLASH_ENTER_SIGNATURE: char = 'P';
const _HPI_JUMP_TO_ALT_SIGNATURE: char = 'A';
const _HPI_JUMP_TO_BOOT_SIGNATURE: char = 'J';
const HPI_RESET_SIGNATURE: char = 'R';
const _HPI_FLASH_RW_SIGNATURE: char = 'F';
const HPI_RESET_DEV_CMD: u8 = 1;
const _HPI_FLASH_READ_CMD: u8 = 0;
const _HPI_FLASH_WRITE_CMD: u8 = 1;

/// Base address of the per-port HPI register space (port 0 at 0x1000, port 1 at 0x2000)
const HPI_PORT_REG_BASE: u16 = 0x1000;
/// SELECT_SINK_PDO: Mask of enabled sink PDOs. Loads new sink PDOs from the
/// write data memory, if it starts with the sink PDO signature.
const HPI_PORT_SELECT_SINK_PDO: u16 = 0x005;
/// PD_CONTROL: Issue a PD command
const HPI_PORT_PD_CONTROL: u16 = 0x006;
/// CURRENT_PDO: PDO of the current explicit contract
const HPI_PORT_CURRENT_PDO: u16 = 0x010;
/// Port response register, followed by the read data memory
const HPI_PORT_RESPONSE: u16 = 0x400;
/// Write data memory, used as input for commands
const HPI_PORT_WRITE_DATA_MEM: u16 = 0x800;
/// PD_CONTROL command to read the active local sink PDOs
const HPI_PD_CMD_READ_SNK_PDO: u8 = 0x21;
/// Response code containing PDO data
const HPI_RESPONSE_READ_PDO_DATA: u8 = 0x10;
/// Signature "SNKP" (stored little-endian) for loading new sink PDOs
const HPI_SINK_PDO_SIGNATURE: &[u8; 4] = b"PKNS";

#[derive(Debug, Copy, Clone)]
enum ControlRegisters {
    DeviceMode = 0,
    SiliconId = 2, // Two bytes long, First LSB, then MSB
    _InterruptStatus = 0x06,
    _JumpToBoot = 0x07,
    ResetRequest = 0x08,
    _FlashmodeEnter = 0x0A,
    _ValidateFw = 0x0B,
    _FlashSignature = 0x0C,
    BootLoaderVersion = 0x10,
    Firmware1Version = 0x18,
    Firmware2Version = 0x20,
    PdPortsEnable = 0x2C,
    _ResponseType = 0x7E,
    _FlashRwMem = 0x0200,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum PdPort {
    Right01,
    Left23,
    Back,
}

impl PdPort {
    /// Whether this PD controller exists on the current platform
    pub fn exists(&self) -> bool {
        self.i2c_address().is_ok() && self.i2c_port().is_ok()
    }

    /// SMBUS/I2C Address
    fn i2c_address(&self) -> EcResult<u16> {
        let config = Config::get();
        let platform = &(*config).as_ref().unwrap().platform;
        let unsupported = Err(EcError::DeviceError(
            "Controller does not exist on this platform".to_string(),
        ));

        Ok(match (platform, self) {
            (Platform::GenericFramework((left, _, _), _), PdPort::Right01) => *left,
            (Platform::GenericFramework((_, right, _), _), PdPort::Left23) => *right,
            (Platform::GenericFramework((_, _, back), _), PdPort::Back) => *back,
            // Framework AMD Platforms (CCG8)
            (
                Platform::Laptop13Amd7080
                | Platform::Laptop13AmdAi300
                | Platform::Laptop16Amd7080
                | Platform::Laptop13IntelCoreUltra3
                | Platform::Laptop16AmdAi300,
                PdPort::Right01,
            ) => 0x42,
            (
                Platform::Laptop13Amd7080
                | Platform::Laptop13AmdAi300
                | Platform::Laptop16Amd7080
                | Platform::Laptop16AmdAi300,
                PdPort::Left23,
            ) => 0x40,
            (Platform::Laptop16Amd7080 | Platform::Laptop16AmdAi300, PdPort::Back) => 0x42,
            (Platform::DesktopAmdAiMax300 | Platform::DesktopAmdAiMax400, PdPort::Back) => 0x08,
            (Platform::DesktopAmdAiMax300 | Platform::DesktopAmdAiMax400, _) => unsupported?,
            // Framework Intel Platforms (CCG5 and CCG6)
            (
                Platform::Laptop12IntelGen13
                | Platform::Laptop12IntelCore3
                | Platform::Laptop13IntelGen11
                | Platform::Laptop13IntelGen12
                | Platform::Laptop13IntelGen13
                | Platform::Laptop13IntelCoreUltra1,
                PdPort::Right01,
            ) => 0x08,
            (
                Platform::Laptop12IntelGen13
                | Platform::Laptop12IntelCore3
                | Platform::Laptop13IntelGen11
                | Platform::Laptop13IntelGen12
                | Platform::Laptop13IntelGen13
                | Platform::Laptop13IntelCoreUltra3
                | Platform::Laptop13IntelCoreUltra1,
                PdPort::Left23,
            ) => 0x40,
            (Platform::UnknownSystem, _) => {
                Err(EcError::DeviceError("Unsupported platform".to_string()))?
            }
            (_, PdPort::Back) => unsupported?,
        })
    }

    /// I2C port on the EC
    fn i2c_port(&self) -> EcResult<u8> {
        let config = Config::get();
        let platform = &(*config).as_ref().unwrap().platform;
        let unsupported = Err(EcError::DeviceError(format!(
            "Controller {:?}, does not exist on {:?}",
            self, platform
        )));

        Ok(match (platform, self) {
            (Platform::GenericFramework(_, (left, _, _)), PdPort::Right01) => *left,
            (Platform::GenericFramework(_, (_, right, _)), PdPort::Left23) => *right,
            (Platform::GenericFramework(_, (_, _, back)), PdPort::Back) => *back,
            (Platform::Laptop13IntelGen11, _) => 6,
            (Platform::Laptop13IntelGen12 | Platform::Laptop13IntelGen13, PdPort::Right01) => 6,
            (Platform::Laptop13IntelGen12 | Platform::Laptop13IntelGen13, PdPort::Left23) => 7,
            (
                Platform::Laptop13Amd7080
                | Platform::Laptop16Amd7080
                | Platform::Laptop16AmdAi300
                | Platform::Laptop13IntelCoreUltra1
                | Platform::Laptop13IntelCoreUltra3
                | Platform::Laptop13AmdAi300
                | Platform::Laptop12IntelGen13
                | Platform::Laptop12IntelCore3,
                PdPort::Right01,
            ) => 1,
            (
                Platform::Laptop13Amd7080
                | Platform::Laptop16Amd7080
                | Platform::Laptop16AmdAi300
                | Platform::Laptop13IntelCoreUltra1
                | Platform::Laptop13IntelCoreUltra3
                | Platform::Laptop13AmdAi300
                | Platform::Laptop12IntelGen13
                | Platform::Laptop12IntelCore3,
                PdPort::Left23,
            ) => 2,
            (Platform::Laptop16Amd7080 | Platform::Laptop16AmdAi300, PdPort::Back) => 5,
            (Platform::DesktopAmdAiMax300 | Platform::DesktopAmdAiMax400, PdPort::Back) => 1,
            (Platform::DesktopAmdAiMax300 | Platform::DesktopAmdAiMax400, _) => unsupported?,
            (Platform::UnknownSystem, _) => {
                Err(EcError::DeviceError("Unsupported platform".to_string()))?
            }
            (_, PdPort::Back) => unsupported?,
        })
    }
}

pub struct PdController {
    port: PdPort,
    ec: CrosEc,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum FwMode {
    BootLoader = 0,
    /// Backup CCGX firmware (No 1)
    BackupFw = 1,
    /// Main CCGX firmware (No 2)
    MainFw = 2,
}

impl TryFrom<u8> for FwMode {
    type Error = u8;

    fn try_from(byte: u8) -> Result<Self, Self::Error> {
        match byte {
            0 => Ok(Self::BootLoader),
            1 => Ok(Self::BackupFw),
            2 => Ok(Self::MainFw),
            _ => Err(byte),
        }
    }
}

pub fn decode_flash_row_size(mode_byte: u8) -> u16 {
    match (mode_byte & 0b0011_0000) >> 4 {
        0 => 128, // 0x80
        1 => 256, // 0x100
        2 => panic!("Reserved"),
        3 => 64, // 0x40
        x => panic!("Unexpected value: {}", x),
    }
}

impl PdController {
    pub fn new(port: PdPort, ec: CrosEc) -> Self {
        PdController { port, ec }
    }

    fn i2c_read(&self, addr: u16, len: u16) -> EcResult<EcI2cPassthruResponse> {
        trace!(
            "I2C passthrough from I2C Port {} to I2C Addr {}",
            self.port.i2c_port()?,
            self.port.i2c_address()?
        );
        i2c_read(
            &self.ec,
            self.port.i2c_port()?,
            self.port.i2c_address()?,
            addr,
            len,
        )
    }

    pub fn i2c_write(&self, addr: u16, data: &[u8]) -> EcResult<EcI2cPassthruResponse> {
        trace!(
            "I2C passthrough from I2C Port {} to I2C Addr {}",
            self.port.i2c_port()?,
            self.port.i2c_address()?
        );
        i2c_write(
            &self.ec,
            self.port.i2c_port()?,
            self.port.i2c_address()?,
            addr,
            data,
        )
    }

    fn ccgx_read(&self, reg: ControlRegisters, len: u16) -> EcResult<Vec<u8>> {
        self.ccgx_read_addr(reg as u16, len)
    }

    fn ccgx_read_addr(&self, addr: u16, len: u16) -> EcResult<Vec<u8>> {
        let mut data: Vec<u8> = Vec::with_capacity(len.into());

        while data.len() < len.into() {
            let remaining = len - data.len() as u16;
            let chunk_len = core::cmp::min(MAX_I2C_CHUNK, remaining.into());
            let offset = addr + data.len() as u16;
            let i2c_response = self.i2c_read(offset, chunk_len as u16)?;
            if let Err(EcError::DeviceError(err)) = i2c_response.is_successful() {
                return Err(EcError::DeviceError(format!(
                    "I2C read was not successful: {:?}",
                    err
                )));
            }
            // Don't loop forever if the EC doesn't return any data
            if i2c_response.data.is_empty() {
                return Err(EcError::DeviceError(
                    "I2C read returned no data".to_string(),
                ));
            }
            data.extend(i2c_response.data);
        }

        Ok(data)
    }

    fn ccgx_write(&self, reg: ControlRegisters, data: &[u8]) -> EcResult<()> {
        trace!("ccgx_write(reg: {:?})", reg);
        self.ccgx_write_addr(reg as u16, data)
    }

    fn ccgx_write_addr(&self, addr: u16, data: &[u8]) -> EcResult<()> {
        trace!(
            "ccgx_write(addr: {:#06X}, data.len(): {})",
            addr,
            data.len()
        );
        let mut data_written = 0;

        while data_written < data.len() {
            let chunk_len = core::cmp::min(MAX_I2C_CHUNK, data.len());
            let buffer = &data[data_written..data_written + chunk_len];
            let offset = addr + data_written as u16;

            let i2c_response = self.i2c_write(offset, buffer)?;
            if let Err(EcError::DeviceError(err)) = i2c_response.is_successful() {
                return Err(EcError::DeviceError(format!(
                    "I2C write was not successful: {:?}",
                    err
                )));
            }

            data_written += chunk_len;
        }

        Ok(())
    }

    pub fn get_silicon_id(&self) -> EcResult<u16> {
        let data = self.ccgx_read(ControlRegisters::SiliconId, 2)?;
        assert_eq!(data.len(), 2);
        Ok(u16::from_le_bytes([data[0], data[1]]))
    }

    /// Get device info (fw_mode, flash_row_size)
    pub fn get_device_info(&self) -> EcResult<(FwMode, u16)> {
        let data = self.ccgx_read(ControlRegisters::DeviceMode, 1)?;
        let byte = data[0];

        // Currently used firmware
        let fw_mode = match FwMode::try_from(byte & 0b0000_0011) {
            Ok(mode) => mode,
            Err(err_byte) => {
                return Err(EcError::DeviceError(format!(
                    "FW Mode invalid: {}",
                    err_byte
                )))
            }
        };

        let flash_row_size = decode_flash_row_size(byte);

        // All our devices support HPI v2 and we expect to use that to interact with them
        let hpi_v2 = (byte & (1 << 7)) > 0;
        debug_assert!(hpi_v2);

        Ok((fw_mode, flash_row_size))
    }
    pub fn get_fw_versions(&self) -> EcResult<ControllerFirmwares> {
        let (active_fw, _row_size) = self.get_device_info()?;
        Ok(ControllerFirmwares {
            active_fw,
            bootloader: self.get_single_fw_ver(FwMode::BootLoader)?,
            backup_fw: self.get_single_fw_ver(FwMode::BackupFw)?,
            main_fw: self.get_single_fw_ver(FwMode::MainFw)?,
        })
    }

    fn get_single_fw_ver(&self, mode: FwMode) -> EcResult<ControllerVersion> {
        let register = match mode {
            FwMode::BootLoader => ControlRegisters::BootLoaderVersion,
            FwMode::BackupFw => ControlRegisters::Firmware1Version,
            FwMode::MainFw => ControlRegisters::Firmware2Version,
        };
        let data = self.ccgx_read(register, 8)?;
        Ok(ControllerVersion {
            base: BaseVersion::from(&data[..4]),
            app: AppVersion::from(&data[4..]),
        })
    }

    pub fn print_fw_info(&self) {
        let data = self.ccgx_read(ControlRegisters::BootLoaderVersion, 8);
        let data = match data {
            Ok(data) => data,
            Err(err) => {
                println!("Failed to get PD Info: {:?}", err);
                return;
            }
        };

        assert_eq!(data.len(), 8);
        let base_ver = BaseVersion::from(&data[..4]);
        let app_ver = AppVersion::from(&data[4..]);
        println!(
            "  Bootloader Version:   Base: {},  App: {}",
            base_ver, app_ver
        );

        let data = self.ccgx_read(ControlRegisters::Firmware1Version, 8);
        let data = data.unwrap();
        assert_eq!(data.len(), 8);
        let base_ver = BaseVersion::from(&data[..4]);
        let app_ver = AppVersion::from(&data[4..]);
        println!(
            "  FW1 (Backup) Version: Base: {},  App: {}",
            base_ver, app_ver
        );

        let data = self.ccgx_read(ControlRegisters::Firmware2Version, 8);
        let data = data.unwrap();
        assert_eq!(data.len(), 8);
        let base_ver = BaseVersion::from(&data[..4]);
        let app_ver = AppVersion::from(&data[4..]);
        println!(
            "  FW2 (Main)   Version: Base: {},  App: {}",
            base_ver, app_ver
        );
    }

    pub fn reset_device(&self) -> EcResult<()> {
        self.ccgx_write(
            ControlRegisters::ResetRequest,
            &[HPI_RESET_SIGNATURE as u8, HPI_RESET_DEV_CMD],
        )?;
        Ok(())
    }

    pub fn enable_ports(&self, enable: bool) -> EcResult<()> {
        let mask = if enable { 0b11 } else { 0b00 };
        self.ccgx_write(ControlRegisters::PdPortsEnable, &[mask])?;
        Ok(())
    }

    pub fn get_port_status(&self) -> EcResult<u8> {
        let data = self.ccgx_read(ControlRegisters::PdPortsEnable, 1)?;
        assert_eq!(data.len(), 1);
        Ok(data[0])
    }

    fn port_reg(port: u8, offset: u16) -> u16 {
        HPI_PORT_REG_BASE * (port as u16 + 1) + offset
    }

    /// Get the PDO and RDO of the current explicit contract on a port
    /// (port is local to this controller: 0 or 1)
    pub fn get_current_pdo_rdo(&self, port: u8) -> EcResult<(u32, u32)> {
        let data = self.ccgx_read_addr(Self::port_reg(port, HPI_PORT_CURRENT_PDO), 8)?;
        Ok((
            u32::from_le_bytes([data[0], data[1], data[2], data[3]]),
            u32::from_le_bytes([data[4], data[5], data[6], data[7]]),
        ))
    }

    /// Read the currently active sink PDOs of a port
    ///
    /// The EC services the PD controller interrupt as well and may clear the
    /// response before we see it, so poll quickly and retry a few times.
    pub fn get_sink_pdos(&self, port: u8) -> EcResult<Vec<u32>> {
        let resp_reg = Self::port_reg(port, HPI_PORT_RESPONSE);
        for _attempt in 0..5 {
            self.ccgx_write_addr(
                Self::port_reg(port, HPI_PORT_PD_CONTROL),
                &[HPI_PD_CMD_READ_SNK_PDO],
            )?;
            for _poll in 0..50 {
                let resp = self.ccgx_read_addr(resp_reg, 36)?;
                if resp[0] != HPI_RESPONSE_READ_PDO_DATA {
                    continue;
                }
                // First word is a header (1 for sink PDOs), then the PDOs
                let len = core::cmp::min(resp[1] as usize, 32);
                let pdos: Vec<u32> = (1..len / 4)
                    .map(|i| {
                        let w = &resp[4 + i * 4..8 + i * 4];
                        u32::from_le_bytes([w[0], w[1], w[2], w[3]])
                    })
                    .collect();
                if !pdos.is_empty() {
                    return Ok(pdos);
                }
            }
        }
        Err(EcError::DeviceError(
            "Failed to read sink PDOs from PD controller".to_string(),
        ))
    }

    /// Replace the active sink PDOs of a port (RAM only, reset to firmware
    /// defaults when the PD controller resets).
    /// The PD controller renegotiates the contract with the new PDOs.
    pub fn set_sink_pdos(&self, port: u8, pdos: &[u32]) -> EcResult<()> {
        if pdos.is_empty() || pdos.len() > 7 {
            return Err(EcError::DeviceError(format!(
                "Invalid number of sink PDOs: {}",
                pdos.len()
            )));
        }
        let mut buf = [0u8; 32];
        buf[..4].copy_from_slice(HPI_SINK_PDO_SIGNATURE);
        for (i, pdo) in pdos.iter().enumerate() {
            buf[4 + i * 4..8 + i * 4].copy_from_slice(&pdo.to_le_bytes());
        }
        let mem = Self::port_reg(port, HPI_PORT_WRITE_DATA_MEM);
        self.ccgx_write_addr(mem, &buf)?;
        let mask = (1u8 << pdos.len()) - 1;
        self.ccgx_write_addr(Self::port_reg(port, HPI_PORT_SELECT_SINK_PDO), &[mask])?;
        os_specific::sleep(400_000);
        // Clear the signature so that it's not accidentally reused
        self.ccgx_write_addr(mem, &[0u8; 32])
    }
}
