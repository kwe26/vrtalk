# VRTalk 0.1.0 - Talk with Ume

**Your desktop just came alive!** This is the first release of VRTalk: a small Windows window with Ume,
a 3D anime companion who talks with you, plays chess, remembers things, and can help on your PC when you
let her.

## Install

1. Download `VRTalk-Setup-0.1.0.msi` below and run it. It installs for your user only.
2. Open **VRTalk - Assistant from Ume** from the Start menu or desktop.
3. Click the round button at the top right, paste your [Sarvam](https://www.sarvam.ai/) API key and press
   **Start talking**.

The installer is not signed yet, so Windows may show "Windows protected your PC". Choose **More info**,
then **Run anyway**.

You need 64-bit Windows, an internet connection and your own Sarvam API key. Use is billed to your Sarvam
account.

## What Ume can do

- **Talk:** type or use the mic, in English, Hindi or Odia. She answers aloud and can start a chat herself.
- **Show how she feels:** 24 emotions with matching face, hands and voice, including a whisper for secrets.
- **Live in her own room:** a 3D study with a bed, books and a lamp, lit by the time of day. She can also
  go to the cherry blossoms, the meadow or the beach.
- **Change clothes:** trench coat, tracksuit, or top and skirt.
- **Play chess:** on a 3D board, choosing her own moves.
- **Remember:** notes, alarms, reminders and facts about you.
- **Look things up:** weather, web search and web pages.
- **Help on your PC:** with your permission she can see your screen, click, type and run commands, for
  example to explain an error or set something up.

## When she uses your screen

- She asks first, every time. A red sign shows while she has control, and **Esc** stops her.
- Actions she or the app judges high-risk wait for your approval. So do commands, except simple ones that
  only look something up. Other clicks and typing go ahead without asking.
- She can make mistakes, so keep an eye on what she does, and close anything private first.

## Your data

- Your API key is stored encrypted for your Windows account.
- Notes, alarms and memories are kept on your PC as plain text, in `%APPDATA%\vrtalk\data.json`.
- What you say or type, her memories, and screenshots taken while she uses your screen are sent to Sarvam.
- For weather without a city, your approximate location is looked up from your IP address with ipwho.is.
  Forecasts come from [Open-Meteo](https://open-meteo.com/).

## Known limits

- Alarms ring only while VRTalk is open. A missed one rings the next time you start it.
- Each voice recording can be up to 29 seconds.
- In chess, pawns always become queens, and games are not kept after closing the app.
- Whispering is a softer, slower version of her normal voice.
- Hair and clothes can clip in fast movements.
- The window has a fixed size.

Found a problem? [Open an issue](https://github.com/kwe26/vrtalk/issues) and include what you asked her and
what she did.
