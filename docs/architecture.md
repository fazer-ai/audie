# Architecture

fazer.ai audie listens (dictation) and speaks (reading aloud the selected text, with the word being spoken marked over the text of the app it came from, or the text in an image, which the person picks on the screen), on macOS, Windows and Ubuntu.

## Rules

1. **The logic does not know Tauri.** Only `desktop/app` imports it. Every other crate builds and tests without a window.
2. **No webview while the app is idle.** The settings window is created on demand and destroyed on close. Nothing that has to happen in the background depends on JavaScript.
3. **What is drawn over other apps is a native window**, never a webview: the word highlight, the control bar and the guide of the permissions.
4. **Dictation and reading are both there from the start, and each asks only for what it needs, when it is needed.** The microphone opens only while a dictation records, its permission is asked by the steps or by the first dictation, and no model is downloaded without the person asking for it.
5. **One machine owns the audio session** (`crates/session`): reading stops when dictation starts because it is a transition there, not one feature calling the other.
6. **A permission is not a yes or no.** macOS 27.3 grants accessibility for all apps, for some, or for none, so it is `None`, `Limited` or `Full`, and every feature has something useful to do in each.
7. **User text never reaches a log.** Selection, transcript, clipboard and window titles travel in a type that does not print itself.
8. **A text leaves the computer only through the AI service the person set up**, for what they switched on, and never waits for it for longer than they said. It goes over a text before the voice does, and over a dictation before it is typed, in every one or only in those made with a shortcut of its own. When the AI fails, the text is read or typed as it was. The key lives in the keychain of the system and never goes back to the window.
9. **What the person writes to us goes to the hub of fazer.ai only when they send it**, with the version, the system and, for a problem, the codes of the last errors, all shown before. The waitlist of audie Pro, in the app too, gets the address and the language and nothing else. Both wait in a file until the hub takes them.
10. **A file is transcribed in the queue of `core` (`files.rs`), never in the way of a dictation.** It is read, cut and transcribed a piece at a time with the same engine. No piece starts while the person dictates, and the one in the engine is given up and done again. The file itself is only read. Its text always goes to the history, which is the only place it has, and never to the AI service.
11. **Errors cross to the UI as a code and parameters**, and the UI has the sentence.

## Crates (`desktop/crates`)

| Crate | What it holds |
| --- | --- |
| `timeline` | which part of the text is spoken when: spans, offset maps, UTF-16 conversion |
| `text` | text to speech-ready text: Markdown, numbers and abbreviations in pt-BR, language, pronunciation rules, chunks |
| `inplace` | the word highlight without any system call: controller, geometry, palette, the traits each system implements. Also where the picture of a text that was read is on the screen, which it looks at again all the time: what changed has no mark |
| `dictation` | what happens to audio and text in dictation: voice detection smoothing, long recordings and files cut at pauses, clean-up |
| `assistant` | the AI service of the person, over the API of OpenAI: the prompts, the request and the check of what came back |
| `feedback` | the problems and suggestions people send, and the addresses for the waitlist, kept on the disk until they arrive. Also the codes of the last errors |
| `user-text` | text of the user, in a type that does not print itself |
| `contract` | what crosses to the window: settings, status, errors, with the TypeScript generated from it. Also what 1x is, about 250 words per minute with Kokoro |
| `settings` | the settings file: written whole, with a copy of the last good one, and a revision that refuses a stale save |
| `core` | the thread that owns the session, the drivers it calls and the status it publishes |
| `speech` | what a speech engine does: the traits for text to sound and sound to text. Also the sound of the last texts, in memory only and for ten minutes, so that the same one read again starts at once |
| `media` | the sound of an audio or video file, decoded a piece at a time, over Symphonia and libopus |
| `audio` | playing and recording. The only crate that opens a sound device |
| `history` | what was read and dictated, in SQLite, with its sound in files beside it, and the import of what audie 0.4 left |
| `stt-ggml` | dictation models over transcribe.cpp, voice detection and long recordings |
| `stretch` | the reading speed on any voice, without changing its pitch |
| `tts-onnx` | the voices of Kokoro, the only ones to download, over ONNX Runtime, with eSpeak NG as a program of its own |
| `ocr-onnx` | the text of a picture on Ubuntu, with PP-OCRv5 over ONNX Runtime, in a process that ends with the answer. macOS and Windows have it in the system |
| `worker` | runs an engine in a process of its own. The half that knows nothing about speech is generic |
| `model-store` | the catalog of models, and their downloads, checks and folders |
| `tts-apple` | the voices of macOS. They run in the app process, because they need its main loop |
| `platform-macos` | `platform` on macOS: accessibility, clipboard, keys and permissions |
| `platform-windows`, `platform-linux` | `platform` on those systems, and the window of the bar. The Linux one also has the shortcuts, which GNOME keeps |
| `inplace-macos`, `inplace-windows`, `inplace-linux` | `inplace` on each system: where the text is, and the panel over it |
| `overlay` | the small bar over the other apps: what it shows and how it is drawn |
| `overlay-macos` | the window of the bar on macOS |
| `overlay-access` | the buttons of the bar for a screen reader, which sees one picture otherwise. AccessKit says them to each system, from the window of the bar |
| `guide` | the small window beside the settings of macOS that says the next step of a permission. What it decides is neutral |
| `platform` | what the app asks of the system: the selection, the text in an image on the screen, with the picture and the place of each word, in memory only, typing text, permissions |
| `session` | the state machine of the shortcuts: hold or toggle, dictating, transcribing, reading, cancel |

A crate that talks to the system lives apart, behind the traits above, and is the only place where `unsafe` is allowed.

## What CI proves

On each pull request a Linux machine compiles and tests every crate, checks the bindings, the licenses and the UI. The code of macOS and Windows sits behind `#[cfg]`, so Linux never compiles it: the decisions of those crates live in the neutral ones, tested everywhere, and what is left is proven on a machine of that system before a release (`cargo clippy` and `cargo test` there, then the checklist of the release).
