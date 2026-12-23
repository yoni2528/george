<div align="center">

<img src="brand/icon.png" width="128" alt="">

# George

**Meet George, the open source alternative to Skydive.**<br>
Say what you want, and George does it in your apps.

[Website](https://hey-george.netlify.app) · [Install](#install) · [What he can do](#what-he-can-do) · [Staying in charge](#staying-in-charge) · [How it works](#how-it-works)

[![Licence: MIT](https://img.shields.io/badge/licence-MIT-black)](LICENSE)

<img src="docs/calculator.gif" width="760" alt="“Open the calculator and compute 37 times 24” is spoken. George opens the calculator, presses its keys one by one, and answers: 37 times 24 is 888.">

</div>

George is a voice assistant for the Mac, Windows and Android that works in the apps you
already use. He sees the screen, then clicks, types and scrolls while you watch. He thinks
with the AI agent you already have, on your own account: there's no George server, no George
account, and nothing is collected.

> [!WARNING]
> George is young. He was made and tested mostly on one Mac, and he can press the wrong
> thing. Start with tasks that don't matter, and keep an eye on him around money and accounts.

## What he can do

<table>
<tr>
<td width="50%" valign="top">

### Work in your apps

Ask for something that takes clicking around, and he does it by looking: a picture of the
screen, a few clicks, and another picture to see what came of them. Files, code and research
go to your agent in the usual way, with no pictures.

</td>
<td width="50%" valign="top">

### Listen

Hold a key and talk, or say **“Hey George”** and keep both hands free. Keep talking while he
works, or over his answer. Speech becomes text on your own computer, with Whisper, and
there's a model tuned for Hebrew.

<img src="docs/listening.gif" width="210" alt="George bending and rippling to the sound of a voice">

</td>
</tr>
<tr>
<td valign="top">

### Show you

“Mark how far away it is, and explain the crater.” Frames, arrows, highlighting and notes go
over whatever is open, in any size and colour, and you can click right through them. Ask for a
cat in a hat and he'll draw that too. He can cut the result out as a
picture too.

<img src="docs/drawing.gif" width="400" alt="George highlights a number on a web page, circles a crater on the Moon and adds a note beside it">

</td>
<td valign="top">

### Ask first

Paying, deleting and publishing stop at a question until you press the button or Return, or say
“I approve”. A plain message shows you the words, counts down, and goes unless you cancel.

<img src="docs/asking.gif" width="400" alt="George asks before paying for two inner tubes. The pointer presses No, and nothing is ordered">

</td>
</tr>
</table>

- **Learn by watching.** Press record and do the thing once; he can keep it as a routine.
- **Switch agents midway.** The next one is told what it missed.
- **Answer aloud**, in your computer's own voices or in [BlueTTS](https://github.com/maxmelichov/BlueTTS), natural
  voices for Hebrew and four more languages that George can install and run offline.
- **Work on your phone**, from the phone or from the computer. See [Android](#android).

## Bring your own agent

Any one of these, installed and signed in. What George does counts as use on that account.

| Agent | Command |
|---|---|
| [Claude Code](https://claude.com/claude-code) | `claude` |
| [Codex](https://developers.openai.com/codex) | `codex` |
| [Grok](https://x.ai/cli) | `grok` |
| [Antigravity](https://antigravity.google), for Gemini | `agy` |
| [OpenCode](https://opencode.ai) | `opencode` |

For work on the screen, Claude Sonnet and GPT-6.1 Terra have done well. Small models miss buttons.

## Install

**[Download the newest version](https://github.com/yoni2528/george/releases/latest)** for the Mac, Windows or
Android. The first time, your computer will stop you, since neither Apple nor Microsoft knows who
made it: the release says what to press. After that George finds new versions on GitHub by himself,
and shows **Restart to update**. You can turn that off in Settings, General.

### Building it yourself

It takes one of the agents above and:

- macOS 13.3 or later, on Apple silicon or Intel (Intel hasn't been tried on a real one yet)
- Xcode's command line tools: `xcode-select --install`
- [Rust](https://rustup.rs) 1.85, [Node](https://nodejs.org) 20 and [pnpm](https://pnpm.io/installation), or later

```sh
git clone https://github.com/yoni2528/george.git
cd george
pnpm install
pnpm tauri build --bundles app
cp -R src-tauri/target/release/bundle/macos/George.app ~/Applications/
open ~/Applications/George.app
```

George offers to install the rest when it's wanted: whisper.cpp for speech (through
[Homebrew](https://brew.sh)) and [agent-desktop](https://www.npmjs.com/package/agent-desktop),
an optional helper for finding tabs and buttons by name (through npm).

<details>
<summary><b>Keeping permissions between builds</b></summary>

macOS remembers what you allowed by the app's signature. To keep one signature, make a
certificate once: Keychain Access, Certificate Assistant, Create a Certificate, type
"Code Signing", named for example "George Local". Then build updates with

    GEORGE_SIGN="George Local" scripts/stage.sh

and George shows "Restart to update".

</details>

<details>
<summary><b>Windows</b></summary>

Windows 11, on an ordinary PC or an ARM one. `scripts/windows-build.sh` builds both
installers on a Mac and leaves them in `installers/`. They aren't signed, so Windows warns
before running one. The Windows code is in
`win.rs` and `guard_win.rs`, and the macOS code that differs in the `*_mac.rs` files.
`scripts/windows-test.sh` and `scripts/windows-desktop.sh` run tests in a virtual machine.

Not tried on Windows yet: the microphone, the talk key, pairing a phone, and a PC that isn't a
virtual machine.

</details>

<details>
<summary><b>macOS permissions, and what each is for</b></summary>

| Permission | For |
|---|---|
| Microphone | Hearing you |
| Accessibility | Pressing and typing in other apps, and reading what buttons are called |
| Screen Recording | Seeing the screen to work on it, and recordings you make to teach it |
| Input Monitoring | Stopping when you take the mouse or press Escape twice, and recordings |
| Automation | When it asks an app directly, for example Finder or your calendar |

All are asked for when first needed. After allowing Screen Recording, quit George and open
it again.

</details>

## Android

<img src="docs/phone.png" width="760" alt="George on Android: a small bar under the status bar, the bar while he works, a question before a message is sent, and the list of chats">

The phone is George's eyes, hands, ears and mouth; the computer does the thinking. Talk to
him from the phone, or press the phone by the message box on the computer and have him work
there. Both are on the same Wi-Fi, or on [Tailscale](https://tailscale.com) from anywhere, and
what passes between them is encrypted end to end. Android 12 or later, and the computer has to
be awake.

```sh
cd android && ./gradlew assembleRelease
```

Then, in George on the computer: Settings, Phone, Pair a phone. More in
[android/README.md](android/README.md), and the protocol is in [PHONE.md](PHONE.md).

## Staying in charge

| | |
|---|---|
| **Touch the mouse** | He waits until you've finished |
| **<kbd>Esc</kbd> <kbd>Esc</kbd>** | He stops, whatever he was doing |
| **Passwords and card numbers** | Yours to type. Password fields are closed to him |
| **A password manager on the screen** | He doesn't look |

**This guards against mistakes. It isn't a wall.** George knows a button by its name. Text on a
web page can try to steer an agent, and an agent allowed to run any command could get around the
question. Don't leave him alone with anything you couldn't bear to lose.

### What leaves your computer

| Stays | Goes to the company whose model you picked |
|---|---|
| Your voice, when Whisper does the listening | **Pictures of your whole screen: when you begin to speak to him, and while he works on it** |
| Chats, settings and what he remembers about you | What you ask, with anything he remembers that bears on it, and what the agent reads to answer |
| Recordings and routines | The steps of a recording, when you hand it over |

Working on the screen is off until you turn it on. On a Mac, the first picture is taken as soon as
someone begins to speak while he's listening, so that he starts sooner. Turn that off in Settings,
Mac control, and none is taken until you've asked for something. Names and preferences he learns
are in Settings, Memory, where you can change them or turn it off.

If you choose cloud transcription instead of
Whisper, your recorded speech goes to Google. With “Hey George” on, the microphone stays open and
anyone in the room can ask; what isn't for him is forgotten at once.

Everything he keeps is in `~/Library/Application Support/George` (chats, speech models, logs) and
`~/.george` (recordings and routines). To remove George, delete the app and both folders.

## How it works

```mermaid
flowchart LR
    you([You, speaking]) --> ears[Whisper<br/>on your computer]
    ears --> george{George}
    george -->|files, code, research| agent[Your agent]
    george -->|a picture of the screen| model[Your agent's model]
    model -->|"click 714,323"| george
    george --> apps[Your apps]
    george <-->|encrypted| phone[Your phone]
```

The app is [Tauri](https://tauri.app): Rust underneath, React on top.

### Developing

    pnpm tauri dev
    npx tsc --noEmit && (cd src-tauri && cargo test)

The parts, under `src-tauri/src` unless said otherwise:

- `chat.rs` keeps the agent running for each conversation, and `acp.rs` speaks to Grok, Gemini and OpenCode; `src/lib/chat.ts`
  keeps the conversations. Switch agents midway and the other is told what it missed.
- `live.rs` does the work on the screen: a picture goes in, short lines such as `click 97,383` come
  out, and each is carried out as it arrives.
- `act.rs` is `george-act`, the agent's own way to finish a job in an app, by name. It also
  decides what counts as something that can't be taken back.
- `confirm.rs` asks before what can't be taken back, and `guard.rs` yields to the user's
  own hands. Changes here need tests.
- `stt.rs`, `whisper.rs` and `tts.rs` listen and speak, `blue.rs` installs and runs BlueTTS, and
  `recorder.rs` learns by watching.
- `phone.rs` is the Mac's side of the Android app; `PHONE.md` is how the two talk.
- `node scripts/timings.mjs` sums up where the time goes.
- `android` is the phone app, in Kotlin.
- `release.rs` finds and fetches new versions, and `update.rs` puts them in place.
  `scripts/release.sh` makes a release. An update is believed only if it's signed with a key that
  isn't in this repository; building George for others means making your own (see `release.mjs`
  and `dmg.sh`) and putting its public half in `release.rs`.

## Licence

[MIT](LICENSE).

<sub>George isn't affiliated with OpenAI, Anthropic, Google, xAI or OpenCode. Their names belong to them.</sub>
