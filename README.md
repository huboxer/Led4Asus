# Led4Asus

A small Windows app that controls the LEDs of ASUS motherboards, without Armoury Crate.

Unofficial: not made or supported by ASUS.

![The Led4Asus window with the Aurora effect](docs/window.png)

- **26 live effects**, drawn by your PC. Change their colours, speed, size and direction, mirror
  them, or add a background. Movement stays smooth on short strips, such as a fan with 12 LEDs.
- **17 built-in effects**, run by the motherboard itself. They use no CPU at all.
- Separate looks for the motherboard and for what is connected to its ARGB headers.
- Live effects carry on after you close the window, through a tiny background program. It only runs
  while a live effect is on.

## Will it work with my motherboard?

Only the **TUF GAMING B550M-PLUS** has been tested. Led4Asus looks for ASUS Aura USB controllers
(vendor `0B05`, products `1939`, `18F3`, `19AF`, `1AA6` and `1BED`), so other boards may work too, but
that is experimental. The guide on the first start offers a check that finds out what your lights
respond to.

If something doesn't react, open Settings, choose **Copy board details** and put them in an issue. They
only describe the hardware.

## Install

1. Remove Armoury Crate, or at least close it ([why and how](#remove-armoury-crate)).
2. Download the zip from the [latest release](https://github.com/huboxer/Led4Asus/releases/latest) and
   unpack it in a folder where it can stay. There is no installer.
3. Open `Led4Asus.exe` and follow the short guide.

The programs aren't signed, so Windows may show a blue warning the first time. If you trust them, choose
**More info**, then **Run anyway**.

## Remove Armoury Crate

I recommend it. Two programs can't control the same lights at once, and Armoury Crate also keeps
services running in the background.

**First, check that you don't need it for anything else.** Led4Asus only controls the lights on the
motherboard and on its headers. It doesn't do fan curves, driver updates, or the lights of your
graphics card, memory, mouse or keyboard. On an ASUS laptop, keep Armoury Crate: many of the laptop's
own functions depend on it, and Led4Asus isn't made for laptops.

1. In the BIOS, look for **Tool > ASUS Armoury Crate** and set it to **Disabled**. Otherwise the
   motherboard keeps offering to install it again. The name can differ between boards.
2. Use the official **Armoury Crate Uninstall Tool**, not the normal Windows uninstall, because
   Armoury Crate is made of several parts. ([ASUS instructions](https://www.asus.com/support/faq/1041654/))
3. Restart the PC. If something is left, ASUS says to run the tool a second time.

## What runs in the background

For everyone who, like me, needs to know exactly what is running on their PC.

**With a built-in effect: nothing.** The motherboard's own chip draws it and remembers it, also after a
restart. There is no background program and no startup entry.

**With a live effect: one small program.** The PC has to draw every frame, so something has to run.

- While the window is open, the window draws the lights.
- When you close it, it starts `Led4Asus-live.exe`, which carries on from the same point in the
  animation. When you open the window again, that program stops.
- It has no window and no tray icon, but you can see it in Task Manager. It runs at low priority. On my
  PC it used 0.36% of one core and 0.7 MB of memory.
- It starts when you sign in to Windows. Until then, the motherboard shows the last built-in effect it
  saved.

Turn off **Settings > Power & startup > Keep live effects on close** if you don't want this. Live effects
then end with the window. Choosing a built-in effect or turning the lights off also removes the startup
entry.

These are all the places it uses. It doesn't need administrator rights, install any drivers or services,
or connect to the internet.

| What | Where |
|---|---|
| The programs | The folder you unpacked |
| Settings | `%APPDATA%\Led4Asus` |
| Startup entry, only with a live effect | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `Led4Asus` |
| The last built-in effect | The motherboard's own memory |

If you move the folder, open Led4Asus once from the new place. That corrects the startup entry.

## Remove Led4Asus

1. Choose the built-in effect you want to keep, or turn the lights off. The motherboard remembers it.
   This also stops the background program and removes the startup entry.
2. Give it a few seconds to save, then close the window.
3. Delete the folder with the programs, and `%APPDATA%\Led4Asus` for the settings.

If you have already deleted the programs, this line in PowerShell removes the rest:

```powershell
Stop-Process -Name 'Led4Asus','Led4Asus-live' -Force -ErrorAction SilentlyContinue; Remove-Item "$env:APPDATA\Led4Asus" -Recurse -Force -ErrorAction SilentlyContinue; Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' 'Led4Asus' -ErrorAction SilentlyContinue
```

## Build

You need [Rust](https://rustup.rs). On Windows:

```sh
cargo build --release
```

From Linux or WSL, with [cargo-xwin](https://github.com/rust-cross/cargo-xwin):

```sh
cargo xwin build --release --target x86_64-pc-windows-msvc
```

`Led4Asus --demo` opens the window with a simulated motherboard, also on Linux. Run the tests with
`cargo test`.

| Program | What it does |
|---|---|
| `Led4Asus` | The window |
| `Led4Asus-live` | Draws live effects while the window is closed |
| `Led4Asus-cli` | Controls the built-in effects from a terminal |

To add an effect, start with the rules at the top of `src/effects.rs`. Its icon goes in
`src/bin/led4asus/marks.rs`.

## Support

If you like Led4Asus, you can buy me a coffee:

[![Buy me a coffee](https://img.shields.io/badge/Buy%20me%20a%20coffee-huboxer-FFDD00?logo=buymeacoffee&logoColor=black)](https://buymeacoffee.com/huboxer)

## Licence

I made Led4Asus for my own PC and I'm sharing it in case it helps someone else. You're welcome to use
it, learn from it, change it and share your own version. Please just don't sell it or use it to make
money, and keep my name and the licence with it.

It's a hobby project, tested on one motherboard. I try to be careful, but I can't promise that it works
on yours, and you use it at your own risk.

The exact terms are the [PolyForm Noncommercial License 1.0.0](LICENSE.md). To be honest about the
label: because of the no-selling rule, this isn't "open source" in the strict sense, even though all the
code is here to read. If you'd like to do something the licence doesn't allow, open an issue and ask.

## Fonts

DM Sans and Newsreader, cut down to the characters the app uses. Their licences are in
`assets/fonts`.
