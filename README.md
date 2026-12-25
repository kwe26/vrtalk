# VRTalk

A small desktop window with a VRM avatar you can talk to, using Sarvam's APIs.

## Run

```powershell
cargo run --release
```

The avatar (`ume.vrm`) is built into the program, so anyone you give the `.exe` to gets the model too.
Click the round button at the top right, paste your Sarvam API key and press **Start talking**.
Setting `SARVAM_API_KEY` fills the field in for you. Paste with Ctrl+V or right-click.

## Using it

- Type in the floating bar, or press the mic, speak, and press stop (29 seconds at most).
- Settings: language (English, Hindi, Odia), voice, spoken replies, whether she starts chats.
- **Gestures, body and scene** are controlled only by her. Ask in words ("act shy", "kneel down",
  "let's go to the beach") or let her choose. The window is always light.
- **Wardrobe**: ask her to change colours or take accessories off, or do it in settings. Her main
  garment always stays on.
- Drag to turn her, scroll to zoom.

Models used: `sarvam-105b` (chat), `bulbul:v3` (speech), `saaras:v4` (speech to text).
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
