<p align="center">
  <img src="screenshots/titlebar.png" width="100%" alt="VRTalk - Talk with Ume">
  <img src="screenshots/headerimg.png" width="100%" alt="VRTalk: the avatar in a trench coat by a lake at sunset">
</p>

# VRTalk

A small desktop window with a VRM avatar you can talk to, using Sarvam's APIs.

## Screenshots

<table>
<tr>
<td align="center"><img src="screenshots/study.png" width="240" alt="The study room"><br>The study room</td>
<td align="center"><img src="screenshots/reading.png" width="240" alt="Reading on her bed"><br>Reading on her bed</td>
<td align="center"><img src="screenshots/chess.png?v=9" width="240" alt="Playing chess"><br>Playing chess</td>
</tr>
<tr>
<td align="center"><img src="screenshots/thinking.png?v=9" width="240" alt="Thinking about her move"><br>Thinking about her move</td>
<td align="center"><img src="screenshots/expressions.png" width="240" alt="Up close"><br>Up close</td>
<td align="center"><img src="screenshots/sakura.png" width="240" alt="Outdoors, in another outfit"><br>Outdoors, in another outfit</td>
</tr>
<tr>
<td align="center"><img src="screenshots/settings.png" width="240" alt="Settings"><br>Settings</td>
<td align="center"><img src="screenshots/beach.png" width="240" alt="At the beach"><br>At the beach</td>
<td align="center"><img src="screenshots/night.png" width="240" alt="Lamp off at night"><br>Lamp off at night</td>
</tr>
</table>

## Documents

Tell her "I have a PDF" and she asks what to do with it. Say it straight away ("extract the text", "translate
this bill into Odia") and she only asks what is missing: **camera or upload**. Typing, speaking and the
buttons on the card all work, on Windows and Android.

| | |
|---|---|
| **Parse** | Turns a PDF or photo into clean text with tables. Saves as Markdown. |
| **Extract** | Finds the details you name, or the main ones. Saves as JSON. |
| **Split** | Separates one file into the documents inside it. Saves as a ZIP of PDFs. |
| **Classify** | Tells what kind of document it is, from usual kinds or your own. |
| **Translate** | Into any of her 11 languages, keeping the layout. Saves as PDF or Word. |

- PDF, JPG, PNG, TIFF and Word (.docx), up to 95 MB and 500 pages. TIFF cannot be translated.
- Photograph several pages one after another; they become one document.
- When it is done you can ask her about it, or press *Do more with it*.
- The document goes to Sarvam's document service, which charges your credits per page (translation by length). The free trial reads 20 pages an hour, PDFs and photos only.

## Screen help

Just ask her to do or look at something on your computer ("open Notepad and write my list", "what
is this error?"). She asks **Can I use your screen?**; answer with the button or a plain "yes". The
window then shrinks into the bottom right corner with a red dot, "Ume is using your screen", and
shows her at her computer. She carries on the same conversation, and remembers it afterwards.

- She can set things up with PowerShell commands. Only plain look-ups (a `--version`, `winget search`)
  run by themselves; every other command is shown to you in full and waits for **Allow**. Commands
  are not run as administrator, and you have to answer any Windows prompt yourself.
- She clicks buttons, fields and links by name where Windows lists them, and otherwise by position.
- Low and medium risk actions go ahead by themselves. High risk ones (deleting, sending, buying,
  installing, running commands and the like) ask first. The model judges the risk, and the app also
  asks for controls named Delete, Send, Pay and similar. **Ask before every action** asks for all.
- **Esc** or **Stop** ends it at once.
- **Live voice** keeps the microphone open and sends each sentence after a short pause. It does not
  listen while she is speaking.
- Her own window is left out of her screenshots only. Screen recorders see it, though it may blink
  in a recording at the moment she looks.
- Screenshots of your main monitor (never her own window), and the names of the controls on it, go
  to Sarvam's `deepseekv4.1-flash-1214` and are not saved. Close anything private first.
- She can make mistakes or misjudge a risk, and text on screen could try to mislead her. Keep an eye
  on her.
- Windows does not let her type into programs running as administrator.

## Web

Ask about news or anything current and she searches the web (through Bing) and reads pages, in chat
or during screen help. Your search words go to Bing, and the pages she reads see your IP address. She
cannot read addresses on this PC or your local network.

## Run

```powershell
cargo run --release
```

The outfit models (`ume.vrm`, `ume_cloth2.vrm`, `ume_cloth3.vrm`) are built into the program, so
anyone you give the `.exe` to gets them too. If `ume_simple_outfit.vrm` is in the same folder when you
build, it is included as a fourth outfit, "Simple outfit".
The first time, a setup window opens. It asks for your Sarvam API key (or the free trial, in installer
builds) your name and your language, and shows a few tips. The key is saved encrypted for your Windows account,
and she connects by herself from then on. In settings, **Change key** deletes it and **Open setup
again** brings the setup back. The main window has a fixed size.

## Build the installer

```powershell
powershell -ExecutionPolicy Bypass -File installer/build.ps1
```

This makes `dist/VRTalk-Setup-<version>.msi`, which installs **VRTalk - Assistant from Ume** with Start
menu and desktop shortcuts, for the current user and without administrator rights. It needs WiX 5; the
two commands to install it are at the top of [the script](installer/build.ps1). The icon is a picture
of Ume herself, made by [make_art.py](installer/make_art.py).

### Free trial in installer builds

If `installer/trial.key` exists (git ignores it), the installer build offers a free trial of 100
typed messages an hour. Voice, her replies, chess and her steps on the screen are not counted. Builds made with `cargo` directly have no trial.

## Using it

- Type in the floating bar, or press the mic, speak, and press stop (29 seconds at most). The spoken
  language is detected, whichever language she is set to answer in.
- Her words appear on screen only after she has finished saying them.
- Settings: language, spoken replies, whether she starts chats.
- **Languages**: English, Hindi, Bengali, Gujarati, Kannada, Malayalam, Marathi, Odia, Punjabi, Tamil
  and Telugu. The buttons and settings are in English.
- **Voice**: always Ritu on `bulbul:v4-flash`, in every language. If Sarvam refuses that for one other
  than English or Hindi, her `bulbul:v3` voice is used instead.
- **Chess**: ask to play, or use settings. Click your white piece, then a marked square. She picks
  her own moves from the legal ones; if she answers in a way the app cannot read
  three times, press **Ask her to move**. The square a click would choose is lit. Your pawns always promote to queens. Games are not kept after closing the app.
  After your move the camera turns to her face while she thinks and answers, then returns to the
  board; click to go back sooner.
- **Gestures, body and scene** are controlled only by her. Ask in words ("act shy", "kneel down",
  "let's go to the beach") or let her choose. The window is always light.
- **Study room** (the default): 3D bookshelves, window, lamp, clock and bed. Only she can switch the
  lamp, draw the curtains, sit on the bed or read there. After three quiet minutes she goes to sit
  or read by herself, without sending anything.
- **Camera**: only she moves it. Ask her to "come closer" or "reset the view".
- **Notes and alarms**: "note that I need milk", "wake me at 7", "remind me in 20 minutes". Alarms
  ring only while the app is open; a missed one rings at the next start.
- **Memory**: she remembers facts you tell her and older talk is summarised. Settings lists notes,
  alarms and facts so you can delete them. They are stored as plain text in
  `%APPDATA%\vrtalk\data.json`, and are sent to Sarvam with your messages.
- **Voice styles**: speed and liveliness follow her emotion, with a clearer delivery for weather.
- **Outfits**: trench coat, tracksuit, or top and skirt. Ask her, let her choose, or pick in settings.
  Plain shorts are painted onto the body so no pose can show underwear.
- **Lighting**: follows the clock, from dawn to sun patches on the floor, orange dusk and moonlight.
  The lamp and window light her more as she gets nearer.
- **Emotions**: 24 of them, from laughing and wink to pout, sleepy and determined. For a secret she
  leans in and whispers behind her hand, more quietly, and the camera comes close.
- **Weather**: ask "what's the weather?" or name a city. Without a city, your approximate location is
  looked up from your IP address with ipwho.is; forecasts come from
  [Open-Meteo](https://open-meteo.com/) (free for non-commercial use). Nothing is looked up unless
  you have just said something.

Models used: `sarvam-105b` (chat), `bulbul:v4-flash` / `bulbul:v3` (speech), `saaras:v4` (speech to text).
They are billed to your Sarvam account. "Let her start chats" makes at most two unprompted
messages in a row after 90 seconds of quiet.

## Limits

- Hair, coat and sleeves swing using the model's spring bones; they can still clip in fast moves.
- MToon shading is approximated and outlines are not drawn.
- Gestures and body poses were tuned on `ume.vrm`; hands or clothes may clip on other models.

## Checks

```powershell
cargo test
```

## Android (test version)

Ume with typed chat, voice, all outfits, chess, notes and memory, for phones with Android 9 or newer (64-bit ARM).
Alarms also ring while the app is closed, if you allow notifications. It has no free trial, so it needs your own
Sarvam key. The button at the top right opens outfits, light, chess and the other settings.

Touch her and she reacts: pat her head, poke her cheek, give her hand a high five, tickle her feet. She says something
about it at most every eight seconds, which uses your Sarvam key like any other reply.

Pinch to zoom in on her or the chess board, drag to move the picture, and double-tap (or pinch back) to see all again.

**Screen help** (Android 11 or newer): ask her to do something on your phone and answer yes. The first time, Android
has you turn on *Ume: help on the screen* in its accessibility settings. If that is greyed out, open Android's App info
for VRTalk, tap the three dots and choose *Allow restricted settings*.

- A bar at the top says "Ume is using your screen", with **Stop**. Turning the screen off also stops her.
- She taps, swipes, types and opens apps. Risky steps (sending, calling, paying, deleting and the like) wait for
  **Allow** or a spoken "yes", and so does every touch in Android's permission and install screens. Opening, searching,
  playing and easily undone changes go ahead by themselves. *Ask before every step* in the settings asks for everything.
- **Live voice**: while she works the microphone stays open (Android shows a notification) and each sentence goes to
  Sarvam. It closes while she speaks or anything else plays; tap **Talk** to speak anyway, or **Mic on** to turn it off.
- Pictures of the screen, and the names of its buttons and text on them, go to Sarvam and are not saved. Password boxes
  are not read or filled in. Protected screens, such as many banking apps, come out black in the pictures, but the names
  of their buttons may still be read, so close anything private first.
- She can make mistakes or misjudge a risk. Keep an eye on her.

Building it needs the Android SDK (platform 35, build-tools 35.0.0, an NDK), JDK 17 and
`rustup target add aarch64-linux-android`:

```powershell
powershell -ExecutionPolicy Bypass -File android/build.ps1
```

The result is `dist/VRTalk-<version>.apk`.
