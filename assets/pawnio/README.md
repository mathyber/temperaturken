# PawnIO modules

Signed, unmodified binary modules from [namazso/PawnIO.Modules](https://github.com/namazso/PawnIO.Modules),
release 0.2.12. They are licensed under LGPL-2.1-or-later (see `COPYING.LGPL-2.1`); the source code is in the
repository above.

| File | Purpose in Temperaturken |
|---|---|
| `IntelMSR.bin` | reading thermal MSRs on Intel CPUs |
| `AMDFamily17.bin` | reading SMN thermal registers on AMD Zen (families 17h–1Ah) |

The modules run in the [PawnIO](https://pawnio.eu) driver.

`PawnIO_setup.exe` is the official signed PawnIO 2.2.0 installer from
[namazso/PawnIO.Setup](https://github.com/namazso/PawnIO.Setup/releases), bundled unmodified so the user can install
the driver from within Temperaturken (the same approach LibreHardwareMonitor takes).
