<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/logo-dark.png">
  <img alt="fazer.ai" src="docs/readme/logo-light.png" width="200">
</picture>

# fazer.ai audie

**Listen to text and dictate in any app on your computer.**

[Português (Brasil)](README.md) · **English**

![License: MIT](https://img.shields.io/badge/license-MIT-3B82F6)
![macOS, Windows, Ubuntu](https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Ubuntu-555)

</div>

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/abertura-en-dark.png">
  <img alt="A message with the word being read highlighted, the audie bar with pause and stop, and the shortcuts to read and dictate." src="docs/readme/abertura-en-light.png" width="100%">
</picture>
</p>

Select text in any app and audie reads it aloud, highlighting each word as you hear it. When you dictate, audie types what you say at the cursor. Both features run on your computer without an account and work offline once you download the voices and models.

## What it does

### Reading aloud

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/leitura-en-dark.png">
  <img alt="The Reading screen, with the shortcut, the speed from 0.5x to 3x in words per minute and the reading of text in images." src="docs/readme/leitura-en-light.png" width="100%">
</picture>
</p>

- **Follow along.** Choose a highlight or an underline in one of six colors to track each word in the original text. If the app or operating system blocks this, open the text in the bar to see each word highlighted there.
- **Speed.** Adjust playback from 0.5x to 3x without changing the pitch. You can also see the speed in words per minute (about 250 WPM at 1x).
- **Voices.** Automatic mode picks the most natural voice you have for the language of the text. You can set a preferred voice for each language.
- **Text preparation.** Before reading, audie checks your pronunciation list and spells out numbers, dates and symbols in Brazilian Portuguese. If you use AI to prepare abbreviations, tables, code and links, audie highlights whole sentences instead of individual words.
- **Text in images.** audie can also read text aloud from images, videos and other places where you can’t select it. On Ubuntu, download the model in **Reading** first. Choose “Read text from an image” from the audie menu and drag a box around the text.

### Dictating

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/ditado-en-dark.png">
  <img alt="The Dictation screen, with the shortcut, the microphone and the speech model downloaded to the computer." src="docs/readme/ditado-en-light.png" width="100%">
</picture>
</p>

- **Shortcut.** Hold the shortcut as you speak or tap once to start and again to finish.
- **After dictation.** audie uses your list of names and terms and offers three levels of cleanup for hesitations and repetitions. It can also press Enter to send the text.
- **Optional AI editing.** Turn on AI for every dictation or use a second shortcut when you need it. If AI fails, audie types what you said.
- **AI instructions.** Choose what AI does with your dictation. Use one of four presets to correct the text without changing your words, draft a professional message, make a bulleted list or translate into English. You can also write your own instructions.

### Day to day

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/historico-en-dark.png">
  <img alt="The History screen, with readings and dictations, and one reading playing with the word highlighted." src="docs/readme/historico-en-light.png" width="100%">
</picture>
</p>

- **Bar.** A small bar floats above other apps while audie reads or listens. Move it to the top or bottom of the screen or hide it.
- **History.** Search readings and dictations, play them again with each word marked, mark favorites, copy text or delete entries. By default, entries stay for one month and favorites stay indefinitely.
- **Audio and video to text.** Drop a file on the window or pick one with the button in History. audie transcribes it on your computer and keeps the text in the history.
- **First use.** The setup guide walks you through downloads and permissions, then lets you try reading and dictation.

## Shortcuts

| Action | macOS | Windows and Ubuntu |
| --- | --- | --- |
| Read selection or stop | Option+Shift+S | Ctrl+Shift+S |
| Read text from an image | Unassigned | Unassigned |
| Pause or resume reading | Unassigned | Unassigned |
| Dictate | Option+Space | Ctrl+Space |
| Dictate with AI | Option+Shift+Space | Ctrl+Shift+Space |

You can change any shortcut, and the shortcut for dictating with AI works once you set up an AI service.

## Privacy

Recording, transcription and reading all happen on your computer. Dictation audio never leaves it, and you can keep only the text in the history. Images you have audie read also stay on your computer. With highlighting on, audie looks for the image on your screen, watches that area during the reading and discards the image at the end. If you pause for more than 30 seconds, it stops looking at the screen until you resume. With highlighting off, the image is discarded as soon as the reading starts. Images are never saved to the history. You can turn off local history separately for readings and dictations. If your operating system recognizes a password field, audie skips it.

AI is off by default. When you use it, audie sends the text of that reading or dictation to your chosen service using your account and API key. Options include OpenAI, Anthropic, OpenRouter, Groq and other services compatible with the OpenAI API. With Ollama or LM Studio running locally, the text stays on your computer. audie stores your key in the system keychain.

Otherwise, audie only goes online to download your chosen models and check for updates once a day. You can disable the daily check. If you send feedback, the message goes to fazer.ai with the audie version, your system and the codes of the latest errors. If you join the audie Pro waitlist in the app, audie sends only your email address and the app’s language to fazer.ai. audie requires no account.

## Voices and models

| Model | Use | Languages | Download |
| --- | --- | --- | --- |
| Parakeet Ultra | Dictation | 25 languages | 740 MB |
| Kokoro-82M | Reading | 9 languages | 192 MB |

On macOS, you can also use the built-in voices without downloading anything.

## Where it runs

- **macOS 13.4 or later on Apple silicon or Intel.** audie requests Accessibility access to read selections and type, and microphone access for dictation. macOS asks for Screen Recording permission only if you use audie to read text from images.
- **64-bit Windows 10 and 11.** Dictation uses your GPU via Vulkan when possible and falls back to your CPU.
- **Ubuntu 24.04 or later with GNOME.** On 24.04, you’ll find the shortcuts in GNOME Settings. Tap to start dictation and tap again to finish. On 26.04, audie disables the bar, word highlighting and reading text from images until XWayland 24.1.11. Earlier 24.1 releases can end your session when either window opens.

## Build from source

```sh
bun install
bun dev         # Run the app
bun run bundle  # Build an unsigned package
```

Use the Rust version pinned in [desktop/rust-toolchain.toml](desktop/rust-toolchain.toml), Bun 1.4 and CMake. On Ubuntu, also install the packages listed in [desktop/packaging/linux/packages.txt](desktop/packaging/linux/packages.txt).

audie uses Rust and Tauri, React for settings and native windows for the bar and word highlighting. The interface supports Brazilian Portuguese and English. See the [architecture guide](docs/architecture.md).

## Credits and license

Dictation grew out of CJ Pais's [Handy](https://github.com/cjpais/Handy). Reading grew out of Rishi Khare's [Parrot](https://github.com/rishiskhare/parrot). See the [credits](NOTICE) and [file origins](docs/provenance.md).

FAZER.AI LTDA distributes audie under the [MIT license](LICENSE). The app shows each model's own license before you download it.
