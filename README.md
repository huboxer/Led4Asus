# Led4Asus

A small Windows app that controls the LEDs of ASUS motherboards, without Armoury Crate.

Unofficial: not made or supported by ASUS.

![The Led4Asus window with the Aurora effect and four saved mixes](docs/window.png)

- **26 live effects**, drawn by your PC. Change their colours, speed, size and direction, mirror
  them, or add a background. Movement stays smooth on short strips, such as a fan with 12 LEDs.
- **7 music effects** that adapt to your playback volume, plus **Screen colours** for the display
  you choose. These are experimental.
- **Your own mixes.** Save an effect with its colours and adjustments, and give it a name. They can also
  change by themselves, at set times or shuffled every few minutes.
- **17 built-in effects**, run by the motherboard itself. They use no CPU at all.
- Separate looks for the motherboard and for what is connected to its ARGB headers.
- All of this carries on after you close the window, through a tiny background program. It only runs
  while something needs it.

[Install](#install) · [Update](#update) · [How to use it](#how-to-use-it) ·
[If something doesn't work](#if-something-doesnt-work) ·
[What runs in the background](#what-runs-in-the-background) · [Remove it](#remove-led4asus)

## Will it work with my motherboard?

Only the **TUF GAMING B550M-PLUS** has been tested. Led4Asus looks for ASUS Aura USB controllers
(vendor `0B05`, products `1939`, `18F3`, `19AF`, `1AA6` and `1BED`), so other boards may work too, but
that is experimental. The guide on the first start offers a check that finds out what your lights
respond to.

It controls the lights on the motherboard and whatever is plugged into its ARGB headers. **It can't control
RGB memory (RAM)**, graphics cards, mice or keyboards, because those use different connections.

If something doesn't react, open Settings, choose **Copy board details** and put them in an
[issue](https://github.com/huboxer/Led4Asus/issues). They only describe the hardware.

## Install

1. Remove Armoury Crate, or at least close it ([why and how](#remove-armoury-crate)).
2. Download the zip from the [latest release](https://github.com/huboxer/Led4Asus/releases/latest) and
   unpack it in a folder where it can stay. There is no installer, but there is an uninstaller.
3. Open `Led4Asus.exe` and follow the short guide.

The programs aren't signed, so Windows may show a blue warning the first time. If you trust them, choose
**More info**, then **Run anyway**.

## Update

There are no automatic updates, because Led4Asus never connects to the internet. The version you have is
at the bottom of **Settings**.

1. Close the Led4Asus window.
2. Download the zip from the [latest release](https://github.com/huboxer/Led4Asus/releases/latest) and
   unpack it in a **new** folder where it can stay, not over the old one.
3. Open the new `Led4Asus.exe`. Your settings are still there, and the startup entry now points to the
   new folder.
4. Delete the old folder.

Don't run the uninstaller to update. It would delete your settings too.

<details>
<summary>Why not over the old folder?</summary>

With a live effect, a small program keeps running after you close the window, and Windows doesn't
replace the files of a running program. If you do want to keep the same folder, close the window and run
this in PowerShell in that folder first. Then unpack the new files over the old ones.

```powershell
.\Led4Asus-live.exe --stop
```

</details>

## How to use it

Click an effect and your lights change. There is no save button, because your choice is kept.

- **All lights, Motherboard, Components:** use one effect for everything, or a different one for the
  motherboard and for what is on its ARGB headers.
- **Colours, speed and more** are at the left, or under **Customize** in a narrow window. Every live
  effect remembers its own adjustments.
- **Settings**, at the top right, has the number of LEDs, the smoothness and what happens when you close
  the window or the PC sleeps. Set the number of LEDs once, or movement won't reach the end of the strip.

### Mixes, schedule and shuffle

![A schedule that changes between three mixes](docs/mixes.png)

1. Set up an effect the way you like it and choose **Save this mix**. Give it a name if you want.
2. Click a mix to bring it back.
3. Under **Change by itself**, choose **By time** to show a mix, or no lights, from a certain time of day.
   Or choose **Shuffle** to change every 1, 5, 10, 30 or 60 minutes.

If you pick something else in between, it stays until the next change. A mix that changes by itself
goes to all the lights.

### Music and screen (experimental)

Music effects automatically adjust to the volume of whatever your PC plays. Give the lights about
a second to catch up if you turn the volume down. Beats still stand out and very faint noise
is ignored. The brightness slider sets how bright the lights can get.

- **Beat pulse** flashes with the drums. **Sound waves** sends each beat along the strip.
- **Equalizer** spreads low to high notes across the lights. **Sound meter** fills more of the strip
  as the music gets louder.
- **Bass bloom** swells in the centre and sends a ripple to both ends with each kick.
- **Stardust** makes high notes sparkle over a soft glow from lower notes.
- **Duet** sends two spotlights past each other. Bass lights one and treble lights the other.

**Screen colours** matches one display from left to right. Under **Display**, leave **Auto** on to
follow your main display, or pick a specific screen by number and resolution. The choice applies
to both zones and stays in effect when the window closes. If the selected display disconnects,
the effect goes dark until it returns or you choose another display.

These pass the automatic tests, but haven't been confirmed on a real PC yet. I'd love to hear how they
work on yours.

## If something doesn't work

| Problem | Try this |
|---|---|
| The lights don't react | Close Armoury Crate and other RGB programs. Then run **Settings > Check my lights**. |
| Movement stops halfway along a strip | Set the right number of LEDs in **Settings**. |
| Music effects stay dim | Check that the sound comes from the default device in Windows. Programs that take the device for themselves (exclusive mode) can't be followed. |
| Screen colours are black in a film | Many streaming services block reading protected films. Led4Asus can't change that. |
| A game feels less smooth | Set screen colours to **Pause**, or pick another effect while you play. |
| Live effects are gone after a restart | Turn on **Settings > Power & startup > Keep live effects on close**. If you moved the folder, open Led4Asus once. |

For music and screen effects, this shows what works and what it costs. Run it in PowerShell in the
app's folder:

```powershell
.\Led4Asus-cli.exe check-senses
```

Still stuck? [Open an issue](https://github.com/huboxer/Led4Asus/issues) with your motherboard, your
Windows version and what you saw.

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

**With only a built-in effect: nothing.** The motherboard's own chip draws it and remembers it, also after a
restart. There is no background program and no startup entry.

**With a live effect, or mixes that change by themselves: one small program.** The PC has to draw every
frame or watch the clock, so something has to run.

- While the window is open, the window draws the lights.
- When you close it, it starts `Led4Asus-live.exe`, which carries on from the same point in the
  animation. When you open the window again, that program stops.
- It has no window and no tray icon, but you can see it in Task Manager. It runs at low priority. On my
  PC a live effect used 0.36% of one core and 0.7 MB of memory. Music and screen effects use a bit more.
- It starts when you sign in to Windows. Until then, the motherboard shows the last built-in effect it
  saved.

**Music and screen effects** need to know what your PC is playing or showing. Led4Asus only reads that
while such an effect is on. It turns it into a few numbers or colours right away, and never records,
saves or sends anything. It never uses the microphone.

- **Games:** while a game fills your main or chosen display, screen colours pause and give the screen back to
  Windows, because reading it can turn G-Sync or FreeSync off. The lights keep their last colours. You
  can choose **Follow** instead. Films in a browser or video player are still followed.
- It looks at 18 thin lines of the picture about 15 times a second, never at the whole picture.
- After 20 seconds of silence it stops listening, so that your PC can go to sleep.

**If your mixes change by themselves**, the program stays, but between two built-in effects it only
checks the clock once a minute. Those changes aren't saved in the motherboard, to spare its memory.

Turn off **Settings > Power & startup > Keep live effects on close** if you don't want this. Live effects
and automatic changes then end with the window. The startup entry is removed as soon as nothing needs
it.

These are all the places it uses. It doesn't need administrator rights, install any drivers or services,
or connect to the internet.

| What | Where |
|---|---|
| The programs | The folder you unpacked |
| Settings | `%APPDATA%\Led4Asus` |
| Startup entry, only while something needs it | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `Led4Asus` |
| The last built-in effect | The motherboard's own memory |

If you move the folder, open Led4Asus once from the new place. That corrects the startup entry.

## Remove Led4Asus

Open **Settings** and choose **Remove...** at the bottom, or run `Led4Asus-uninstall.exe` in the app's
folder. It asks once, and then:

- closes the window and stops the background program
- gives your lights back to the motherboard, which shows its last built-in effect
- deletes your settings and the startup entry
- deletes the programs, itself included, and the folder if it is empty and its name starts with
  `Led4Asus`

It only deletes its own files. Anything else in the folder stays.

If you want the lights to stay off afterwards, turn them off in Led4Asus first.

<details>
<summary>If you have version 0.6.0, or already deleted the programs</summary>

This line in PowerShell removes the settings and the startup entry. Then delete the folder yourself, if
it is still there.

```powershell
Stop-Process -Name 'Led4Asus','Led4Asus-live' -Force -ErrorAction SilentlyContinue; Remove-Item "$env:APPDATA\Led4Asus" -Recurse -Force -ErrorAction SilentlyContinue; Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' 'Led4Asus' -ErrorAction SilentlyContinue
```

</details>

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
| `Led4Asus-live` | Draws live effects and changes mixes while the window is closed |
| `Led4Asus-cli` | Controls the built-in effects from a terminal. `check-senses` tests sound and screen |
| `Led4Asus-uninstall` | Removes the app and everything it stored. `--yes` skips the question |

To add an effect, start with the rules at the top of `src/effects.rs`. Its icon goes in
`src/bin/led4asus/marks.rs`. Music and screen are read in `src/senses.rs`.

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
