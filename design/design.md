# Beside design

Status: draft, 2026-12-27. Not yet approved.

## Why

Use an Android phone from a Windows PC the way an iPhone works with a Mac: wireless, dependable, and without picking the phone up. KDE Connect was tried and was not reliable enough.

## Goals

- One Windows EXE and one Android APK. Pair once, then connect automatically on the same Wi-Fi.
- Copy on the phone and paste on Windows with no extra tap, and the reverse.
- Open the phone's apps on the PC while the phone stays locked and its screen stays dark.
- One window: phone screen, app list, Back and Home together.
- Smooth over ordinary 2.4 GHz Wi-Fi. USB smoothness is the target.
- Later: texts, and answering calls on the PC with its microphone and speakers.
- Open source. Apache 2.0, like the scrcpy server.

## Not goals

- No account, server or database. No use across different networks.
- Identical behaviour on every phone. Full access needs Android 11 or newer.

## Must not happen

- Unreliable reconnecting.
- The phone's real screen waking up when the PC is used.
- An unapproved PC getting access.

## Approaches considered

| Approach | Trade-off |
|---|---|
| A. Normal Android permissions | Simple setup, but needs a tap to send copied text and approval for each screen session. Cannot open a locked phone. |
| B. Full access through Wireless debugging | Does what is wanted, but needs one-time setup. |
| **C. Both, with full access optional (chosen)** | Works on more phones; more to build. |

## What the tests on a Pixel 7 (Android 17) showed

| Question | Result |
|---|---|
| Copy a Reel link on the phone, paste on Windows | Works (confirmed by the user) |
| Mirror the main screen while locked | Rejected: PIN screen did not show, and the phone's screen was shared and stayed on |
| Open apps on a separate virtual screen | Works while the phone stays locked and dozing, with no PIN |
| Android's own home screen on that virtual screen | Shows only wallpaper, so we need our own app list |
| Normal Home key on the virtual screen | Wakes the real phone screen, so never send it |
| Virtual screen left idle | Falls asleep unless kept active |
| Direct Wi-Fi link while also on home Wi-Fi | Slower than the router on this laptop. Not used |
| USB compared with Wi-Fi | About 55 fps and 7 dropped frames per run on USB; about 41 fps and 75-106 dropped on Wi-Fi |
| Sending tiny packets every 5 ms to keep Wi-Fi awake | Typical delay about 50 ms down to 3 ms; dropped frames about 67 down to 19 |

The likely cause of the lag is the laptop's Wi-Fi power saving on battery. This has not been confirmed on charger power.

## Design

- **Windows app (Rust):** one window containing the phone screen, a searchable app list, Back and Home.
- **Phone screen:** use the open-source scrcpy server (Apache 2.0) on the phone and write our own Windows client for it. Include its licence notice.
- **Keeping Wi-Fi awake:** send small packets only while the phone screen is open.
- **Home:** return to our app list instead of sending Android's Home key.
- **Android app (Kotlin):** pairing, guided Wireless debugging setup, notifications, files, and sharing for phones without full access.
- **Security:** only approved PCs, encrypted connections, one-tap removal, and Windows Hello before opening the phone, because apps open without the phone's PIN.

## Look and movement

- Shapes behave like drops: two circles and a neck that joins them. The icon, tabs, switches and progress lines all use this.
- Everything that moves uses one of three springs: quick for what answers a touch, trailing for larger things, and one without any bounce for colours and fading. `windows/src/motion.rs` and the phone's `Spring.java` have the same numbers.
- Tabs and choices move like water: a small drop leaves the big one, the neck breaks, and the rest follows and melts in. The two drops always hold the same amount. See `windows/src/water.rs` and the phone's `Water.java`.
- On the phone, swiping sideways goes through a page's own choices first (All, Sending, Done; Kinds, Apps), then to the next tab.
- A spring is calculated exactly, so it looks the same at 60 and 120 frames per second. A new movement takes over the speed of the one before it.
- Nothing jumps: rows glide when others come or go, and what leaves goes faster than what comes.
- Drawing stops once everything is still. Both apps follow the system's setting for animations.
- This follows [Material 3](https://m3.material.io/styles/motion/overview), Apple's [Designing Fluid Interfaces](https://developer.apple.com/videos/play/wwdc2018/803/) and Microsoft's [timing and easing](https://learn.microsoft.com/en-us/windows/apps/design/motion/timing-and-easing).
- A hidden or minimized Windows window draws nothing. Windows does not deliver redraws to it, so animations would otherwise use a whole processor core.
- PC tabs: Apps, Files, Notifications, Settings. Phone tabs: Send, Activity, Notifications, Settings.
- The history of notifications is kept for 30 days, at most 500, in a file encrypted for the Windows user (DPAPI). Forgetting the phone deletes it. Clearing one on either device clears it on both.
- A call is followed through its notification. Answer, Decline and End press that app's own button; for normal calls, Android's call keys are the fallback. The sound of the call stays on the phone.
- The phone keeps its sound unless the user turns on "Play sound on this PC", and then only while an app is open there.
- Either device can disconnect. The PC forgets that when Beside is started again; the phone remembers it until Connect is pressed there.
- A new phone connects by scanning a QR code with Android's own scanner in Wireless debugging. Apps cannot open that scanner or pair by themselves. Typing the six digits stays possible.
- Forgetting clears what both apps know. The PC tells the phone through an Android broadcast that only adb may send, which also starts the app, and waits for its answer. A device that was away finds out when it comes back: a phone that knows no PC says so in its greeting. adb keeps its key, which other tools share, so the PC notes the forgotten phone and leaves it alone until it is paired again.
- "Pause while I use my phone" is off at first. In use means unlocked with the phone's own screen on.
- Android sends protected apps, such as Authenticator, as a black picture. Beside explains that instead of showing black. It does not try to get around it.
- An emulator is used only when `ANDROID_SERIAL` names it.

## Calls on the PC: what is known

| Route | What others report |
|---|---|
| Bluetooth hands-free through Windows (`PhoneLineTransportDevice`) | Works in one packaged app on Windows 10. On Windows 11 build 26300, which the user has, registering [fails without an error](https://learn.microsoft.com/en-us/answers/questions/6041632/phonelinetransportdevice-registerapp-has-no-effect) |
| Call sound through adb (`getCallUplinkInjectionAudioTrack`) | Hearing the caller [worked on a Galaxy A56](https://github.com/ttabouch12/simbridge/issues/30). Nobody has shown that the caller hears the PC without root |

Neither has been tried on the Pixel 7. That needs a test during a real call, before building anything.

## Build order

1. Windows app: connect to an already paired phone, show the app list and open apps in one window.
2. Clipboard both ways, keeping Wi-Fi awake, and automatic reconnecting.
3. Android app: QR pairing and guided setup, then Windows Hello.
4. File transfer and notifications.
5. Texts and call alerts, then installers.

## Not tested yet

- The phone locked for a long time.
- Wi-Fi dropping and returning.
- The phone restarting. It will need one manual unlock, and Wireless debugging may need turning on again.
- Phones other than the Pixel 7.
- Banking and other protected apps on the virtual screen.
