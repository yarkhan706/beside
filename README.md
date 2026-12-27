# Beside

Use your Android phone from Windows, over your own Wi-Fi. No account, server or database.

[See the page and the video](https://yarkhan706.github.io/beside/)

**Early version.** The Windows app and the Android app have only been run with a Pixel 7 and an Android 17 emulator.

## What it does now

- Opens the phone's apps in one window while the phone stays locked
- Copies text, pictures and screenshots between the phone and the PC, right after you copy them
- Keeps what a password manager marks as private on the PC. You can turn off sending copies right away in Settings
- Plays the phone's sound on the PC if you turn that on; otherwise it stays on the phone
- Shows both devices by model, and disconnects from either one
- Forgets the other device from either one, so that someone else can start with Beside
- Can pause while you use the phone itself (off at first, in Settings)
- Says so when an app hides its screen from the PC, as Authenticator does
- Shows the phone's notifications in their own tab and as pop-ups; you choose the kinds and apps on the phone
- Keeps a history of notifications for 30 days, encrypted for your Windows account
- Answers, declines and ends calls from the PC; you still talk on the phone
- Clears a notification on both devices when you clear it on one
- Sends files and text both ways; the phone's Share menu has Beside, and shows the progress
- Keeps running near the Windows clock when its window is closed, and reconnects by itself
- Tells you when a newer version is out. For that it asks GitHub once a day, which you can turn off in Settings
- Light and dark look, and an app lock using Windows Hello

## Download

Get the Android app and the Windows installer from the [latest release](https://github.com/yarkhan706/beside/releases/latest).

## Run it

1. Install both apps and open Beside on the PC. If you built it, start `windows\target\release\beside.exe`.
2. Scan the QR code it shows, using Android's scanner: Developer options, Wireless debugging, Pair device with QR code. A phone that adb already knows connects by itself.

Beside needs `adb.exe`, next to it, in a `platform-tools` folder next to it, or from the Android SDK (`ANDROID_HOME`).
If you built it, the phone app is `phone\build\beside.apk`. Files and notifications need it.

Start Beside with `--stats` to print video speed.

## Build it

Needs Rust (`x86_64-pc-windows-gnu`) and the Android NDK. For the phone app, run `phone\build.ps1`. For Windows, in the `windows` folder:

```powershell
.\build.ps1 build --release
.\build.ps1 test --release
```

To sign the phone app for other people, run `phone\make-key.ps1` once and then `phone\release.ps1`.

For the Windows installer, run `installer\build.ps1`. It needs [Inno Setup](https://jrsoftware.org/isinfo.php).

The phone's unit tests run on the PC: `phone\test.ps1`, after building.

## Credits

Beside includes the [scrcpy](https://github.com/Genymobile/scrcpy) 5.2 server, which runs on the phone. It is licensed under Apache 2.0; see `windows/assets/scrcpy-LICENSE.txt`.

## License

[Apache 2.0](LICENSE). See [NOTICE](NOTICE) for the parts made by others.

See [design/design.md](design/design.md) for the design and what has been tested.
