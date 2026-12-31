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

Close Armoury Crate first, because two programs can't control the lights at the same time. Keep
`Led4Asus.exe` and `Led4Asus-live.exe` together in one folder and start `Led4Asus.exe`. There is no
installer.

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
