# VRTalk 0.1.3 - Documents and 11 languages

**Give Ume a document, on Windows and Android.** Take a photo or upload a PDF, picture or Word file, and she can:

- **Parse** it into clean text, **Extract** the details you name, **Split** one file into its documents,
  **Classify** what it is, or **Translate** it with its layout kept.
- **She asks only what you have not said.** "I have a PDF" gets the five choices; "extract the text" goes
  straight to camera or upload.
- Then ask her about it, copy the result or save it.

Documents go to Sarvam and use your credits per page. The free trial reads 20 pages an hour.

**Eight new languages, on Windows and Android:** Bengali, Gujarati, Kannada, Malayalam, Marathi, Punjabi,
Tamil and Telugu join English, Hindi and Odia.

- **The same voice in every language:** always Ritu, on Bulbul v4 Flash.
- **Speak or type in any of them.** Pick the one Ume answers in during the setup or in settings.
- **"Can I use your screen?"** and your spoken "yes" work in every language too.

The buttons and settings are still in English. Do you speak one of these languages and notice something odd?
Please [tell us](https://github.com/kwe26/vrtalk/issues).

To update, run `VRTalk-Setup-0.1.3.msi` on Windows, or open `VRTalk-0.1.3.apk` on Android. Your key, notes
and memories are kept.

---

# VRTalk 0.1.2 - Ume on your phone

**New: an Android app.** Ume with typed chat, voice, all four outfits, chess, notes, alarms and memory, for
phones with Android 9 or newer (64-bit ARM).

- **Touch her:** pat her head, poke her cheek, give her a high five or tickle her feet, and she reacts.
- **Pinch to zoom** in on her or the chess board. Drag to move, and pinch back to see everything again.
- **Help on your phone's screen** (Android 11 or newer): ask her to open an app, play something or write a
  message. She asks first, a bar with **Stop** shows while she works, and sending, calling, paying,
  deleting and installing wait for your OK. She can make mistakes, so keep an eye on her.
- **Live voice** while she uses the screen: just talk to her.

The Windows app gets the new version number but no new features this time.

## Install on Android

1. Download `VRTalk-0.1.2.apk` on your phone and open it. Android asks you to allow installing from your
   browser or file app.
2. Paste your [Sarvam](https://www.sarvam.ai/) API key. The free trial is only in the Windows installer.
3. For help on your screen, turn on *Ume: help on the screen* when she asks. If it is greyed out, open
   Android's App info for VRTalk, tap the three dots and choose *Allow restricted settings*.

While she uses your screen, pictures of it, the names of its buttons and what you say go to Sarvam. Close
anything private first.

## Update on Windows

Close VRTalk and run `VRTalk-Setup-0.1.2.msi`. Your key, notes and memories are kept.

---

# VRTalk 0.1.1

- **New welcome setup:** Ume helps you choose a key or the free trial, pick your language, and learn a few
  tips. Your language is now remembered too.
- **She knows your name:** the setup asks what to call you, and you can change it in settings.
- **Honest memory:** Ume no longer makes up things you never told her. If she doesn't know, she says so.
- **Latest news:** ask "what's in the news?" and she reads it from the BBC, The Guardian, Al Jazeera, The
  Hindu, OTV and more. Try "tech news" or "news from Odisha".
- **Try free without a key:** up to 100 typed messages an hour. Only what you type counts, and talking by
  voice is not limited. Add your own Sarvam key at any time in settings.
- **A new outfit:** Ume has a simple white dress. Ask her to change, or pick it in settings.
- **Wind:** a breeze moves her hair and clothes outdoors, and Ume can call up a gust. Try "make it windy".
- **Softer look:** a gentle glow round bright things, and the same skin colour in every outfit.
- **Better Odia voice:** Ume now sounds the same in Odia as in English, on Bulbul v4 Flash, and her pitch
  follows her mood.

To update, close VRTalk and run `VRTalk-Setup-0.1.1.msi`. Your key, notes and memories are kept.

---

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
