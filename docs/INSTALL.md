# Installing Fairfold Quoin

Download the file for your computer from the [releases page](https://github.com/The-Pixel-Scientists/Quoin/releases).
`<version>` stands for the version number.

| Your computer | File |
| --- | --- |
| Windows 10 or 11 | `Fairfold-Quoin_<version>_x64-setup.exe` |
| Mac with an M1 chip or later | `Fairfold-Quoin_<version>_aarch64.dmg` |
| Mac with an Intel chip | `Fairfold-Quoin_<version>_x64.dmg` |
| Ubuntu or Debian | `Fairfold-Quoin_<version>_amd64.deb` |
| Fedora | `Fairfold-Quoin-<version>-1.x86_64.rpm` |
| Any other Linux | `Fairfold-Quoin_<version>_amd64.AppImage` |

The `.msi` is for IT teams.

Windows and macOS warn you the first time, because Fairfold Quoin does not carry a
paid certificate. The warning means they do not know who made the file. It does not mean
they found anything wrong with it. If you would like to be sure of the file first,
[check it](#check-the-file).

## Windows

1. Open the file you downloaded. If the browser says it is not commonly downloaded,
   choose **Keep**.
2. When **Windows protected your PC** appears, choose **More info**, then
   **Run anyway**.
3. Follow the installer. It installs for you alone and does not ask for an
   administrator's password.

You may meet one of these:

- **There is no Run anyway button.** Your organisation has switched it off. Ask your
  IT team to install the `.msi`.
- **Smart App Control blocked the file.** Some Windows 11 computers have Smart App
  Control, which stops programs it does not know and has no button to go ahead.
  Switching it off makes the whole computer less protected, so we don't suggest it
  for the sake of one program. Use Quoin on another computer for now.

## Mac

1. Open the `.dmg` and drag **Fairfold Quoin** to **Applications**.
2. Open Fairfold Quoin. macOS says it could not check it. Choose **Done**, not
   **Move to Bin**.
3. Open **System Settings**, then **Privacy & Security**, and scroll down to
   **Security**. Beside the message about Fairfold Quoin, choose **Open Anyway**. The
   button is there for about an hour after step 2.
4. Enter your password, and choose **Open**.

You do this once. Apple's own page on it is
[Open a Mac app from an unknown developer](https://support.apple.com/en-gb/guide/mac-help/mh40616/).

On a Mac that your organisation manages, **Open Anyway** may be missing. Ask your IT
team.

## Linux

- **Ubuntu or Debian:** `sudo apt install ./Fairfold-Quoin_<version>_amd64.deb`
- **Fedora:** `sudo dnf install ./Fairfold-Quoin-<version>-1.x86_64.rpm`
- **AppImage:** make it executable with `chmod +x`, then open it. It uses the computer's
  own graphics libraries, which every Linux desktop has. On a bare server, install
  `libegl1` and `libgl1` (Debian and Ubuntu) or `mesa-libEGL` and `mesa-libGL` (Fedora).

## Updates

Quoin looks for a new version when it opens and tells you if there is one. Nothing is
installed until you say so, and not while you have writing that is not saved. Each
update carries a signature that Quoin checks against the key built into it, so an
update that anyone else made is refused.

**Help**, then **Check for Updates**, looks at once. To stop Quoin looking by itself,
clear **Look for a new version when Quoin opens** in Preferences.
[Updates](../src-tauri/UPDATES.md) says how an organisation can switch it off for
everyone.

The `.deb` and `.rpm` do not update themselves: Quoin tells you there is a new version,
and you download and install it as you did the first.

## Check the file

Each release has a file called `SHA256SUMS`, which lists a fingerprint for every
other file in it. Work out the fingerprint of the file you downloaded and compare:

- **Windows,** in PowerShell: `Get-FileHash .\Fairfold-Quoin_<version>_x64-setup.exe`
- **Mac,** in Terminal: `shasum -a 256 Fairfold-Quoin_<version>_aarch64.dmg`
- **Linux:** `sha256sum --check --ignore-missing SHA256SUMS`

If they are the same, the file is the one GitHub built from [the code](https://github.com/The-Pixel-Scientists/Quoin). If they
are not, delete it and [tell us](https://github.com/The-Pixel-Scientists/Quoin/issues).

---

This guide is licensed under [CC BY 4.0](../LICENSE-docs), as is the rest of `docs/`.
