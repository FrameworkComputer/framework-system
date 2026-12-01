# Advanced debugging

## Verbosity

To debug, increase the verbosity from the commandline with `-v`.
The verbosity levels are:

| Commandline | Level  |
|-------------|--------|
| `-q`        | No log |
| None        | Error  |
| `-v`        | Warn   |
| `-vv`       | Info   |
| `-vvv`      | Debug  |
| `-vvvv`     | Trace  |

For example it is useful to check which EC driver is used:

```
> framework_tool --kblight -vvv
[DEBUG] Chromium EC Driver: CrosEc
[DEBUG] send_command(command=0x22, ver=0, data_len=0)
Keyboard backlight: 0%

> framework_tool --driver portio --kblight -vvv
[DEBUG] Chromium EC Driver: Portio
[DEBUG] send_command(command=0x22, ver=0, data_len=0)
Keyboard backlight: 0%
```

## Battery

### Smart Battery

Get smart battery information by talking to the battery directly through SMBUS.

Most of the data, including safety and permanent failure status and lifetime
data, is readable without unsealing the battery.
Unsealing needs a secret key that is not available to end-users. It is
implemented for Framework internal analysis of RMA units.
End-users, please press enter to skip unseal key.

```
> sudo framework_tool --smartbattery
Enter unseal key in hex (e.g. 04143672), or press enter to skip:
Device Name:   FRANDBAT01
Manuf Name:    NVT
Serial Num:    03CD
Manuf Date:    2025-08-28
Chemistry:     LION
Manuf Info:    FRANDBATA153430BG2
SBS Version:   1.1 with PEC (Rev 1)
FW Version:    Device=0x4500 FW=03.09 Build=0x0049
Mode:          0x6001
Temperature:   35.6C
Voltage:       15.824V
  Cell 1:      3.952V
  Cell 2:      3.958V
  Cell 3:      3.959V
  Cell 4:      3.955V
Current:       -1.224A (avg -1.021A)
Time to Empty: 223min (avg 231min)
Charge:        68% (3936 / 5821 mAh)
Design:        5491mAh @ 15.480V
Health:        100% of design capacity
Max Error:     1%
Alarms:        Below 549mAh or 10min
Trip Points:   Discharge 150mAh, Charge 175mAh
Bat Status:    0x00C0 [DSG (Discharging), INIT (Initialization)]
Cycle Count:   15
Turbo:
  Max Power (10ms):       113.06W
  Sustained Power (10s):  82.57W
  Max Current:            7.687A
  Sustained Current:      5.491A
  Pack Resistance:        30mOhm
  System Resistance:      0mOhm
  Min System Voltage:     12.000V
StateOfHealth: 5735mAh, 88.11Wh
Operation Status: 0x00000387
  - PRES (System Present Low)
  - DSG (Discharge FET On)
  - CHG (Charge FET On)
  - BTP_INT (Battery Trip Point)
  - SEC=Sealed
Safety Alert: (OK)
Safety Status: (OK)
PF Alert: (OK)
PF Status: (OK)
Charging Status: 0x000404
  - STL (Standard Temperature Low)
  - MV (Mid Voltage Region)
Gauging Status: 0x091940
  - DSG (Charging Not Detected)
  - REST (OCV Reading Taken)
  - VOK (Voltages OK for QMax Update)
  - QEN (Impedance Track Enabled)
  - VDQ (Discharge Qualified for Learning)
  - LDMD (Constant Power Load Mode)
Cell Measurements:
  Cell 1: 3.976V  -0.802A   -3.19W
  Cell 2: 3.981V  -0.716A   -2.85W
  Cell 3: 3.975V  -0.863A   -3.43W
  Cell 4: 3.976V  -0.868A   -3.45W
  BAT Pin:  15.892V
  PACK Pin: 15.894V
  Power:    -12.98W (avg -16.19W)
Temperatures:
  Internal: 37.1C
  TS1:      35.6C
  TS2:      36.4C
  TS3:      (not connected)
  TS4:      (not connected)
  Cell:     35.6C
  FET:      36.4C
  Gauging:  35.6C
Uncompensated Cell Voltages:
  Cell 1: 3.976V
  Cell 2: 3.982V
  Cell 3: 3.983V
  Cell 4: 3.978V
Cell Balancing:
  Cell 1 Time: 0s
  Cell 2 Time: 4960s
  Cell 3 Time: 2480s
  Cell 4 Time: 2480s
Impedance Track: 0x0E
  - QMax and Ra updated in learning cycle
  - Impedance Track enabled
  - QMax updated in field
  True FCC:  5701mAh, 88.44Wh (before smoothing)
  Cell 1: QMax 5881mAh, Resistance 83.0mOhm
  Cell 2: QMax 5887mAh, Resistance 84.0mOhm
  Cell 3: QMax 5907mAh, Resistance 85.0mOhm
  Cell 4: QMax 5863mAh, Resistance 85.0mOhm
LifeTime1:
  Cell 1 Max Voltage: 4465mV
         Min Voltage: 2776mV
  Cell 2 Max Voltage: 4465mV
         Min Voltage: 2773mV
  Cell 3 Max Voltage: 4471mV
         Min Voltage: 2816mV
  Cell 4 Max Voltage: 4466mV
         Min Voltage: 2884mV
  Max Delta Cell Voltage: 279mV
  Max Charge Current:     5.47A
  Max Discharge Current:  6.42A
  Max Avg Dsg Current:    3.89A
  Max Avg Dsg Power:      59.29W
  Max Temp Cell:          50C
  Min Temp Cell:          22C
  Max Delta Cell Temp:    0C
  Max Temp Int Sensor:    57C
  Min Temp Int Sensor:    22C
  Max Temp FET:           56C
LifeTime2:
  No. of Shutdowns:       5
  No. of Partial Resets:  0
  No. of Full Resets:     5
  No. of WDT Resets:      0
  CB Time Cell 1:         50522s (14.0h)
  CB Time Cell 2:         69432s (19.3h)
  CB Time Cell 3:         71064s (19.7h)
  CB Time Cell 4:         41989s (11.7h)
LifeTime3:
  Total FW Runtime:       16845928s (4679.4h / 195.0d)
LifeTime4:
  Cell Over-Voltage:        0 (last @ cycle 0)
  Cell Under-Voltage:       3 (last @ cycle 9)
  Over-Current Discharge 1: 0 (last @ cycle 0)
  Over-Current Discharge 2: 0 (last @ cycle 0)
  Over-Current Charge 1:    0 (last @ cycle 0)
  Over-Current Charge 2:    0 (last @ cycle 0)
  Overload in Discharge:    0 (last @ cycle 0)
  Short-Circuit Discharge:  0 (last @ cycle 0)
LifeTime5:
  Short-Circuit Charge:     0 (last @ cycle 0)
  Over-Temp Charge:         0 (last @ cycle 0)
  Over-Temp Discharge:      0 (last @ cycle 0)
  Over-Temp FET:            0 (last @ cycle 0)
  Valid Charge Terminations:16 (last @ cycle 13)
  QMax Updates:             14 (last @ cycle 13)
  Resistance Updates:       353 (last @ cycle 14)
  Ra Disable:               5 (last @ cycle 9)
Time in Temperature and Charge Ranges (hours):
  RSOC   >=95%   >=90%   >=80%   >=60%   >=40%   >=20%   >=10%    >=0%
  UT       0.0     0.0     0.0     0.0     0.0     0.0     0.0     0.0
  LT       0.0     0.0     0.0     1.0     0.0     0.0     0.0     0.0
  STL    589.0   240.7   156.3  1442.2  1304.0   210.8   261.7   469.4
  RT       0.0     0.0     0.0     0.0     0.0     0.0     0.0     0.0
  STH      0.0     0.0     0.0     0.1     0.6     0.1     0.0     0.0
  HT       0.0     0.0     0.0     0.0     0.0     0.0     0.0     0.0
  OT       0.0     0.0     0.0     0.0     0.0     0.0     0.0     0.0

=== Battery Health Analysis ===

Status: GOOD (with notes)
  Note: 3 cell under-voltage (drained to empty) events, last at cycle 9

Summary:
  Cycle count: 15
  Capacity: 5821 / 5491 mAh (106%)
  State of Health: 5735mAh (88.11Wh) (104% of design)
  Current cell balance: 7mV spread
  Cell capacity (QMax): 5881 / 5887 / 5907 / 5863 mAh (0.8% spread)
  Cell resistance: 83.0 / 84.0 / 85.0 / 85.0 mOhm
  Cell balancing time: 14.0h / 19.3h / 19.7h / 11.7h
  Time above 90% charge: 830h of 4676h (18%)
```

## PD

### Check PD state

Example on Framework Laptop 13 AMD Ryzen AI 300

```
> sudo framework_tool.exe --pd-info
Right / Ports 01
  Silicon ID:     0x3580
  Mode:           MainFw
  Flash Row Size: 256 B
  Ports Enabled:  0, 1
  Bootloader Version:   Base: 3.6.0.009,  App: 0.0.01
  FW1 (Backup) Version: Base: 3.7.0.197,  App: 0.0.0B
  FW2 (Main)   Version: Base: 3.7.0.197,  App: 0.0.0B
Left / Ports 23
  Silicon ID:     0x3580
  Mode:           MainFw
  Flash Row Size: 256 B
  Ports Enabled:  0, 1
  Bootloader Version:   Base: 3.6.0.009,  App: 0.0.01
  FW1 (Backup) Version: Base: 3.7.0.197,  App: 0.0.0B
  FW2 (Main)   Version: Base: 3.7.0.197,  App: 0.0.0B
```

### Disable/enable/reset PD

```
# Disable all ports on PD 0
> sudo framework_tool --pd-disable 0

# Reset PD 0 (enables all ports again)
> sudo framework_tool --pd-reset 0

# Or enable all ports on PD 0 without resetting it
> sudo framework_tool --pd-enable 0
```

## Check EFI Resource Table

On Framework Desktop:

```
> sudo framework_tool --esrt
ESRT Table
  ResourceCount:        1
  ResourceCountMax:     1
  ResourceVersion:      1
ESRT Entry 0
  GUID:                 EB68DBAE-3AEF-5077-92AE-9016D1F0C856
  GUID:                 DesktopAmdAi300Bios
  Type:                 SystemFirmware
  Version:              0x204 (516)
  Min FW Version:       0x100 (256)
  Capsule Flags:        0x0
  Last Attempt Version: 0x108 (264)
  Last Attempt Status:  Success
```

## Intel ME Information

Show Intel Management Engine status, including firmware version, bootguard
configuration, and security status. This information is read from SMBIOS tables.

On Linux, additional information is available from sysfs.

```
> sudo framework_tool --meinfo
Intel ME Information (from sysfs)
  Enabled:          true
  Firmware Version: 0:18.0.15.2518
  Recovery Version: 0:18.0.15.2518
  FITC Version:     0:18.0.5.2141
  ME Family:        CSME 18+
Intel ME Status (SMBIOS Type 0xDB)
  Working State:    Normal
  Operation Mode:   Normal
  Bootguard:
    Enabled:        Yes
    ACM Active:     Yes
    ACM Done:       Yes
    FPF SOC Lock:   No
```

Use `-v` for verbose output including raw HFSTS registers and SMBIOS handle information:

```
> sudo framework_tool --meinfo -v
Intel ME Information (from sysfs)
  Enabled:          true
  Firmware Version: 0:18.0.15.2518
  Recovery Version: 0:18.0.15.2518
  FITC Version:     0:18.0.5.2141
  ME Family:        CSME 18+
ME Handles (from SMBIOS Type 14):
  Handle: 0x002D
  Handle: 0x002E
  Handle: 0x002F
  Handle: 0x0030
  Handle: 0x0031
  Handle: 0x0032
  Handle: 0x0033
Intel ME Status (SMBIOS Type 0xDB)
  Working State:    Normal
  Operation Mode:   Normal
  Bootguard:
    Enabled:        Yes
    ACM Active:     Yes
    ACM Done:       Yes
    FPF SOC Lock:   No
  HFSTS Registers:
    HFSTS1: 0xA0000255
    HFSTS2: 0x82108908
    HFSTS3: 0x00000030
    HFSTS4: 0x00000000
    HFSTS5: 0x02F41F03
    HFSTS6: 0x00000000
```

## EC System Info

Show which EC image is running, why the EC last reset and its locked state
(same as `ectool sysinfo`).

```
> framework_tool --sysinfo
EC System Info
  Current Image: RO
  Reset Flags:   0x00000048
    PowerOn
    Hibernate
  Flags:         0x00000020
    InManualRecovery
```

## Manually overriding tablet mode status

If you have a suspicion that the embedded controller does not control tablet
mode correctly based on Hall and G-Sensor, you can manually force a mode.

This may also be useful if you want to use the touchpad and keyboard while the
lid is folded back - for example if you're using an external display only (Cyberdeck).
In this case you can force laptop mode.

Tablet mode:
- Sets a GPIO connected to the touchpad to disable it
- Stops the EC from sending keypresses to the CPU

```
# Force tablet mode to disable touchpad and keyboard
> framework_tool --tablet-mode tablet

# Force laptop mode to always keep touchpad and keyboard enabled
> framework_tool --tablet-mode laptop

# Let the EC handle tablet mode automatically based on sensors
> framework_tool --tablet-mode auto
```

## Check EC switch positions

Show the current positions of the switches the EC monitors
(e.g. to debug lid or power button issues):

```
> framework_tool --switches
Current switches:   0x01
Lid switch:         OPEN
Power button:       UP
Write protect:      DISABLED
Dedicated recovery: DISABLED
```

## Check port 80 POST code history

The EC records all POST codes the BIOS writes to port 80 during boot.
Useful to debug where the BIOS got stuck if the system does not boot:

```
> framework_tool --port80read
Port 80 writes
  25 25 73 93 74 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75
  75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75
  75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 75 76 77 79 9c
  7a fe 7b f8 00 00 00 00 <--new
done.
```

## Flashing EC firmware

**IMPORTANT** Flashing EC firmware yourself is not recommended. It may render
your hardware unbootable. Please update your firmware using the official BIOS
update methods (Windows .exe, LVFS/FWUPD, EFI updater)!

This command has not been thoroughly tested on all Framework Computer systems

```
# Simulate flashing RW (to see which blocks are updated)
> framework_tool --flash-rw-ec ec.bin --dry-run

# Actually flash RW
> framework_tool --flash-rw-ec ec.bin

# Boot into EC RW firmware (will crash your OS and reboot immediately)
# EC will boot back into RO if the system turned off for 30s
> framework_tool --reboot-ec jump-rw
```

## Flashing Expansion Bay EEPROM (Framework Laptop 16)

This will render your dGPU unsuable if you flash the wrong file!
It's intended for advanced users who build their own expansion bay module.
The I2C address of the EEPROM is hardcoded to 0x50.

```
# Dump current descriptor (e.g. for backup)
> framework_tool --dump-gpu-descriptor-file foo.bin
Dumping to foo.bin
Wrote 153 bytes to foo.bin

# Update just the serial number
> framework_tool --flash-gpu-descriptor GPU FRAKMQCP41500ASSY1
> framework_tool --flash-gpu-descriptor 13 FRAKMQCP41500ASSY1
> framework_tool --flash-gpu-descriptor 0x0D FRAKMQCP41500ASSY1

# Update everything from a file
> framework_tool --flash-gpu-descriptor-file pcie_4x2.bin
```

## Analyzing binaries

### EC

Note that only since Framework Laptop 13 Intel Core Ultra (and later) the version number embedded in the ED binary is meaningful. As you can see below, in this example on Intel Core 12th/13th Gen (hx30) it's always 0.0.1.
The commit hash though is accurate and reflects the git commit it was built from.

```
> framework-tool --ec--bin ec.bin
File
  Size:                     524288 B
  Size:                        512 KB
EC
  Version:     hx30_v0.0.1-7a61a89
  RollbackVer:                   0
  Platform:                   hx30
  Version:                   0.0.1
  Commit:                  7a61a89
  Size:                       2868 B
  Size:                          2 KB
```

### PD

```
> framework_tool --pd-bin pd-0.1.14.bin
File
  Size:                      65536 B
  Size:                         64 KB
FW 1
  Silicon ID:               0x3000
  Version:                  0.1.14
  Row size:                    128 B
  Start Row:                    22
  Rows:                         95
  Size:                      12160 B
  Size:                         11 KB
FW 2
  Silicon ID:               0x3000
  Version:                  0.1.14
  Row size:                    128 B
  Start Row:                   118
  Rows:                        381
  Size:                      48768 B
  Size:                         47 KB
```

### UEFI Capsule

```
> framework_tool --capsule retimer23.cap
File
  Size:                    2232676 B
  Size:                       2180 KB
Capsule Header
  Capsule GUID: (ba2e4e6e, 3b0c, 4f25, [8a,59,4c,55,3f,c8,6e,a2])
  Header size:                  28 B
  Flags:                   0x50000
    Persist across reset  (0x10000)
    Initiate reset        (0x40000)
  Capsule Size:            2232676 B
  Capsule Size:               2180 KB
  Type:   Framework Retimer23 (Right)
```

## Raw EC Host Commands

Send an arbitrary EC host command by specifying a command ID, version, and
optional payload bytes. The response is displayed in xxd-style hex+ASCII format.

```
# Send EC_CMD_GET_VERSION (0x0002) with version 0, no payload
> sudo framework_tool --host-command 0x0002 0
Response (120 bytes):
00000000: 7375 6e66 6c6f 7765 722d 332e 302e 332d  sunflower-3.0.3-
00000010: 3838 6664 6135 3400 0000 0000 0000 0000  88fda54.........
00000020: 7375 6e66 6c6f 7765 722d 332e 302e 332d  sunflower-3.0.3-
00000030: 3838 6664 6135 3400 0000 0000 0000 0000  88fda54.........
00000040: 0000 0000 0000 0000 0000 0000 0000 0000  ................
00000050: 0000 0000 0000 0000 0000 0000 0000 0000  ................
00000060: 0100 0000 0000 0000 0000 0000 0000 0000  ................
00000070: 0000 0000 0000 0000                      ........

# Query supported versions of EC_CMD_GET_VERSION (0x0002)
# EC_CMD_GET_CMD_VERSIONS (0x0008), version 0, payload: command ID byte
# Command 2 supports version 0 and 1 (0b11 = 3)
> framework_tool --host-command 0x0008 0 2
Response (24 bytes):
00000000: 0300 0000 0000 0000 0000 0000 0000 0000  ................
00000010: 0000 0000 0000 0000                      ........
# Command 1 only supports version 0 (0b01 = 1)
> framework_tool --host-command 0x0008 0 1
Response (24 bytes):
00000000: 0100 0000 0000 0000 0000 0000 0000 0000  ................
00000010: 0000 0000 0000 0000                      ........
```

## Version Check

Check if the firmware version is what you expect, returns exit code 0 on
succcess, 1 on failure.

```
# Check which devices it's available for
> ./framework_tool --device
  [possible values: bios, ec, pd0, pd1, rtm01, rtm23, ac-left, ac-right]

For more information try '--help'

# Successful compare
> ./framework_tool --device bios --compare-version 03.01
Target Version "03.01"
Comparing BIOS version "03.01"
Compared version:   0
> echo $?
0

# Failed compare
> ./framework_tool --device bios --compare-version 03.00
    Finished dev [unoptimized + debuginfo] target(s) in 0.05s
Target Version "03.00"
Comparing BIOS version "03.01"
Compared version:   1
Error: "Fail"

> echo $?
1
```

On UEFI Shell:

```
# Check if AC is attached on left side
Shell> fs0:framework_tool.efi --device ac-left --compare-version 1
Target Version "1"
Comparing AcLeft "1"
Comparison Result: 0
# It is
Shell> echo %lasterror%
0x0

# Check if AC is attached on right side
Shell> fs0:framework_tool.efi --device ac-right --compare-version 1
Target Version "1"
Comparing AcLeft "0"
Comparison Result: 1

# It is not
Shell> echo %lasterror%
0x1
```

## EC Panic Info

See what happened when the EC last crashed:

```
> framework_tool --panicinfo
Saved panic data:
Flags: 0x0e (OLD_CONSOLE | OLD_HOSTCMD | OLD_HOSTEVENT)
=== PROCESS EXCEPTION: 09 ====== xPSR: ffffffff ===
r0 :         r1 :         r2 :         r3 :
r4 :dead6664 r5 :00000000 r6 :00000000 r7 :00000000
r8 :00000000 r9 :00000000 r10:00000000 r11:00000000
r12:         sp :00000000 lr :         pc :

cfsr = 0, shcsr = 0, hfsr = 0, dfsr = 0
```
## Set thermal thresholds

**Note:** There is no command to restore the default thresholds. They are
compiled into the EC firmware and only re-applied when the EC itself
reboots (e.g. after the system was powered off and disconnected from
power for a while). Check the current values with `--thermalget` before
changing them, so you can restore them manually.

Adjust the thresholds shown by `--thermalget`. The arguments are
`<sensor> <warn> [high [halt [fan_off [fan_max]]]]` in degrees Celsius,
in the same order as the `--thermalget` columns. Use `-1` to keep a
threshold and `0` to disable it. The tool prints the resulting
configuration:

```
# Lower the battery (sensor 2) high/halt thresholds to 45/55 degrees
> sudo framework_tool --thermalset 2 -1 45 55
sensor  warn  high  halt   fan_off fan_max   name
  0        -    88     98     40      75     local_f75397@4c
  1        -    88     98     40      78     cpu_f75303@4d
  2        -    45     55     40      50     battery_temp@b
  3        -    87     97     40      50     ddr_f75303@4d
  4        -   120    127    103     105     peci-temp
(all temps in degrees Celsius)

# Make the CPU sensor (sensor 1) spin the fan up at 45 and reach 100% at 70 degrees
> sudo framework_tool --thermalset 1 -1 -1 -1 45 70
```
