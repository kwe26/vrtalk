<p align="center">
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

## Run

```powershell
cargo run --release
```

The three outfit models (`ume.vrm`, `ume_cloth2.vrm`, `ume_cloth3.vrm`) are built into the program, so
anyone you give the `.exe` to gets them too.
The first time, click the round button at the top right, paste your Sarvam API key and press
**Start talking**. The key is saved encrypted for your Windows account, and she connects by herself
from then on. **Change key** deletes it. The window has a fixed size.

## Using it

- Type in the floating bar, or press the mic, speak, and press stop (29 seconds at most). The spoken
  language is detected, whichever language she is set to answer in.
- Her words appear on screen only after she has finished saying them.
- Settings: language (English, Hindi, Odia), spoken replies, whether she starts chats.
- **Voice**: always Ritu. English and Hindi use `bulbul:v4-flash`; v4 Flash has no Ritu for Odia, so
  Odia uses `bulbul:v3`.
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
- **Emotions**: 23 of them, from laughing and wink to pout, sleepy and determined.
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
